//! Mission flow runtime holder + stepping, death recovery,
//! debug damage injection, and the frontend pause gate.

use bevy::prelude::*;
use cryoxide_bevy::{InputQueue, SimPaused, SimWorld};
use cryoxide_core::math::Vec3 as CoreVec3;
use crate::frontend::{MenuNotice, latest_populated_slot, list_slots, request_slot_load, slot_dir};
use crate::state::{CurrentScene, LoadState, PendingSlotLoad, SceneKind, SceneRestartRequest,
    SceneTransitionRequest, Started};
use crate::{PlayerId, TerrainShift};

/// Executed mission FlowGraph state driving the HUD objective.
/// One graph is stepped per Update tick (the graph that was
/// triggered at startup); tokens come from the runtime.
#[derive(Resource)]
pub(crate) struct MissionFlow {
    pub(crate) runtime: cryoxide_core::flow::FlowGraphRuntime,
    pub(crate) graph: Option<cryoxide_core::level::FlowGraph>,
    pub(crate) objective_token: Option<String>,
}

impl MissionFlow {
    pub(crate) fn objective_text(&self) -> String {
        match &self.objective_token {
            Some(tok) => format!(
                "Objective: {}={}",
                tok,
                self.runtime.token(tok).unwrap_or("?")
            ),
            None => String::new(),
        }
    }
}

/// Build the FlowGraph runtime from the island mission: parse graphs
/// and game tokens, seed token state, pick the first objective-named
/// token, and trigger its first `Mission:SetGameToken` node so the
/// HUD reflects executed (not static) state.
pub(crate) fn load_mission_flow(game_dir: &std::path::Path) -> Option<MissionFlow> {
    use cryoxide_core::flow::FlowGraphRuntime;
    use cryoxide_core::level;
    use cryoxide_core::pak::PakArchive;
    let pak = PakArchive::open_file(&game_dir.join("Levels/island/level.pak")).ok()?;
    let mission = pak.extract("mission_mission0.xml").ok()?;
    let mission_text = String::from_utf8_lossy(&mission);
    let graphs = level::parse_flow_graphs(&mission_text).ok()?;
    let mut runtime = FlowGraphRuntime::new();
    // Entity world: mission entities with an EntityId are addressable by
    // id or name from Entity:EntityId / Entity:EntityPos nodes (positions
    // stay in source CryEngine space).
    let mut flow_entities = Vec::new();
    if let Ok(ents) = level::parse_mission_entities(&mission_text) {
        for e in ents {
            if let Some(id) = e.entity_id {
                flow_entities.push(cryoxide_core::flow::FlowEntity {
                    id: id as u64,
                    name: e.name.clone(),
                    position: cryoxide_core::math::Vec3::new(e.pos[0], e.pos[1], e.pos[2]),
                    guid: e.guid.clone(),
                });
            }
        }
    }
    eprintln!("cryoxide: mission flow entity world: {} entities", flow_entities.len());
    runtime.set_entity_world(cryoxide_core::flow::EntityWorld::new(flow_entities));
    // Spatial areas: same-named AreaShape/Box geometry drives
    // AreaTrigger Enter/Leave for the matched triggers.
    let areas = level::parse_mission_areas(&mission_text).unwrap_or_default();
    eprintln!("cryoxide: mission flow spatial areas: {} shapes", areas.len());
    runtime.set_areas(areas);
    for entry in pak.entries() {
        let n = &entry.name;
        if n.starts_with("gametokens/") && n.ends_with(".xml") {
            if let Ok(data) = pak.extract(n) {
                if let Ok(tokens) = level::parse_game_tokens(&String::from_utf8_lossy(&data)) {
                    for t in tokens {
                        runtime.set_token(&t.name, &t.value);
                    }
                }
            }
        }
    }
    // Prefer an objective-named token that a SetGameToken node can
    // actually write (the mission uses "Level."-prefixed tokens).
    let mut objective_token = None;
    let mut graph = None;
    'outer: for g in &graphs {
        for node in &g.nodes {
            if node.class != "Mission:SetGameToken" {
                continue;
            }
            if let Some(tok) = node.input("gametoken_Token") {
                if tok.to_lowercase().contains("objective") {
                    runtime.trigger(node.id, "Trigger");
                    objective_token = Some(tok.to_string());
                    graph = Some(g.clone());
                    break 'outer;
                }
            }
        }
    }
    // Execute the trigger once so the HUD starts from executed state.
    if let Some(g) = &graph {
        runtime.step(g);
    }
    Some(MissionFlow { runtime, graph, objective_token })
}

/// Death recovery: once the player entity is dead, reload the latest
/// checkpoint (Continue target) or restart the scene when none exists.
/// Runs once per death (`DeathHandled` resets on respawn).
#[derive(Resource, Default)]
pub(crate) struct DeathHandled(pub(crate) bool);

#[allow(clippy::too_many_arguments)]
pub(crate) fn handle_player_death(
    started: Res<Started>,
    player_id: Option<Res<PlayerId>>,
    mut sim: ResMut<SimWorld>,
    scene: Res<CurrentScene>,
    mut scene_request: ResMut<SceneTransitionRequest>,
    mut restart: ResMut<SceneRestartRequest>,
    mut pending: ResMut<PendingSlotLoad>,
    mut notice: ResMut<MenuNotice>,
    mut handled: ResMut<DeathHandled>,
) {
    let Some(pid) = player_id else { return };
    let dead = sim.0.entity(pid.0).map(|e| !e.alive).unwrap_or(false);
    if !started.0 || !dead {
        if !dead {
            handled.0 = false;
        }
        return;
    }
    if handled.0 {
        return;
    }
    handled.0 = true;
    let slots = list_slots(&slot_dir());
    match latest_populated_slot(&slots) {
        Some(slot) => {
            match request_slot_load(slot, &mut sim.0, scene.0, &mut scene_request, &mut pending) {
                Ok(msg) => {
                    eprintln!("cryoxide: player died - {msg}");
                    notice.0 = format!("YOU DIED - {msg}");
                }
                Err(e) => {
                    eprintln!("cryoxide: player died - {e}");
                    notice.0 = format!("YOU DIED - {e}");
                }
            }
        }
        None => {
            eprintln!("cryoxide: player died - no checkpoint, restarting the scene");
            notice.0 = "YOU DIED - restarting".to_string();
            restart.0 = true;
            scene_request.0 = Some(scene.0);
        }
    }
}

/// Debug damage injection through the sanctioned InputFrame path
/// (`CRYOXIDE_DEBUG_DAMAGE=<amount>`, applied once after loading):
/// lets the death/respawn path be exercised at runtime.
pub(crate) fn debug_damage(
    load: Res<LoadState>,
    mut queue: ResMut<InputQueue>,
    mut applied: Local<bool>,
) {
    if *applied || !load.done {
        return;
    }
    if let Some(amount) = std::env::var("CRYOXIDE_DEBUG_DAMAGE")
        .ok()
        .and_then(|v| v.parse::<f32>().ok())
        .filter(|v| *v > 0.0 && v.is_finite())
    {
        eprintln!("cryoxide: injecting {amount} debug damage through InputFrame");
        queue.0.push_back(cryoxide_core::sim::InputFrame { damage: amount, ..Default::default() });
    }
    *applied = true;
}

/// Hold the simulation paused while the start menu is up (the pause
/// menu takes over once started).
pub(crate) fn frontend_gate(started: Res<Started>, mut paused: ResMut<SimPaused>) {
    if !started.0 {
        paused.0 = true;
    }
}

/// Step the triggered mission graph once per Update tick.
pub(crate) fn step_mission_flow(
    mut flow: Option<ResMut<MissionFlow>>,
    player_id: Option<Res<PlayerId>>,
    sim: Res<SimWorld>,
    shift: Res<TerrainShift>,
    scene: Res<CurrentScene>,
) {
    // Mission graphs are island-scoped; the demo scene has none.
    if scene.0 != SceneKind::Island {
        return;
    }
    let Some(f) = flow.as_deref_mut() else { return };
    if let Some(graph) = f.graph.clone() {
        // Spatial AreaTriggers: player sim pos (Bevy Y-up, shifted) back
        // to CE space (x, -z, y+shift) for containment tests.
        if let Some(pid) = player_id.as_ref() {
            if let Some(e) = sim.0.entity(pid.0) {
                let ce = CoreVec3::new(e.position.x, -e.position.z, e.position.y + shift.0);
                f.runtime.update_spatial_areas(&graph, ce);
            }
        }
        f.runtime.step(&graph);
    }
}

/// Max mission props spawned (debug-build budget; the mission has
/// 1,561 archetype entities). Documented bound, not a correctness claim.
pub(crate) const MAX_MISSION_PROPS: usize = 400;


