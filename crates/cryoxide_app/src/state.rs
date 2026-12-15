//! Shared application state resources (hub types used across
//! main, frontend, HUD, and scene systems). Extracted in Phase 2;
//! main.rs re-exports these so call sites are unchanged.

use bevy::prelude::*;
use cryoxide_core::camera::CameraRig;
use cryoxide_core::sim::EntityId;
use cryoxide_core::terrain::Heightfield;

#[derive(Resource)]
pub(crate) struct PlayerId(pub(crate) EntityId);

#[derive(Resource)]
pub(crate) struct TerrainRes(pub(crate) Heightfield);

/// Height shift applied to the full island terrain (map minimum to 0);
/// mission entity heights subtract it to land in the same space.
#[derive(Resource, Default)]
pub(crate) struct TerrainShift(pub(crate) f32);

/// Island ocean surface height in Bevy/sim space (heightmap header
/// water level minus the terrain min-height shift), or
/// `f32::NEG_INFINITY` when no island terrain was loaded (no ocean).
#[derive(Resource)]
pub(crate) struct WaterLevel(pub(crate) f32);

#[derive(Resource, Default)]
pub(crate) struct PlayerView {
    pub(crate) rig: CameraRig,
    /// Cursor is currently grabbed (only after a click).
    pub(crate) cursor_grabbed: bool,
}

#[derive(Component)]
pub(crate) struct PlayerCamera;


/// Frontend state: the start menu is shown (and the sim paused)
/// until the user presses Enter.
#[derive(Resource, Default)]
pub(crate) struct Started(pub(crate) bool);


/// Snapshot load deferred until after a scene transition lands
/// (cross-scene restore): the snapshot path to load into the
/// freshly built target-scene sim.
#[derive(Resource, Default)]
pub(crate) struct PendingSlotLoad(pub(crate) Option<std::path::PathBuf>);


/// Staged startup: heavy asset loading runs one stage per frame while a
/// loading overlay is shown; the start menu is gated until done.
#[derive(Resource, Default, Debug, PartialEq)]
pub(crate) struct LoadState {
    pub(crate) stage: usize,
    pub(crate) total: usize,
    pub(crate) done: bool,
}

impl LoadState {
    pub(crate) const STAGES: usize = 4;

    pub(crate) fn new() -> Self {
        Self { stage: 0, total: Self::STAGES, done: false }
    }

    pub(crate) fn advance(&mut self) {
        self.stage += 1;
        if self.stage >= self.total {
            self.done = true;
        }
    }

    /// Overlay text (empty once loaded).
    pub(crate) fn text(&self) -> String {
        if self.done {
            String::new()
        } else {
            format!("LOADING world... ({}/{})", self.stage.min(self.total), self.total)
        }
    }
}

/// Which playable scene is loaded.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum SceneKind {
    Island,
    Demo,
}

#[derive(Resource, Clone, Copy)]
pub(crate) struct CurrentScene(pub(crate) SceneKind);

/// Pending scene transition requested (e.g. by the console),
/// consumed by `apply_scene_transition`.
#[derive(Resource, Default)]
pub(crate) struct SceneTransitionRequest(pub(crate) Option<SceneKind>);

/// New-Game restart: force-rebuild the requested scene even when
/// already there, with default carry (full health/inventory)
/// instead of carrying current player state across.
#[derive(Resource, Default)]
pub(crate) struct SceneRestartRequest(pub(crate) bool);

/// Stable snapshot `scene_id` for a scene kind (island is the
/// historic default 0; demo is 1).
pub(crate) fn scene_id_of(kind: SceneKind) -> u32 {
    match kind {
        SceneKind::Island => 0,
        SceneKind::Demo => 1,
    }
}

pub(crate) fn scene_kind_of(id: u32) -> Option<SceneKind> {
    match id {
        0 => Some(SceneKind::Island),
        1 => Some(SceneKind::Demo),
        _ => None,
    }
}


