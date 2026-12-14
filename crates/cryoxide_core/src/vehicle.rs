//! Ground vehicles: planar kinematic (bicycle-model) driving.
//!
//! Provisional but deterministic: yaw rate follows the bicycle
//! relation `speed / wheelbase * tan(steer_angle)` (no turning at
//! standstill), steering angle slews toward the input at a fixed
//! rate, and the chassis y snaps to the sampled surface height
//! (terrain/ground plane). Static-box collision is handled by the
//! simulation (per-axis position cancellation), not here.

use crate::math::Vec3;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VehicleConfig {
    pub max_speed: f32,
    pub reverse_max_speed: f32,
    pub engine_accel: f32,
    pub brake_decel: f32,
    /// Quadratic-ish drag coefficient: `speed -= drag * speed * dt`.
    pub drag: f32,
    pub wheelbase: f32,
    /// Steering lock at full input, radians.
    pub max_steer_angle: f32,
    /// Steering slew rate (full-lock per second).
    pub steer_rate: f32,
    /// Footprint radius for static collision / enter range checks.
    pub radius: f32,
}

impl VehicleConfig {
    pub fn validate(&self) -> Result<(), String> {
        let positive = [
            (self.max_speed, "max_speed"),
            (self.reverse_max_speed, "reverse_max_speed"),
            (self.engine_accel, "engine_accel"),
            (self.brake_decel, "brake_decel"),
            (self.wheelbase, "wheelbase"),
            (self.max_steer_angle, "max_steer_angle"),
            (self.steer_rate, "steer_rate"),
            (self.radius, "radius"),
        ];
        for (v, name) in positive {
            if !(v > 0.0 && v.is_finite()) {
                return Err(format!("{name} must be finite and > 0"));
            }
        }
        if !(self.drag >= 0.0 && self.drag.is_finite()) {
            return Err("drag must be finite and >= 0".to_string());
        }
        if self.max_steer_angle >= std::f32::consts::FRAC_PI_2 {
            return Err("max_steer_angle must be < pi/2".to_string());
        }
        Ok(())
    }
}

impl Default for VehicleConfig {
    fn default() -> Self {
        Self {
            max_speed: 28.0,
            reverse_max_speed: 8.0,
            engine_accel: 9.0,
            brake_decel: 18.0,
            drag: 0.35,
            wheelbase: 2.8,
            max_steer_angle: 0.55,
            steer_rate: 2.5,
            radius: 1.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct VehicleInput {
    /// -1 (reverse) .. 1 (full throttle).
    pub throttle: f32,
    /// -1 (full left) .. 1 (full right), clamped.
    pub steer: f32,
    pub brake: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Vehicle {
    pub id: u64,
    /// Ground (feet) position at vehicle centre.
    pub position: Vec3,
    /// Heading yaw, same convention as the app camera:
    /// forward = (sin(yaw), 0, -cos(yaw)).
    pub yaw: f32,
    /// Signed forward speed m/s.
    pub speed: f32,
    /// Smoothed steering in [-1, 1].
    pub steering: f32,
    pub driver: Option<u64>,
    pub config: VehicleConfig,
}

impl Vehicle {
    pub fn new(id: u64, position: Vec3, yaw: f32, config: VehicleConfig) -> Self {
        Self { id, position, yaw: yaw_normalized(yaw), speed: 0.0, steering: 0.0, driver: None, config }
    }

    pub fn forward(&self) -> Vec3 {
        Vec3::new(self.yaw.sin(), 0.0, -self.yaw.cos())
    }

    pub fn right(&self) -> Vec3 {
        Vec3::new(self.yaw.cos(), 0.0, self.yaw.sin())
    }

    /// Advance one tick on a flat surface at height `surface_y`.
    /// Static collision is the caller's job (see `Simulation`).
    pub fn step(&mut self, input: &VehicleInput, dt: f32, surface_y: f32) {
        let cfg = &self.config;
        let steer_target = input.steer.clamp(-1.0, 1.0);
        let max_delta = cfg.steer_rate * dt;
        self.steering += (steer_target - self.steering).clamp(-max_delta, max_delta);

        if input.brake && self.speed.abs() > 0.0 {
            let decel = cfg.brake_decel * dt;
            self.speed = if self.speed > 0.0 {
                (self.speed - decel).max(0.0)
            } else {
                (self.speed + decel).min(0.0)
            };
        } else {
            self.speed += input.throttle.clamp(-1.0, 1.0) * cfg.engine_accel * dt;
        }
        self.speed -= cfg.drag * self.speed * dt;
        self.speed = self.speed.clamp(-cfg.reverse_max_speed, cfg.max_speed);

        let steer_angle = self.steering * cfg.max_steer_angle;
        let yaw_rate = self.speed / cfg.wheelbase * steer_angle.tan();
        self.yaw = yaw_normalized(self.yaw + yaw_rate * dt);

        let forward = self.forward();
        self.position.x += forward.x * self.speed * dt;
        self.position.z += forward.z * self.speed * dt;
        self.position.y = surface_y;
    }
}

pub fn yaw_normalized(yaw: f32) -> f32 {
    let tau = std::f32::consts::TAU;
    let mut y = yaw % tau;
    if y < 0.0 {
        y += tau;
    }
    y
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vehicle() -> Vehicle {
        Vehicle::new(1, Vec3::ZERO, 0.0, VehicleConfig::default())
    }

    #[test]
    fn accelerates_and_clamps_at_max_speed() {
        // Drag-free config so the clamp itself is what bounds speed
        // (default drag gives a ~25.7 m/s terminal velocity instead).
        let mut cfg = VehicleConfig::default();
        cfg.drag = 0.0;
        let mut v = Vehicle::new(1, Vec3::ZERO, 0.0, cfg);
        let input = VehicleInput { throttle: 1.0, steer: 0.0, brake: false };
        for _ in 0..600 {
            v.step(&input, 0.1, 0.0);
        }
        assert_eq!(v.speed, v.config.max_speed);
        assert!(v.position.z < 0.0, "yaw 0 faces -Z: z={}", v.position.z);
    }

    #[test]
    fn reverse_clamps_and_brake_stops() {
        let mut v = vehicle();
        v.step(&VehicleInput { throttle: -1.0, steer: 0.0, brake: false }, 0.1, 0.0);
        for _ in 0..200 {
            v.step(&VehicleInput { throttle: -1.0, steer: 0.0, brake: false }, 0.1, 0.0);
        }
        assert_eq!(v.speed, -v.config.reverse_max_speed);
        for _ in 0..100 {
            v.step(&VehicleInput { throttle: 0.0, steer: 0.0, brake: true }, 0.1, 0.0);
        }
        assert_eq!(v.speed, 0.0);
    }

    #[test]
    fn no_turn_at_standstill_turns_when_moving() {
        let mut v = vehicle();
        let steer_only = VehicleInput { throttle: 0.0, steer: 1.0, brake: false };
        for _ in 0..50 {
            v.step(&steer_only, 0.1, 0.0);
        }
        assert_eq!(v.yaw, 0.0);
        assert_eq!(v.steering, 1.0); // slew saturated after 0.4s
        // Now drive forward with full right steer: yaw must grow.
        let drive = VehicleInput { throttle: 1.0, steer: 1.0, brake: false };
        for _ in 0..50 {
            v.step(&drive, 0.1, 0.0);
        }
        assert!(v.yaw > 0.5, "yaw should turn right: {}", v.yaw);
        assert!(v.position.x > 0.0, "turning right from -Z heads +X eventually: {:?}", v.position);
    }

    #[test]
    fn steering_slew_is_rate_limited() {
        let mut v = vehicle();
        v.step(&VehicleInput { throttle: 0.0, steer: 1.0, brake: false }, 0.1, 0.0);
        // steer_rate 2.5/s * 0.1s = 0.25 per tick.
        assert!((v.steering - 0.25).abs() < 1e-6, "{}", v.steering);
        v.step(&VehicleInput { throttle: 0.0, steer: -1.0, brake: false }, 0.1, 0.0);
        assert_eq!(v.steering, 0.0);
    }

    #[test]
    fn surface_y_snaps_and_yaw_wraps() {
        let mut v = vehicle();
        v.yaw = 3.0 * std::f32::consts::TAU + 0.5;
        v.step(&VehicleInput::default(), 0.1, 2.5);
        assert_eq!(v.position.y, 2.5);
        assert!(v.yaw >= 0.0 && v.yaw < std::f32::consts::TAU);
        assert!((v.yaw - 0.5).abs() < 1e-5);
        assert_eq!(yaw_normalized(-0.25), std::f32::consts::TAU - 0.25);
    }

    #[test]
    fn vehicle_matches_python_oracle() {
        // Independent differential: tools/vehicle_oracle.py
        // reimplements the bicycle-model spec in float64.
        // Regenerate with `python3 tools/vehicle_oracle.py`.
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../analysis/fixtures/vehicle_oracle.txt");
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("vehicle fixture {}: {e}", path.display()));
        let mut v: Option<Vehicle> = None;
        let mut ticks = 0usize;
        for line in text.lines() {
            let t: Vec<&str> = line.split_whitespace().collect();
            if t.is_empty() {
                continue;
            }
            match t[0] {
                "config" => {
                    let start_yaw: f32 = t[1].strip_prefix("start_yaw=").unwrap().parse().unwrap();
                    v = Some(Vehicle::new(1, Vec3::ZERO, start_yaw, VehicleConfig::default()));
                }
                "surface" => {}
                "in" => {
                    let inp = VehicleInput {
                        throttle: t[2].parse().unwrap(),
                        steer: t[3].parse().unwrap(),
                        brake: t[4] == "1",
                    };
                    let dt: f32 = t[5].parse().unwrap();
                    let sy: f32 = t[6].parse().unwrap();
                    v.as_mut().unwrap().step(&inp, dt, sy);
                }
                "state" => {
                    let v = v.as_ref().unwrap();
                    let e: Vec<f32> = t[2..].iter().map(|x| x.parse().unwrap()).collect();
                    let tick: usize = t[1].parse().unwrap();
                    let pos = v.position;
                    assert!(
                        (pos.x - e[0]).abs() <= 5e-3 && (pos.y - e[1]).abs() <= 1e-6 && (pos.z - e[2]).abs() <= 5e-3,
                        "tick {tick} pos {pos:?} vs [{}, {}, {}]",
                        e[0],
                        e[1],
                        e[2]
                    );
                    let dyaw = (v.yaw - e[3]).abs();
                    let dyaw = dyaw.min(std::f32::consts::TAU - dyaw);
                    assert!(dyaw <= 3e-3, "tick {tick} yaw {} vs {}", v.yaw, e[3]);
                    assert!(
                        (v.speed - e[4]).abs() <= 3e-3,
                        "tick {tick} speed {} vs {}",
                        v.speed,
                        e[4]
                    );
                    assert!(
                        (v.steering - e[5]).abs() <= 1e-5,
                        "tick {tick} steering {} vs {}",
                        v.steering,
                        e[5]
                    );
                    ticks += 1;
                }
                other => panic!("unknown fixture line {other}"),
            }
        }
        assert_eq!(ticks, 1200, "oracle tick count");
    }

    #[test]
    fn config_validation() {
        assert!(VehicleConfig::default().validate().is_ok());
        let mut bad = VehicleConfig::default();
        bad.wheelbase = 0.0;
        assert!(bad.validate().is_err());
        let mut bad = VehicleConfig::default();
        bad.max_steer_angle = 2.0;
        assert!(bad.validate().is_err());
        let mut bad = VehicleConfig::default();
        bad.drag = -1.0;
        assert!(bad.validate().is_err());
    }
}
