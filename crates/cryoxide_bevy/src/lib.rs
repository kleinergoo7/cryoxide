//! Minimal Bevy integration for the deterministic `cryoxide_core` simulation.
//!
//! Authoritative step:
//! - `FixedUpdate` pops one `InputFrame` from `InputQueue` (or a zero
//!   input) and steps the simulation exactly one fixed tick.
//! - `PostUpdate` projects simulation positions into Bevy `Transform`s.
//!   Rendering/UI never write simulation state.
//!
//! This crate intentionally depends only on Bevy's app/ecs/math/transform
//! subcrates (no window/render), so the plugin is testable headlessly by
//! running schedules directly (`World::run_schedule`).

use bevy_app::{App, FixedUpdate, Plugin, PostUpdate};
use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use bevy_transform::components::Transform;
use cryoxide_core::config::EngineConfig;
use cryoxide_core::math::Vec3 as CoreVec3;
use cryoxide_core::sim::{EntityId, InputFrame, Simulation};
use std::collections::VecDeque;

#[derive(Resource)]
pub struct SimWorld(pub Simulation);

#[derive(Resource, Default)]
pub struct InputQueue(pub VecDeque<InputFrame>);

/// When true, `FixedUpdate` drains (discards) queued inputs
/// without stepping the simulation — used by the app's pause menu.
#[derive(Resource, Default)]
pub struct SimPaused(pub bool);

#[derive(Component)]
pub struct SimEntity(pub EntityId);

#[derive(Debug, Clone)]
pub struct FpsEnginePlugin {
    pub config: EngineConfig,
}

impl Default for FpsEnginePlugin {
    fn default() -> Self {
        Self { config: EngineConfig::default() }
    }
}

impl FpsEnginePlugin {
    pub fn new(config: EngineConfig) -> Self {
        Self { config }
    }
}

impl Plugin for FpsEnginePlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(SimWorld(Simulation::new(self.config)))
            .init_resource::<InputQueue>()
            .init_resource::<SimPaused>()
            .add_systems(FixedUpdate, step_sim)
            .add_systems(PostUpdate, project_transforms);
    }
}

fn step_sim(
    mut world: ResMut<SimWorld>,
    mut queue: ResMut<InputQueue>,
    paused: Res<SimPaused>,
    mut profile: Local<Option<(f64, u64)>>,
) {
    let input = queue.0.pop_front().unwrap_or_default();
    if paused.0 {
        return; // drain input without advancing the tick
    }
    let started = std::time::Instant::now();
    let _ = world.0.step(&input);
    // CRYOXIDE_SIM_PROFILE=1: per-tick cost of the authoritative step
    // (attributes low gameplay FPS to sim vs presentation).
    if std::env::var_os("CRYOXIDE_SIM_PROFILE").is_some() {
        let acc = profile.get_or_insert((0.0, 0));
        acc.0 += started.elapsed().as_secs_f64();
        acc.1 += 1;
        if acc.1 % 60 == 0 {
            eprintln!(
                "cryoxide: sim profile {:.2} ms/tick avg over {} ticks",
                1000.0 * acc.0 / acc.1 as f64,
                acc.1
            );
        }
    }
}

fn project_transforms(
    world: Res<SimWorld>,
    mut query: Query<(&SimEntity, &mut Transform)>,
) {
    for (marker, mut transform) in &mut query {
        if let Some(entity) = world.0.entity(marker.0) {
            let p = entity.position;
            transform.translation = Vec3::new(p.x, p.y, p.z);
        }
    }
}

/// Spawn an entity in both the simulation and the Bevy world.
/// Returns the simulation `EntityId`.
pub fn spawn_entity(
    app: &mut App,
    position: CoreVec3,
    health: f32,
) -> EntityId {
    let id = {
        let mut world = app.world_mut().resource_mut::<SimWorld>();
        world
            .0
            .spawn(position, health)
            .expect("spawn within configured entity limit")
    };
    app.world_mut().spawn((
        SimEntity(id),
        Transform::from_xyz(position.x, position.y, position.z),
    ));
    id
}

/// Queue one tick of input to be consumed by the next `FixedUpdate`.
pub fn queue_input(app: &mut App, input: InputFrame) {
    app.world_mut().resource_mut::<InputQueue>().0.push_back(input);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_config() -> EngineConfig {
        EngineConfig {
            tick_rate_hz: 60,
            gravity: 0.0,
            friction: 1.0,
            player_accel: 60.0,
            ..Default::default()
        }
    }

    #[test]
    fn fixed_update_steps_sim_and_post_update_projects() {
        let mut app = App::new();
        app.add_plugins(FpsEnginePlugin::new(test_config()));
        let id = spawn_entity(&mut app, CoreVec3::new(1.0, 2.0, 3.0), 100.0);

        queue_input(
            &mut app,
            InputFrame { accel: CoreVec3::new(60.0, 0.0, 0.0), ..Default::default() },
        );
        app.world_mut().run_schedule(FixedUpdate);

        let tick = app.world().resource::<SimWorld>().0.tick();
        assert_eq!(tick, 1);

        app.world_mut().run_schedule(PostUpdate);
        let mut query = app.world_mut().query::<(&SimEntity, &Transform)>();
        let (_, transform) = query.iter(app.world()).next().expect("one entity");
        // vx = 60 * (1/60) = 1; x = 1 + 1/60.
        assert!((transform.translation.x - (1.0 + 1.0 / 60.0)).abs() < 1e-5);
        assert_eq!(transform.translation.y, 2.0);
        assert_eq!(id, 1);
    }

    #[test]
    fn paused_sim_drains_input_without_stepping() {
        let mut app = App::new();
        app.add_plugins(FpsEnginePlugin::new(test_config()));
        let _ = spawn_entity(&mut app, CoreVec3::ZERO, 10.0);
        app.world_mut().insert_resource(SimPaused(true));
        queue_input(&mut app, InputFrame::default());
        app.world_mut().run_schedule(FixedUpdate);
        assert_eq!(app.world().resource::<SimWorld>().0.tick(), 0);
        assert!(app.world().resource::<InputQueue>().0.is_empty());
        app.world_mut().insert_resource(SimPaused(false));
        app.world_mut().run_schedule(FixedUpdate);
        assert_eq!(app.world().resource::<SimWorld>().0.tick(), 1);
    }

    #[test]
    fn zero_input_when_queue_empty_still_steps_one_tick() {
        let mut app = App::new();
        app.add_plugins(FpsEnginePlugin::new(test_config()));
        let _ = spawn_entity(&mut app, CoreVec3::ZERO, 10.0);
        app.world_mut().run_schedule(FixedUpdate);
        app.world_mut().run_schedule(FixedUpdate);
        assert_eq!(app.world().resource::<SimWorld>().0.tick(), 2);
    }
}
