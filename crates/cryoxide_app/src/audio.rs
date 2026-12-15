//! Audio: decoded Vorbis source asset, music decode thread,
//! spatial cue playback hooks (cue mapping lives in core::audio).

use bevy::audio::{AudioPlayer, Decodable, PlaybackMode, PlaybackSettings, Source, SpatialScale, Volume};
use bevy::prelude::*;
use bevy::reflect::TypePath;
use cryoxide_bevy::SimWorld;
use crate::{PlayerId, PlayerView};

/// Decoded Vorbis PCM as a Bevy asset (interleaved f32), produced by the
/// verified `cryoxide_core::ogg` decoder and played through rodio.
#[derive(Asset, Clone, TypePath)]
pub(crate) struct VorbisPcmAudio {
    pub(crate) samples: std::sync::Arc<Vec<f32>>,
    pub(crate) channels: u16,
    pub(crate) sample_rate: u32,
}

/// rodio source over the decoded PCM.
#[derive(Clone)]
pub(crate) struct VorbisPcmSource {
    pub(crate) samples: std::sync::Arc<Vec<f32>>,
    pub(crate) pos: usize,
    pub(crate) channels: u16,
    pub(crate) sample_rate: u32,
}

impl Iterator for VorbisPcmSource {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        let s = self.samples.get(self.pos).copied();
        self.pos += 1;
        s
    }
}

impl Source for VorbisPcmSource {
    fn current_frame_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> u16 {
        self.channels
    }

    fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    fn total_duration(&self) -> Option<std::time::Duration> {
        let frames = self.samples.len() as f64 / (self.channels as f64 * self.sample_rate as f64);
        Some(std::time::Duration::from_secs_f64(frames))
    }
}

impl Decodable for VorbisPcmAudio {
    type DecoderItem = f32;
    type Decoder = VorbisPcmSource;

    fn decoder(&self) -> Self::Decoder {
        VorbisPcmSource {
            samples: self.samples.clone(),
            pos: 0,
            channels: self.channels,
            sample_rate: self.sample_rate,
        }
    }
}

/// Full-track Vorbis decode in flight (worker thread sends the PCM).
#[derive(Resource, Default)]
pub(crate) struct MusicDecode(pub(crate) std::sync::Mutex<Option<std::sync::mpsc::Receiver<VorbisPcmAudio>>>);

/// Start looping music playback once the worker thread delivers the PCM.
/// Handle of the decoded music asset (for envelope-driven lip-sync).
#[derive(Resource, Default)]
pub(crate) struct MusicHandle(pub(crate) Option<Handle<VorbisPcmAudio>>);

/// Audio-driven facial weight driver (jaw/pucker morph weights).
#[derive(Resource, Default)]
pub(crate) struct FaceSync(pub(crate) cryoxide_core::anim::LipSync);

pub(crate) fn start_music_when_ready(
    mut commands: Commands,
    mut assets: ResMut<Assets<VorbisPcmAudio>>,
    rx: ResMut<MusicDecode>,
    mut music_handle: ResMut<MusicHandle>,
) {
    let mut guard = match rx.0.lock() {
        Ok(g) => g,
        Err(_) => return,
    };
    let Some(ready) = take_ready(&mut guard) else { return };
    let handle = assets.add(ready);
    music_handle.0 = Some(handle.clone());
    commands.spawn((
        AudioPlayer::<VorbisPcmAudio>(handle),
        PlaybackSettings::LOOP.with_volume(Volume::Linear(0.2)),
    ));
    eprintln!("cryoxide: Vorbis music playback started (full track)");
}

/// Non-blocking take from the decode channel; clears it on completion or
/// when the worker is gone.
pub(crate) fn take_ready(rx: &mut Option<std::sync::mpsc::Receiver<VorbisPcmAudio>>) -> Option<VorbisPcmAudio> {
    let recv = rx.as_ref()?;
    match recv.try_recv() {
        Ok(audio) => {
            *rx = None;
            Some(audio)
        }
        Err(std::sync::mpsc::TryRecvError::Disconnected) => {
            *rx = None;
            None
        }
        Err(std::sync::mpsc::TryRecvError::Empty) => None,
    }
}

/// Index into sim telemetry events already consumed by audio
/// hooks, plus the sim tick it was synced at (a tick regression
/// from snapshot load / scene transition resets the index —
/// audit D5: stale cursors dropped fresh events).
#[derive(Resource, Default)]
pub(crate) struct AudioCursor {
    pub(crate) index: usize,
    pub(crate) tick: u64,
}

#[derive(Resource)]
pub(crate) struct AudioDebug(pub(crate) bool);

/// Loaded cue samples (assets/*.wav via the core WAV loader's
/// file format; Bevy decodes them for playback).
#[derive(Resource)]
pub(crate) struct AudioHandles {
    pub(crate) click: Handle<AudioSource>,
    pub(crate) thud: Handle<AudioSource>,
    pub(crate) explosion: Handle<AudioSource>,
    pub(crate) pickup: Handle<AudioSource>,
}

impl AudioHandles {
    pub(crate) fn for_kind(&self, kind: cryoxide_core::audio::CueKind) -> &Handle<AudioSource> {
        use cryoxide_core::audio::CueKind as K;
        match kind {
            K::Thud | K::Land | K::Died => &self.thud,
            K::Explosion => &self.explosion,
            K::Pickup => &self.pickup,
            _ => &self.click,
        }
    }
}

pub(crate) fn cue_asset_path(kind: cryoxide_core::audio::CueKind) -> &'static str {
    use cryoxide_core::audio::CueKind as K;
    match kind {
        K::Thud | K::Land | K::Died => "thud.wav",
        K::Explosion => "explosion.wav",
        K::Pickup => "pickup.wav",
        _ => "ui_click.wav",
    }
}

pub(crate) fn cue_speed(kind: cryoxide_core::audio::CueKind) -> f32 {
    use cryoxide_core::audio::CueKind as K;
    match kind {
        K::Thud => 1.0,
        K::Died => 0.7,
        K::Pickup => 1.0,
        K::Jump => 1.4,
        K::Land => 0.8,
        K::Explosion => 1.0,
        K::ItemUse => 1.0,
        K::Ability => 1.2,
        K::VehicleEnter | K::VehicleExit => 0.9,
    }
}


/// Consume new telemetry events as positional audio cues (core
/// `cue_for_event`). Without an audio backend the cues are only
/// logged when CRYOXIDE_AUDIO_DEBUG=1 (hooks, not playback).
pub(crate) fn update_audio_hooks(
    mut commands: Commands,
    sim: Res<SimWorld>,
    player_id: Option<Res<PlayerId>>,
    view: Res<PlayerView>,
    mut cursor: ResMut<AudioCursor>,
    debug: Res<AudioDebug>,
    handles: Option<Res<AudioHandles>>,
) {
    let Some(pid) = player_id else { return };
    let Some(entity) = sim.0.entity(pid.0) else { return };
    let listener = view.rig.eye_position(entity.position);
    let forward = view.rig.forward();
    // Snapshot load / scene transition replaces the sim (tick
    // goes backwards, events vec resets): resync the cursor.
    if sim.0.tick() < cursor.tick {
        cursor.index = 0;
    }
    cursor.tick = sim.0.tick();
    let events = sim.0.events();
    let start = cursor.index.min(events.len());
    for ev in &events[start..] {
        let Some(cue) = cryoxide_core::audio::cue_for_event(
            ev,
            sim.0.entities(),
            sim.0.bodies(),
            listener,
            forward,
            25.0,
        ) else {
            continue;
        };
        if cue.volume <= 0.01 {
            continue;
        }
        if debug.0 {
            eprintln!(
                "cryoxide: audio cue {:?} vol {:.2} pan {:.2} at tick {}",
                cue.kind, cue.volume, cue.pan, ev.tick
            );
        }
        if let Some(handles) = handles.as_ref() {
            let mut settings = PlaybackSettings {
                mode: PlaybackMode::Despawn,
                spatial: true,
                // Rodio owns distance falloff (1/d^2 per ear);
                // scale world distances 0.1x so a 25 m source is
                // still audible. Feed BASE volume — stacking the
                // core linear attenuation on top made distant
                // cues inaudible (audit D1). Core `volume` still
                // gates culling above.
                spatial_scale: Some(SpatialScale::new(0.1)),
                ..Default::default()
            };
            settings.volume = Volume::Linear(cue.base_volume);
            settings.speed = cue_speed(cue.kind);
            commands.spawn((
                AudioPlayer::new(handles.for_kind(cue.kind).clone()),
                settings,
                Transform::from_translation(Vec3::new(
                    cue.position.x,
                    cue.position.y,
                    cue.position.z,
                )),
            ));
        }
    }
    cursor.index = events.len();
}

