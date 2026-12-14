//! Positional audio hooks: telemetry events -> spatial cues.
//!
//! No audio backend lives in core (or is required by it): this
//! module maps simulation `Event`s to `AudioCue`s carrying a world
//! position, a base volume attenuated by listener distance, and a
//! stereo pan from the listener's facing. The presentation layer
//! consumes cues (see `cryoxide_app`'s hook consumer); actual
//! playback backends can be added there without touching core.
//! Cues are derived state (not snapshot): identical event streams
//! always produce identical cue streams.

use crate::math::Vec3;
use crate::physics::RigidBody;
use crate::sim::Entity;
use crate::telemetry::{Event, EventKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CueKind {
    Thud,
    Died,
    Pickup,
    Jump,
    Land,
    Explosion,
    ItemUse,
    Ability,
    VehicleEnter,
    VehicleExit,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AudioCue {
    pub kind: CueKind,
    pub position: Vec3,
    /// Post-attenuation volume in [0, 1] (core linear curve;
    /// used for culling/debug — spatial backends must NOT stack
    /// their own distance attenuation on top of this).
    pub volume: f32,
    /// Pre-attenuation base volume in [0, 1]: the level a spatial
    /// backend should start from (it owns distance falloff).
    pub base_volume: f32,
    /// Stereo pan in [-1, 1] (negative = left of listener facing).
    pub pan: f32,
}

/// Linear attenuation: 1 at distance 0, 0 at/after `max_dist`
/// (non-positive/non-finite max distance yields silence).
pub fn attenuation(distance: f32, max_dist: f32) -> f32 {
    if !(max_dist > 0.0) || !max_dist.is_finite() || !distance.is_finite() {
        return 0.0;
    }
    (1.0 - distance.max(0.0) / max_dist).clamp(0.0, 1.0)
}

/// Stereo pan of `source` relative to a listener at `pos` facing
/// horizontal `forward` (right = forward rotated -90 deg: for
/// forward (0,0,-1) the right (pan +1) side is +X).
pub fn pan_for(pos: Vec3, forward: Vec3, source: Vec3) -> f32 {
    let f = Vec3::new(forward.x, 0.0, forward.z);
    if f.length_squared() == 0.0 || !f.is_finite() {
        return 0.0;
    }
    let right = Vec3::new(-f.z, 0.0, f.x).normalized();
    let to = Vec3::new(source.x - pos.x, 0.0, source.z - pos.z);
    if to.length_squared() == 0.0 {
        return 0.0;
    }
    to.normalized().dot(right).clamp(-1.0, 1.0)
}

fn entity_eye(entities: &[Entity], id: u64) -> Option<Vec3> {
    entities
        .iter()
        .find(|e| e.id == id)
        .map(|e| e.position + Vec3::new(0.0, e.height * 0.5, 0.0))
}

fn make_cue(
    kind: CueKind,
    base_volume: f32,
    position: Vec3,
    listener_pos: Vec3,
    listener_forward: Vec3,
    max_dist: f32,
) -> AudioCue {
    let dist = (position - listener_pos).length();
    AudioCue {
        kind,
        position,
        volume: base_volume * attenuation(dist, max_dist),
        base_volume,
        pan: pan_for(listener_pos, listener_forward, position),
    }
}

/// Map one telemetry event to a positional cue, if it has one at
/// this listener. Events whose world position cannot be resolved
/// (despawned entities, collider indices after removal, contact/
/// expiry spam) yield `None`.
pub fn cue_for_event(
    event: &Event,
    entities: &[Entity],
    bodies: &[RigidBody],
    listener_pos: Vec3,
    listener_forward: Vec3,
    max_dist: f32,
) -> Option<AudioCue> {
    // ProjectileHit: resolve via the TARGET entity. The sim
    // removes the hitting body before emitting this event, and
    // body ids share a counter range with entity ids — going
    // through event.entity (the body id) either finds nothing or
    // the wrong entity at full volume (audit D2).
    if let EventKind::ProjectileHit { target } = event.kind {
        let position = entity_eye(entities, target)?;
        return Some(make_cue(
            CueKind::Explosion,
            1.0,
            position,
            listener_pos,
            listener_forward,
            max_dist,
        ));
    }
    let (kind, base, entity_id) = match &event.kind {
        EventKind::Damaged { .. } => (CueKind::Thud, 0.7, event.entity),
        EventKind::Died => (CueKind::Died, 1.0, event.entity),
        EventKind::PickedUp { .. } => (CueKind::Pickup, 0.8, event.entity),
        EventKind::Jumped => (CueKind::Jump, 0.4, event.entity),
        EventKind::Landed => (CueKind::Land, 0.6, event.entity),
        EventKind::ItemUsed { .. } => (CueKind::ItemUse, 0.8, event.entity),
        EventKind::AbilityUsed { .. } => (CueKind::Ability, 0.8, event.entity),
        EventKind::VehicleEntered { .. } => (CueKind::VehicleEnter, 0.7, event.entity),
        EventKind::VehicleExited { .. } => (CueKind::VehicleExit, 0.7, event.entity),
        _ => return None,
    };
    let position = entity_eye(entities, entity_id).or_else(|| {
        bodies
            .iter()
            .find(|b| b.id == entity_id)
            .map(|b| b.position)
    })?;
    Some(make_cue(kind, base, position, listener_pos, listener_forward, max_dist))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::Entity as SimEntity;

    fn entities() -> (SimEntity, SimEntity) {
        (
            SimEntity::new(1, Vec3::ZERO, 100.0),
            SimEntity::new(2, Vec3::new(4.0, 0.0, 0.0), 100.0),
        )
    }

    #[test]
    fn attenuation_boundaries() {
        assert_eq!(attenuation(0.0, 20.0), 1.0);
        assert_eq!(attenuation(10.0, 20.0), 0.5);
        assert_eq!(attenuation(20.0, 20.0), 0.0);
        assert_eq!(attenuation(30.0, 20.0), 0.0);
        assert_eq!(attenuation(5.0, 0.0), 0.0);
        assert_eq!(attenuation(f32::NAN, 20.0), 0.0);
    }

    #[test]
    fn pan_left_right_center() {
        let pos = Vec3::ZERO;
        let fwd = Vec3::new(0.0, 0.0, -1.0); // facing -Z, right is +X
        assert_eq!(pan_for(pos, fwd, Vec3::new(5.0, 0.0, 0.0)), 1.0);
        assert_eq!(pan_for(pos, fwd, Vec3::new(-5.0, 0.0, 0.0)), -1.0);
        assert_eq!(pan_for(pos, fwd, Vec3::new(0.0, 0.0, -5.0)), 0.0);
        assert_eq!(pan_for(pos, fwd, pos), 0.0);
        assert_eq!(pan_for(pos, Vec3::ZERO, Vec3::new(5.0, 0.0, 0.0)), 0.0);
        // Facing +X: right side is +Z.
        assert_eq!(pan_for(pos, Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 5.0)), 1.0);
    }

    #[test]
    fn event_mapping_and_attenuation() {
        let (listener_e, target) = entities();
        let ents = [listener_e.clone(), target.clone()];
        let listener = Vec3::new(0.0, 0.9, 0.0);
        let fwd = Vec3::new(1.0, 0.0, 0.0);
        let ev = Event { tick: 1, entity: 2, kind: EventKind::Damaged { amount: 10.0, health_after: 90.0 } };
        let cue = cue_for_event(&ev, &ents, &[], listener, fwd, 20.0).unwrap();
        assert_eq!(cue.kind, CueKind::Thud);
        // Distance 4 of 20 -> attenuation 0.8, base 0.7 -> 0.56.
        assert!((cue.volume - 0.56).abs() < 1e-5, "vol={}", cue.volume);
        assert_eq!(cue.position.x, 4.0);
        // Beyond max distance: volume 0 but cue still produced.
        let far = cue_for_event(&ev, &ents, &[], listener, fwd, 2.0).unwrap();
        assert_eq!(far.volume, 0.0);
        // Died at full base volume.
        let died = Event { tick: 2, entity: 2, kind: EventKind::Died };
        let cue = cue_for_event(&died, &ents, &[], listener, fwd, 20.0).unwrap();
        assert_eq!(cue.kind, CueKind::Died);
        assert!((cue.volume - 0.8).abs() < 1e-5);
        // Explosion resolves via the TARGET entity eye (the
        // hitting body is already removed when the event fires,
        // and body/entity ids collide — regression for audit D2).
        let hit = Event { tick: 3, entity: 99, kind: EventKind::ProjectileHit { target: 2 } };
        let cue = cue_for_event(&hit, &ents, &[], listener, fwd, 20.0).unwrap();
        assert_eq!(cue.kind, CueKind::Explosion);
        assert_eq!(cue.position.x, 4.0, "target entity eye, not body 99");
        assert!((cue.volume - 0.8).abs() < 1e-5, "vol={}", cue.volume);
        assert_eq!(cue.base_volume, 1.0);
        let _ = listener_e;
    }

    #[test]
    fn unmapped_events_and_unknown_entities_yield_none() {
        let (a, b) = entities();
        let ents = [a, b];
        for kind in [
            EventKind::Spawned,
            EventKind::Despawned,
            EventKind::ProjectileExpired,
            EventKind::Contact { other: None, penetration: 0.1 },
            EventKind::AiStateChanged { state: crate::ai::AiState::Chase },
            EventKind::ColliderDestroyed { collider_index: 0 },
            EventKind::VegetationDestroyed { id: 1 },
        ] {
            let ev = Event { tick: 1, entity: 2, kind };
            assert!(cue_for_event(&ev, &ents, &[], Vec3::ZERO, Vec3::new(1.0, 0.0, 0.0), 20.0).is_none());
        }
        let ev = Event { tick: 1, entity: 777, kind: EventKind::Damaged { amount: 1.0, health_after: 1.0 } };
        assert!(cue_for_event(&ev, &ents, &[], Vec3::ZERO, Vec3::new(1.0, 0.0, 0.0), 20.0).is_none());
    }
}
