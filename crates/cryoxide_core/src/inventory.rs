//! Inventory stacks and cooldown abilities.
//!
//! Pure data + per-entity operations used by `Simulation`:
//! - `ItemKind::Medkit` heals [`MEDKIT_HEAL`] on use (not consumed
//!   at full health); `ItemKind::Grenade` throws a damaging
//!   projectile ([`GRENADE_DAMAGE`] on entity impact).
//! - `AbilityKind::Dash` sets horizontal velocity along a supplied
//!   direction; `AbilityKind::Surge` heals [`SURGE_HEAL`]. Both are
//!   gated by per-entity ready-at ticks (cooldowns in ticks).
//!
//! Determinism: stacks/cooldowns are ordered `Vec`s keyed by the
//! small enum kinds (never hash iteration).

/// Maximum units held per item kind.
pub const MAX_STACK: u32 = 99;
pub const MEDKIT_HEAL: f32 = 50.0;
pub const GRENADE_DAMAGE: f32 = 40.0;
pub const GRENADE_SPEED: f32 = 12.0;
pub const GRENADE_TTL_TICKS: u32 = 300;
pub const DASH_SPEED: f32 = 8.0;
pub const SURGE_HEAL: f32 = 20.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ItemKind {
    Medkit = 0,
    Grenade = 1,
}

impl ItemKind {
    pub fn from_byte(b: u8) -> Option<Self> {
        match b {
            0 => Some(Self::Medkit),
            1 => Some(Self::Grenade),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InventoryStack {
    pub kind: ItemKind,
    pub count: u32,
}

impl InventoryStack {
    pub fn validate(&self) -> Result<(), String> {
        if self.count == 0 {
            return Err("stack count must be > 0".to_string());
        }
        if self.count > MAX_STACK {
            return Err(format!("stack count {} exceeds cap {MAX_STACK}", self.count));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum AbilityKind {
    Dash = 0,
    Surge = 1,
}

impl AbilityKind {
    pub fn cooldown_ticks(&self) -> u64 {
        match self {
            Self::Dash => 30,
            Self::Surge => 100,
        }
    }

    pub fn from_byte(b: u8) -> Option<Self> {
        match b {
            0 => Some(Self::Dash),
            1 => Some(Self::Surge),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kind_bytes_roundtrip_and_bounds() {
        assert_eq!(ItemKind::from_byte(0), Some(ItemKind::Medkit));
        assert_eq!(ItemKind::from_byte(1), Some(ItemKind::Grenade));
        assert_eq!(ItemKind::from_byte(2), None);
        assert_eq!(AbilityKind::from_byte(0), Some(AbilityKind::Dash));
        assert_eq!(AbilityKind::from_byte(1), Some(AbilityKind::Surge));
        assert_eq!(AbilityKind::from_byte(9), None);
        assert_eq!(AbilityKind::Dash.cooldown_ticks(), 30);
        assert_eq!(AbilityKind::Surge.cooldown_ticks(), 100);
    }

    #[test]
    fn stack_validation() {
        assert!(InventoryStack { kind: ItemKind::Medkit, count: 1 }.validate().is_ok());
        assert!(InventoryStack { kind: ItemKind::Medkit, count: MAX_STACK }.validate().is_ok());
        assert!(InventoryStack { kind: ItemKind::Medkit, count: 0 }.validate().is_err());
        assert!(InventoryStack { kind: ItemKind::Grenade, count: MAX_STACK + 1 }.validate().is_err());
    }
}
