//! Structured telemetry events emitted by the simulation.
//!
//! Events make intermediate trajectories observable (not just final
//! state), which differential testing compares tick-by-tick. `to_jsonl`
//! renders one event per line with a small, dependency-free JSON writer.

use crate::ai::AiState;
use crate::inventory::{AbilityKind, ItemKind};

#[derive(Debug, Clone, PartialEq)]
pub enum EventKind {
    Spawned,
    Despawned,
    Died,
    Jumped,
    Landed,
    Damaged { amount: f32, health_after: f32 },
    /// Physics contact. `other` is the other body id for body-body
    /// contacts, or `None` for static/terrain/ground contacts.
    Contact { other: Option<u64>, penetration: f32 },
    PickedUp { amount: f32, health_after: f32 },
    ProjectileExpired,
    ItemUsed { kind: ItemKind },
    AbilityUsed { kind: AbilityKind, health_after: f32 },
    ProjectileHit { target: u64 },
    AiStateChanged { state: AiState },
    VehicleEntered { vehicle: u64 },
    VehicleExited { vehicle: u64 },
    ColliderDestroyed { collider_index: usize },
    VegetationDestroyed { id: u64 },
    BodySlept,
    BodyWoke,
    JointBroken { joint: u64 },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub tick: u64,
    pub entity: u64,
    pub kind: EventKind,
}

impl Event {
    pub fn to_json_line(&self) -> String {
        let kind = match &self.kind {
            EventKind::Spawned => "\"Spawned\"".to_string(),
            EventKind::Despawned => "\"Despawned\"".to_string(),
            EventKind::Died => "\"Died\"".to_string(),
            EventKind::Jumped => "\"Jumped\"".to_string(),
            EventKind::Landed => "\"Landed\"".to_string(),
            EventKind::Damaged { amount, health_after } => {
                format!("{{\"Damaged\":{{\"amount\":{},\"health_after\":{}}}}}",
                        json_f32(*amount), json_f32(*health_after))
            }
            EventKind::Contact { other, penetration } => {
                let other_s = match other {
                    Some(id) => id.to_string(),
                    None => "null".to_string(),
                };
                format!("{{\"Contact\":{{\"other\":{other_s},\"penetration\":{}}}}}",
                        json_f32(*penetration))
            }
            EventKind::PickedUp { amount, health_after } => {
                format!("{{\"PickedUp\":{{\"amount\":{},\"health_after\":{}}}}}",
                        json_f32(*amount), json_f32(*health_after))
            }
            EventKind::ProjectileExpired => "\"ProjectileExpired\"".to_string(),
            EventKind::ItemUsed { kind } => {
                format!("{{\"ItemUsed\":{{\"kind\":{}}}}}", *kind as u8)
            }
            EventKind::AbilityUsed { kind, health_after } => {
                format!(
                    "{{\"AbilityUsed\":{{\"kind\":{},\"health_after\":{}}}}}",
                    *kind as u8,
                    json_f32(*health_after)
                )
            }
            EventKind::ProjectileHit { target } => {
                format!("{{\"ProjectileHit\":{{\"target\":{target}}}}}")
            }
            EventKind::AiStateChanged { state } => {
                format!("{{\"AiStateChanged\":{{\"state\":{}}}}}", *state as u8)
            }
            EventKind::VehicleEntered { vehicle } => {
                format!("{{\"VehicleEntered\":{{\"vehicle\":{vehicle}}}}}")
            }
            EventKind::VehicleExited { vehicle } => {
                format!("{{\"VehicleExited\":{{\"vehicle\":{vehicle}}}}}")
            }
            EventKind::ColliderDestroyed { collider_index } => {
                format!("{{\"ColliderDestroyed\":{{\"collider_index\":{collider_index}}}}}")
            }
            EventKind::VegetationDestroyed { id } => {
                format!("{{\"VegetationDestroyed\":{{\"id\":{id}}}}}")
            }
            EventKind::BodySlept => "\"BodySlept\"".to_string(),
            EventKind::BodyWoke => "\"BodyWoke\"".to_string(),
            EventKind::JointBroken { joint } => {
                format!("{{\"JointBroken\":{{\"joint\":{joint}}}}}")
            }
        };
        format!(
            "{{\"tick\":{},\"entity\":{},\"kind\":{}}}\n",
            self.tick, self.entity, kind
        )
    }
}

/// Deterministic, dependency-free `f32` JSON rendering (shortest
/// round-trip representation via `Display`, non-finite values rendered
/// as `null` so the output is always valid JSON).
pub fn json_f32(v: f32) -> String {
    if v.is_finite() {
        format!("{v}")
    } else {
        "null".to_string()
    }
}

/// JSON string escaping for the small subset of fields we emit.
pub fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_json_lines() {
        let e = Event { tick: 7, entity: 3, kind: EventKind::Jumped };
        assert_eq!(e.to_json_line(), "{\"tick\":7,\"entity\":3,\"kind\":\"Jumped\"}\n");
        let d = Event {
            tick: 1,
            entity: 2,
            kind: EventKind::Damaged { amount: 12.5, health_after: 87.5 },
        };
        assert_eq!(
            d.to_json_line(),
            "{\"tick\":1,\"entity\":2,\"kind\":{\"Damaged\":{\"amount\":12.5,\"health_after\":87.5}}}\n"
        );
    }

    #[test]
    fn json_f32_nonfinite_is_null_and_escape_works() {
        assert_eq!(json_f32(f32::INFINITY), "null");
        assert_eq!(json_f32(f32::NAN), "null");
        assert_eq!(json_escape("a\"b\\c\nd"), "\"a\\\"b\\\\c\\nd\"");
    }
}
