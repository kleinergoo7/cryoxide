//! Runtime evidence hooks: in-app screenshots and the spawn-view
//! raycast probe (env-gated diagnostics, log/picture only).

use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use cryoxide_core::math::Vec3 as CoreVec3;
use crate::LoadState;

/// In-app screenshot hook for reproducible runtime evidence:
/// `CRYOXIDE_SCREENSHOT=<prefix>` + `CRYOXIDE_SCREENSHOT_AT="0.5,4,9"`
/// (seconds after loading finishes) captures the primary window
/// through Bevy's own screenshot API, so the image is exactly what the
/// renderer produced and cannot be contaminated by other windows or the
/// compositor (the earlier window-capture composites could).
pub(crate) fn capture_screenshots(
    time: Res<Time>,
    load: Res<LoadState>,
    windows: Query<Entity, With<PrimaryWindow>>,
    mut commands: Commands,
    mut state: Local<Option<(String, Vec<f32>, usize, f32)>>,
) {
    let st = state.get_or_insert_with(|| {
        (
            std::env::var("CRYOXIDE_SCREENSHOT").unwrap_or_default(),
            std::env::var("CRYOXIDE_SCREENSHOT_AT")
                .map(|s| s.split(',').filter_map(|t| t.trim().parse::<f32>().ok()).collect())
                .unwrap_or_else(|_| vec![0.5, 4.0, 9.0]),
            0,
            0.0f32,
        )
    });
    if st.0.is_empty() || !load.done {
        return;
    }
    st.3 += time.delta_secs();
    while st.2 < st.1.len() && st.3 >= st.1[st.2] {
        if let Ok(win) = windows.single() {
            let path = format!("{}_{}.png", st.0, st.2);
            eprintln!("cryoxide: capturing screenshot {path} at {:.1}s", st.3);
            commands
                .spawn(bevy::render::view::window::screenshot::Screenshot::window(win))
                .observe(bevy::render::view::window::screenshot::save_to_disk(path));
        }
        st.2 += 1;
    }
}

/// Presentation bisect for the spawn-view diagnosis
/// (`CRYOXIDE_HIDE_WORLD=props,veg,statics,decals,strips,ocean,dynamic,
/// viewmodel`): skips spawning the listed presentation categories.
/// Default empty = nothing hidden. Diagnostic only, no gameplay effect
/// (sim colliders and entities are untouched).
pub(crate) fn hidden_world_category(cat: &str) -> bool {
    static HIDDEN: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    HIDDEN
        .get_or_init(|| {
            std::env::var("CRYOXIDE_HIDE_WORLD")
                .map(|s| s.split(',').map(|t| t.trim().to_ascii_lowercase()).collect())
                .unwrap_or_default()
        })
        .iter()
        .any(|c| c == cat)
}

/// One-shot spawn-view probe (CRYOXIDE_FRONTEND_DEBUG=1): casts
/// forward rays from the eye against sim statics/terrain/bodies/
/// entities and logs the nearest hit. Presentation-only meshes
/// (props, typed vegetation) are not sim colliders, so this answers
/// the "is the terrain/gully in front?" half of the occlusion
/// bisect directly.
pub(crate) fn log_spawn_view_probe(sim: &cryoxide_core::sim::Simulation, eye: CoreVec3, forward: CoreVec3) {
    let ground_y = sim.config().ground_y;
    for (deg, label) in [(0.0f32, "forward"), (30.0, "right-30"), (-30.0, "left-30")] {
        let (s, c) = deg.to_radians().sin_cos();
        // Rotate the horizontal part of the forward vector around +Y.
        let dir = CoreVec3::new(forward.x * c - forward.z * s, forward.y, forward.x * s + forward.z * c);
        // Start just past the player's own feet-AABB (the eye is inside it).
        let origin = eye + dir * 0.7;
        match cryoxide_core::combat::raycast(
            origin,
            dir,
            60.0,
            sim.colliders(),
            sim.terrain(),
            ground_y,
            sim.bodies(),
            sim.entities(),
        ) {
            Some(hit) => eprintln!(
                "cryoxide: spawn-view probe {label}: {:?} at {:.2} m, point ({:.1},{:.1},{:.1}), collider {:?}, entity {:?}",
                hit.kind, hit.distance, hit.point.x, hit.point.y, hit.point.z, hit.collider_index, hit.entity_id
            ),
            None => eprintln!("cryoxide: spawn-view probe {label}: no hit within 60 m"),
        }
    }
}

