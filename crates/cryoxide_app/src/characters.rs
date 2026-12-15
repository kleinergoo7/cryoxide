//! Posed characters: CHR skeleton/CAF loading, skinning, and the
//! Harry/Helena/Chicken homeless presentation drivers
//! (presentation-only; never writes sim state).

use bevy::prelude::*;

/// Posed CHR character (Heads Harry) driven by an
/// Animations.pak CAF clip: presentation-only (never writes
/// sim state). Loaded best-effort at startup; absent game
/// assets leave the world unchanged. Rest normals are kept
/// while posing (documented approximation).
/// Loaded character data. `normals`/`uvs`/`texture` feed future ash
/// material work (the current ash stream draws positions only).
#[allow(dead_code)]
#[derive(Resource)]
pub(crate) struct PosedHarry {
    pub(crate) mesh: Option<Handle<Mesh>>,
    pub(crate) rest_positions: Vec<[f32; 3]>,
    pub(crate) indices: Vec<u32>,
    pub(crate) normals: Vec<[f32; 3]>,
    pub(crate) uvs: Vec<[f32; 2]>,
    /// Decoded diffuse DDS (width, height, RGBA) if present.
    pub(crate) texture: Option<(u32, u32, Vec<u8>)>,
    pub(crate) skin: cryoxide_core::cgf::UnifiedSkin,
    pub(crate) rests_acdc0: Vec<Option<[f32; 12]>>,
    pub(crate) skeleton: Vec<cryoxide_core::cgf::SkeletonBone>,
    pub(crate) rest_locals: Vec<Option<[f32; 12]>>,
    pub(crate) morphs: Vec<cryoxide_core::cgf::MorphTarget>,
    pub(crate) tracks: Vec<cryoxide_core::cgf::CafTrack>,
    pub(crate) walk_tracks: Vec<cryoxide_core::cgf::CafTrack>,
    pub(crate) run_tracks: Vec<cryoxide_core::cgf::CafTrack>,
    pub(crate) acdc0_map: Vec<Option<usize>>,
    pub(crate) max_tick: u32,
    pub(crate) max_tick_walk: u32,
    pub(crate) max_tick_run: u32,
    pub(crate) tick: u32,
    pub(crate) z_up: bool,
}

impl PosedHarry {
    /// World-space (posed, pre-placement) position of the first bone
    /// whose name contains `name_substr` (case-insensitive): the posed
    /// bone origin is the global affine translation, with the same
    /// z-up swap `posed_positions` applies.
    pub(crate) fn bone_world_position(&self, tick: u32, name_substr: &str) -> Option<[f32; 3]> {
        let needle = name_substr.to_ascii_lowercase();
        let si = self
            .skeleton
            .iter()
            .position(|b| b.name.as_deref().is_some_and(|n| n.to_ascii_lowercase().contains(&needle)))?;
        let globals = cryoxide_core::cgf::evaluate_pose(&self.skeleton, &self.rest_locals, &self.tracks, tick);
        let g = globals.get(si).copied().flatten()?;
        let p = [g[3], g[7], g[11]];
        Some(if self.z_up { [p[0], p[2], -p[1]] } else { p })
    }

    /// Skin the rest pose (no animation tracks) — the blend target.
    #[allow(dead_code)]
    pub(crate) fn rest_pose_positions(&self) -> Vec<[f32; 3]> {
        let globals = cryoxide_core::cgf::evaluate_pose(&self.skeleton, &self.rest_locals, &[], 0);
        self.skin_pose(&globals, &self.rest_positions)
    }

    /// Idle clip blended toward the rest pose by `rest_weight`
    /// (0 = pure clip, 1 = pure rest). This skeleton ships no
    /// locomotion clips (census: 0 Harry cafs in Animations.pak), so
    /// the state machine modulates idle amplitude rather than blending
    /// walk/run cycles — documented, not faked.
    #[allow(dead_code)]
    pub(crate) fn blended_positions(&self, tick: u32, rest_weight: f32) -> Vec<[f32; 3]> {
        if rest_weight >= 1.0 {
            return self.rest_pose_positions();
        }
        let posed = self.posed_positions(tick);
        if rest_weight <= 0.0 {
            return posed;
        }
        let rest = self.rest_pose_positions();
        cryoxide_core::anim::blend_pose_positions(&posed, &rest, rest_weight)
    }

    pub(crate) fn posed_positions(&self, tick: u32) -> Vec<[f32; 3]> {
        let globals = cryoxide_core::cgf::evaluate_pose(&self.skeleton, &self.rest_locals, &self.tracks, tick);
        self.skin_pose(&globals, &self.rest_positions)
    }

    /// True three-clip locomotion blend: skin idle/walk/run poses and
    /// combine with `weights` (idle, walk, run). Missing clips fall
    /// back to the idle pose for their term.
    pub(crate) fn blended_locomotion_positions(&self, tick: u32, weights: [f32; 3]) -> Vec<[f32; 3]> {
        let posed_with = |tracks: &[cryoxide_core::cgf::CafTrack], max_tick: u32| {
            if tracks.is_empty() || max_tick == 0 {
                return self.posed_positions(tick);
            }
            let globals = cryoxide_core::cgf::evaluate_pose(
                &self.skeleton,
                &self.rest_locals,
                tracks,
                tick % max_tick,
            );
            self.skin_pose(&globals, &self.rest_positions)
        };
        let idle = self.posed_positions(tick);
        let walk = posed_with(&self.walk_tracks, self.max_tick_walk);
        let run = posed_with(&self.run_tracks, self.max_tick_run);
        let sum: f32 = weights.iter().sum();
        if !(sum > 0.0) || !sum.is_finite() {
            return idle;
        }
        let (wi, wk, wr) = (weights[0] / sum, weights[1] / sum, weights[2] / sum);
        idle.iter()
            .zip(walk.iter())
            .zip(run.iter())
            .map(|((a, b), c)| [
                a[0] * wi + b[0] * wk + c[0] * wr,
                a[1] * wi + b[1] * wk + c[1] * wr,
                a[2] * wi + b[2] * wk + c[2] * wr,
            ])
            .collect()
    }

    /// Rest positions deformed by named morph targets (weights clamped
    /// to [0, 1]; unknown names are no-ops).
    pub(crate) fn morphed_rest_positions(&self, weights: &[(&str, f32)]) -> Vec<[f32; 3]> {
        let mut out = self.rest_positions.clone();
        for (needle, w) in weights {
            if !w.is_finite() || *w == 0.0 {
                continue;
            }
            let w = w.clamp(0.0, 1.0);
            let needle = needle.trim_start_matches('#').to_ascii_lowercase();
            let Some(target) = self
                .morphs
                .iter()
                .find(|m| m.name.trim_start_matches('#').to_ascii_lowercase().contains(&needle))
            else {
                continue;
            };
            for &(vi, d) in &target.deltas {
                if let Some(p) = out.get_mut(vi as usize) {
                    p[0] += d[0] * w;
                    p[1] += d[1] * w;
                    p[2] += d[2] * w;
                }
            }
        }
        out
    }

    /// Idle clip blended toward the morphed rest pose: morphs deform
    /// rest positions before skinning (correct order).
    pub(crate) fn blended_morphed_positions(
        &self,
        tick: u32,
        rest_weight: f32,
        morph_weights: &[(&str, f32)],
    ) -> Vec<[f32; 3]> {
        let morphed = self.morphed_rest_positions(morph_weights);
        let globals = cryoxide_core::cgf::evaluate_pose(&self.skeleton, &self.rest_locals, &self.tracks, tick);
        let posed = self.skin_pose(&globals, &morphed);
        if rest_weight <= 0.0 {
            return posed;
        }
        let rest_globals = cryoxide_core::cgf::evaluate_pose(&self.skeleton, &self.rest_locals, &[], 0);
        let rest = self.skin_pose(&rest_globals, &morphed);
        if rest_weight >= 1.0 {
            return rest;
        }
        cryoxide_core::anim::blend_pose_positions(&posed, &rest, rest_weight)
    }

    pub(crate) fn skin_pose(&self, globals: &[Option<[f32; 12]>], positions: &[[f32; 3]]) -> Vec<[f32; 3]> {
        let globals_acdc0: Vec<Option<[f32; 12]>> = self
            .acdc0_map
            .iter()
            .map(|m| m.and_then(|si| globals.get(si).copied().flatten()))
            .collect();
        let posed = cryoxide_core::cgf::skinned_positions_unified(
            positions,
            &self.skin,
            &globals_acdc0,
            &self.rests_acdc0,
        );
        if self.z_up {
            posed.iter().map(|p| [p[0], p[2], -p[1]]).collect()
        } else {
            posed
        }
    }
}

pub(crate) fn load_posed_character(
    game_dir: &std::path::Path,
    chr_path: &str,
    dds_path: &str,
    idle_caf: &str,
    walk_caf: Option<&str>,
    run_caf: Option<&str>,
) -> Option<PosedHarry> {
    use cryoxide_core::cgf;
    use cryoxide_core::pak::PakArchive;
    let pak = PakArchive::open_file(&game_dir.join("Objects.pak")).ok()?;
    let data = pak.extract(chr_path).ok()?;
    let cgf_file = cgf::parse_cgf(&data).ok()?;
    let rest_positions = cgf_file.positions(&data).ok()?;
    let normals = cgf_file.normals(&data).ok()?;
    let uvs = cgf_file.uvs(&data).unwrap_or_default();
    let texture = pak
        .extract(dds_path)
        .ok()
        .and_then(|dds| cryoxide_core::dds::decode_level(&dds, 0).ok())
        .map(|img| (img.width, img.height, img.rgba));
    let indices: Vec<u32> = cgf_file
        .indices(&data)
        .ok()?
        .iter()
        .map(|&i| i as u32)
        .collect();
    let skin = cgf_file.unified_skin(&data).ok()??;
    let skeleton = cgf_file.skeleton_chr(&data).ok()??;
    let rest_bones = cgf_file.chr_rest_bones(&data).ok()??;
    let names = cgf_file.chr_bone_names(&data).ok()??;
    let rest_locals = cgf::rest_local_matrices(&skeleton, &rest_bones);
    let rests_acdc0: Vec<Option<[f32; 12]>> = names
        .iter()
        .map(|n| {
            let crc = cryoxide_core::hash::crc32(n.as_bytes());
            rest_bones.iter().find(|r| r.name_crc32 == crc).map(|r| r.matrix)
        })
        .collect();
    if rests_acdc0.iter().any(|r| r.is_none()) {
        return None;
    }
    let acdc0_map = cgf::acdc0_to_skeleton_index(&skeleton, &names);
    let anim_pak = PakArchive::open_file(&game_dir.join("Animations.pak")).ok()?;
    let load_tracks = |path: &str| -> Option<(Vec<cgf::CafTrack>, u32)> {
        let caf = anim_pak.extract(path).ok()?;
        let caf_file = cgf::parse_cgf(&caf).ok()?;
        let tracks = caf_file.caf_tracks(&caf).ok()?;
        let max_tick = tracks
            .iter()
            .flat_map(|t| t.rotation_times.iter().chain(t.translation_times.iter()))
            .max()
            .copied()
            .unwrap_or(0);
        Some((tracks, max_tick))
    };
    let (tracks, max_tick) = load_tracks(idle_caf)?;
    let (walk_tracks, max_tick_walk) = match walk_caf {
        Some(path) => load_tracks(path).unwrap_or_default(),
        None => (Vec::new(), 0),
    };
    let (run_tracks, max_tick_run) = match run_caf {
        Some(path) => load_tracks(path).unwrap_or_default(),
        None => (Vec::new(), 0),
    };
    let range = |axis: usize| -> f32 {
        let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
        for p in &rest_positions {
            lo = lo.min(p[axis]);
            hi = hi.max(p[axis]);
        }
        hi - lo
    };
    let z_up = range(2) > range(1) && range(2) > range(0);
    let morphs = cgf_file.morph_targets(&data).unwrap_or_default();
    Some(PosedHarry {
        mesh: None,
        rest_positions,
        indices,
        normals,
        uvs,
        texture,
        skin,
        rests_acdc0,
        skeleton,
        rest_locals,
        morphs,
        tracks,
        walk_tracks,
        run_tracks,
        acdc0_map,
        max_tick,
        max_tick_walk,
        max_tick_run,
        tick: 0,
        z_up,
    })
}

pub(crate) fn load_posed_harry(game_dir: &std::path::Path) -> Option<PosedHarry> {
    load_posed_character(
        game_dir,
        "Objects/Characters/Heads/Story/Harry_Cortez/Harry_Cortez.chr",
        "Objects/Characters/Heads/Story/Harry_Cortez/Harry_Cortez.dds",
        "Animations/human/female/cinematics/fleet/ab1/cineFleet_ab1_FlightDeckHelenaIdle_01.caf",
        None,
        None,
    )
}

/// Full-body Helena (164 bones) with real idle + combat walk/run clips
/// whose bone tracks join her skeleton (idle 164/164, walk/run 72+).
pub(crate) fn load_posed_helena(game_dir: &std::path::Path) -> Option<PosedHarry> {
    load_posed_character(
        game_dir,
        "Objects/Characters/Human/story/Helena_Rosenthal/Helena_Rosenthal.chr",
        "Objects/Characters/Human/story/Helena_Rosenthal/Helena_Rosenthal_diffuse.dds",
        "Animations/human/female/cinematics/fleet/ab1/cineFleet_ab1_FlightDeckHelenaIdle_01.caf",
        Some("Animations/human/female/combat/combat_walk_nw_forward_fast_01.caf"),
        Some("Animations/human/female/combat/combat_run_nw_forward_fast_01.caf"),
    )
}

#[derive(Resource)]
pub(crate) struct PosedHelena(pub(crate) PosedHarry);

pub(crate) fn animate_harry(
    mut posed_res: Option<ResMut<PosedHarry>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let Some(h) = posed_res.as_deref_mut() else { return };
    let Some(handle) = h.mesh.clone() else { return };
    let tick = if h.max_tick > 0 { h.tick % h.max_tick } else { 0 };
    h.tick = h.tick.wrapping_add(1);
    let positions = h.posed_positions(tick);
    if let Some(mesh) = meshes.get_mut(&handle) {
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    }
}

/// Posed old-generation character (chicken) driven by an
/// Objects.pak `.caf` clip via `evaluate_pose_old_caf`
/// (euler convention parameterized/inferred — see core docs).
/// Presentation-only, best-effort like `PosedHarry`.
#[allow(dead_code)]
#[derive(Resource)]
pub(crate) struct PosedChicken {
    pub(crate) mesh: Option<Handle<Mesh>>,
    pub(crate) rest_positions: Vec<[f32; 3]>,
    pub(crate) indices: Vec<u32>,
    pub(crate) normals: Vec<[f32; 3]>,
    pub(crate) uvs: Vec<[f32; 2]>,
    /// Decoded diffuse DDS (width, height, RGBA) if present.
    pub(crate) texture: Option<(u32, u32, Vec<u8>)>,
    pub(crate) skin: cryoxide_core::cgf::UnifiedSkin,
    pub(crate) rests_acdc0: Vec<Option<[f32; 12]>>,
    pub(crate) skeleton: Vec<cryoxide_core::cgf::SkeletonBone>,
    pub(crate) rest_locals: Vec<Option<[f32; 12]>>,
    pub(crate) tracks: Vec<cryoxide_core::cgf::OldCafTrack>,
    pub(crate) acdc0_map: Vec<Option<usize>>,
    pub(crate) max_tick: u32,
    pub(crate) tick: u32,
    pub(crate) z_up: bool,
}

impl PosedChicken {
    pub(crate) fn posed_positions(&self, tick: u32) -> Vec<[f32; 3]> {
        let globals = cryoxide_core::cgf::evaluate_pose_old_caf(
            &self.skeleton,
            &self.rest_locals,
            &self.tracks,
            tick,
            &cryoxide_core::cgf::OldCafPoseParams::DEFAULT,
        );
        let globals_acdc0: Vec<Option<[f32; 12]>> = self
            .acdc0_map
            .iter()
            .map(|m| m.and_then(|si| globals.get(si).copied().flatten()))
            .collect();
        let posed = cryoxide_core::cgf::skinned_positions_unified(
            &self.rest_positions,
            &self.skin,
            &globals_acdc0,
            &self.rests_acdc0,
        );
        if self.z_up {
            posed.iter().map(|p| [p[0], p[2], -p[1]]).collect()
        } else {
            posed
        }
    }
}

pub(crate) fn load_posed_chicken(game_dir: &std::path::Path) -> Option<PosedChicken> {
    use cryoxide_core::cgf;
    use cryoxide_core::pak::PakArchive;
    let pak = PakArchive::open_file(&game_dir.join("Objects.pak")).ok()?;
    let dir = "Objects/Characters/animals/Birds/chicken/";
    let chr = pak.extract(&format!("{dir}chicken.chr")).ok()?;
    let cgf_file = cgf::parse_cgf(&chr).ok()?;
    let rest_positions = cgf_file.positions(&chr).ok()?;
    let normals = cgf_file.normals(&chr).ok()?;
    let uvs = cgf_file.uvs(&chr).unwrap_or_default();
    let texture = pak
        .extract(&format!("{dir}chicken.dds"))
        .ok()
        .and_then(|dds| cryoxide_core::dds::decode_level(&dds, 0).ok())
        .map(|img| (img.width, img.height, img.rgba));
    let indices: Vec<u32> = cgf_file.indices(&chr).ok()?.iter().map(|&i| i as u32).collect();
    let skin = cgf_file.unified_skin(&chr).ok()??;
    let skeleton = cgf_file.skeleton_chr(&chr).ok()??;
    let rest_bones = cgf_file.chr_rest_bones(&chr).ok()??;
    let names = cgf_file.chr_bone_names(&chr).ok()??;
    let rest_locals = cgf::rest_local_matrices(&skeleton, &rest_bones);
    let rests_acdc0: Vec<Option<[f32; 12]>> = names
        .iter()
        .map(|n| {
            let crc = cryoxide_core::hash::crc32(n.as_bytes());
            rest_bones.iter().find(|r| r.name_crc32 == crc).map(|r| r.matrix)
        })
        .collect();
    if rests_acdc0.iter().any(|r| r.is_none()) {
        return None;
    }
    let acdc0_map = cgf::acdc0_to_skeleton_index(&skeleton, &names);
    let caf_data = pak.extract(&format!("{dir}chicken_idle_01.caf")).ok()?;
    let caf = cgf::parse_old_caf(&caf_data).ok()?;
    let max_tick = caf
        .tracks
        .iter()
        .flat_map(|t| t.keys.iter().map(|k| k.time_ticks))
        .max()
        .unwrap_or(0);
    let range = |axis: usize| -> f32 {
        let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
        for p in &rest_positions {
            lo = lo.min(p[axis]);
            hi = hi.max(p[axis]);
        }
        hi - lo
    };
    let z_up = range(2) > range(1) && range(2) > range(0);
    Some(PosedChicken {
        mesh: None,
        rest_positions,
        indices,
        normals,
        uvs,
        texture,
        skin,
        rests_acdc0,
        skeleton,
        rest_locals,
        tracks: caf.tracks,
        acdc0_map,
        max_tick,
        tick: 0,
        z_up,
    })
}

pub(crate) fn animate_chicken(
    mut chicken_res: Option<ResMut<PosedChicken>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let Some(c) = chicken_res.as_deref_mut() else { return };
    let Some(handle) = c.mesh.clone() else { return };
    let tick = if c.max_tick > 0 { c.tick % c.max_tick } else { 0 };
    c.tick = c.tick.wrapping_add(1);
    let positions = c.posed_positions(tick);
    if let Some(mesh) = meshes.get_mut(&handle) {
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    }
}

/// Coordinate convention for CryEngine (Z-up, right-handed) →
/// CryOxide/Bevy (Y-up): a proper −90° rotation about X,
/// `(x, y, z) → (x, z, −y)` (same mapping the posed characters use).
pub(crate) fn cry_to_bevy_pos(p: [f32; 3]) -> [f32; 3] {
    [p[0], p[2], -p[1]]
}

/// Rotation quaternion under the same mapping: conjugate by
/// q_R = (−√½, 0, 0, √½) so `q' = q_R · q · q_R⁻¹`.
pub(crate) fn cry_to_bevy_quat(q: [f32; 4]) -> [f32; 4] {
    let rin = [-std::f32::consts::FRAC_1_SQRT_2, 0.0, 0.0, std::f32::consts::FRAC_1_SQRT_2];
    pub(crate) fn mul(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
        [
            a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
            a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
            a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
            a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
        ]
    }
    let conj = [-rin[0], -rin[1], -rin[2], rin[3]];
    mul(mul(rin, q), conj)
}

