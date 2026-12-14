//! Engine configuration: a strict, line-oriented `key = value` format.
//!
//! Rules (all covered by tests):
//! - Blank lines and `#` comments (full-line or trailing) are ignored.
//! - Unknown keys, duplicate keys, malformed lines, and out-of-range or
//!   non-finite values are errors — configuration is never silently
//!   partially applied.
//! - Serialization (`to_config_string`) is canonical (fixed key order)
//!   and round-trips through the parser bit-exactly for `f32` fields.

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EngineConfig {
    /// Fixed simulation ticks per second. Range: 1..=1000.
    pub tick_rate_hz: u64,
    /// Seed for the deterministic simulation RNG.
    pub seed: u64,
    /// Downward acceleration magnitude in m/s^2. Finite, >= 0.
    pub gravity: f32,
    /// Y coordinate of the ground plane.
    pub ground_y: f32,
    /// Maximum number of simultaneously alive simulated entities.
    pub max_entities: u32,
    /// Acceleration applied to the player entity by movement input.
    pub player_accel: f32,
    /// Vertical velocity imparted by a jump from the ground.
    pub jump_velocity: f32,
    /// Per-tick velocity retention factor in [0.0, 1.0] (1 = frictionless).
    pub friction: f32,
    /// Maximum ledge height (m) the character controller steps up onto
    /// while grounded. Finite, >= 0.
    pub step_height: f32,
    /// Window width in pixels. Range: 320..=7680.
    pub window_width: u32,
    /// Window height in pixels. Range: 240..=4320.
    pub window_height: u32,
    /// Whether vertical synchronization is enabled.
    pub vsync: bool,
    /// Whether shadows are enabled.
    pub shadows: bool,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            tick_rate_hz: 60,
            seed: 0x5EED_0001,
            gravity: 9.81,
            ground_y: 0.0,
            max_entities: 1024,
            player_accel: 30.0,
            jump_velocity: 5.0,
            friction: 0.98,
            step_height: 0.55,
            window_width: 1280,
            window_height: 720,
            vsync: true,
            shadows: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    MalformedLine { line: usize, text: String },
    UnknownKey { line: usize, key: String },
    DuplicateKey { line: usize, key: String },
    InvalidValue { line: usize, key: String, value: String, reason: String },
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MalformedLine { line, text } => {
                write!(f, "line {line}: malformed (expected 'key = value'): {text:?}")
            }
            Self::UnknownKey { line, key } => write!(f, "line {line}: unknown key {key:?}"),
            Self::DuplicateKey { line, key } => write!(f, "line {line}: duplicate key {key:?}"),
            Self::InvalidValue { line, key, value, reason } => {
                write!(f, "line {line}: invalid value for {key}: {value:?} ({reason})")
            }
        }
    }
}

impl std::error::Error for ConfigError {}

const KEYS: &[&str] = &[
    "tick_rate_hz",
    "seed",
    "gravity",
    "ground_y",
    "max_entities",
    "player_accel",
    "jump_velocity",
    "friction",
    "step_height",
    "window_width",
    "window_height",
    "vsync",
    "shadows",
];

impl EngineConfig {
    pub fn parse(text: &str) -> Result<Self, ConfigError> {
        let mut cfg = Self::default();
        let mut seen: Vec<&str> = Vec::new();
        for (idx, raw_line) in text.lines().enumerate() {
            let line_no = idx + 1;
            let without_comment = match raw_line.find('#') {
                Some(pos) => &raw_line[..pos],
                None => raw_line,
            };
            let line = without_comment.trim();
            if line.is_empty() {
                continue;
            }
            let mut parts = line.splitn(2, '=');
            let key = parts.next().unwrap_or("").trim();
            let value_str = match parts.next() {
                Some(v) => v.trim(),
                None => {
                    return Err(ConfigError::MalformedLine {
                        line: line_no,
                        text: raw_line.to_string(),
                    })
                }
            };
            if value_str.is_empty() || value_str.contains('=') || key.is_empty() {
                return Err(ConfigError::MalformedLine {
                    line: line_no,
                    text: raw_line.to_string(),
                });
            }
            if !KEYS.contains(&key) {
                return Err(ConfigError::UnknownKey { line: line_no, key: key.to_string() });
            }
            if seen.contains(&key) {
                return Err(ConfigError::DuplicateKey { line: line_no, key: key.to_string() });
            }
            seen.push(match key {
                "tick_rate_hz" => "tick_rate_hz",
                "seed" => "seed",
                "gravity" => "gravity",
                "ground_y" => "ground_y",
                "max_entities" => "max_entities",
                "player_accel" => "player_accel",
                "jump_velocity" => "jump_velocity",
                "step_height" => "step_height",
                "window_width" => "window_width",
                "window_height" => "window_height",
                "vsync" => "vsync",
                "shadows" => "shadows",
                _ => "friction",
            });

            let invalid = |reason: &str| ConfigError::InvalidValue {
                line: line_no,
                key: key.to_string(),
                value: value_str.to_string(),
                reason: reason.to_string(),
            };
            match key {
                "tick_rate_hz" => {
                    let v: u64 = value_str.parse().map_err(|_| invalid("expected unsigned integer"))?;
                    if !(1..=1000).contains(&v) {
                        return Err(invalid("tick_rate_hz must be in 1..=1000"));
                    }
                    cfg.tick_rate_hz = v;
                }
                "seed" => {
                    cfg.seed = value_str.parse().map_err(|_| invalid("expected unsigned 64-bit integer"))?;
                }
                "gravity" => {
                    let v = parse_finite_f32(value_str).ok_or_else(|| invalid("expected finite number >= 0"))?;
                    if v < 0.0 { return Err(invalid("gravity must be >= 0")); }
                    cfg.gravity = v;
                }
                "ground_y" => {
                    cfg.ground_y = parse_finite_f32(value_str).ok_or_else(|| invalid("expected finite number"))?;
                }
                "max_entities" => {
                    let v: u32 = value_str.parse().map_err(|_| invalid("expected unsigned integer"))?;
                    if !(1..=1_000_000).contains(&v) {
                        return Err(invalid("max_entities must be in 1..=1000000"));
                    }
                    cfg.max_entities = v;
                }
                "player_accel" => {
                    let v = parse_finite_f32(value_str).ok_or_else(|| invalid("expected finite number >= 0"))?;
                    if v < 0.0 { return Err(invalid("player_accel must be >= 0")); }
                    cfg.player_accel = v;
                }
                "jump_velocity" => {
                    let v = parse_finite_f32(value_str).ok_or_else(|| invalid("expected finite number >= 0"))?;
                    if v < 0.0 { return Err(invalid("jump_velocity must be >= 0")); }
                    cfg.jump_velocity = v;
                }
                "friction" => {
                    let v = parse_finite_f32(value_str).ok_or_else(|| invalid("expected finite number in [0, 1]"))?;
                    if !(0.0..=1.0).contains(&v) { return Err(invalid("friction must be in [0, 1]")); }
                    cfg.friction = v;
                }
                "step_height" => {
                    let v = parse_finite_f32(value_str).ok_or_else(|| invalid("expected finite number >= 0"))?;
                    if v < 0.0 { return Err(invalid("step_height must be >= 0")); }
                    cfg.step_height = v;
                }
                "window_width" => {
                    let v: u32 = value_str.parse().map_err(|_| invalid("expected unsigned integer"))?;
                    if !(320..=7680).contains(&v) {
                        return Err(invalid("window_width must be in 320..=7680"));
                    }
                    cfg.window_width = v;
                }
                "window_height" => {
                    let v: u32 = value_str.parse().map_err(|_| invalid("expected unsigned integer"))?;
                    if !(240..=4320).contains(&v) {
                        return Err(invalid("window_height must be in 240..=4320"));
                    }
                    cfg.window_height = v;
                }
                "vsync" => {
                    cfg.vsync = parse_bool(value_str)
                        .ok_or_else(|| invalid("expected boolean (true/false/1/0)"))?;
                }
                "shadows" => {
                    cfg.shadows = parse_bool(value_str)
                        .ok_or_else(|| invalid("expected boolean (true/false/1/0)"))?;
                }
                _ => unreachable!(),
            }
        }
        Ok(cfg)
    }

    pub fn to_config_string(&self) -> String {
        format!(
            "tick_rate_hz = {}\nseed = {}\ngravity = {}\nground_y = {}\nmax_entities = {}\nplayer_accel = {}\njump_velocity = {}\nfriction = {}\nstep_height = {}\nwindow_width = {}\nwindow_height = {}\nvsync = {}\nshadows = {}\n",
            self.tick_rate_hz,
            self.seed,
            self.gravity,
            self.ground_y,
            self.max_entities,
            self.player_accel,
            self.jump_velocity,
            self.friction,
            self.step_height,
            self.window_width,
            self.window_height,
            self.vsync,
            self.shadows,
        )
    }
}

/// Parses a boolean value. Accepted spellings: `true`/`false`/`1`/`0`;
/// anything else is invalid.
fn parse_bool(s: &str) -> Option<bool> {
    match s {
        "true" | "1" => Some(true),
        "false" | "0" => Some(false),
        _ => None,
    }
}

fn parse_finite_f32(s: &str) -> Option<f32> {
    let v: f32 = s.parse().ok()?;
    v.is_finite().then_some(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_text_gives_defaults() {
        assert_eq!(EngineConfig::parse("").unwrap(), EngineConfig::default());
        assert_eq!(EngineConfig::parse("\n# only a comment\n\n").unwrap(), EngineConfig::default());
    }

    #[test]
    fn parses_all_keys_and_inline_comment() {
        let cfg = EngineConfig::parse(
            "tick_rate_hz = 120 # fast\nseed = 42\ngravity = 3.5\nground_y = -2\n\
             max_entities = 7\nplayer_accel = 10\njump_velocity = 2.5\nfriction = 0.5\n\
             step_height = 0.25\nwindow_width = 1600\nwindow_height = 900\n\
             vsync = false\nshadows = 0\n",
        )
        .unwrap();
        assert_eq!(cfg.tick_rate_hz, 120);
        assert_eq!(cfg.seed, 42);
        assert_eq!(cfg.gravity, 3.5);
        assert_eq!(cfg.ground_y, -2.0);
        assert_eq!(cfg.max_entities, 7);
        assert_eq!(cfg.player_accel, 10.0);
        assert_eq!(cfg.jump_velocity, 2.5);
        assert_eq!(cfg.friction, 0.5);
        assert_eq!(cfg.step_height, 0.25);
        assert_eq!(cfg.window_width, 1600);
        assert_eq!(cfg.window_height, 900);
        assert!(!cfg.vsync);
        assert!(!cfg.shadows);
    }

    #[test]
    fn window_presentation_defaults() {
        let cfg = EngineConfig::default();
        assert_eq!(cfg.window_width, 1280);
        assert_eq!(cfg.window_height, 720);
        assert!(cfg.vsync);
        assert!(cfg.shadows);
        assert_eq!(EngineConfig::parse("").unwrap().window_width, 1280);
        assert_eq!(EngineConfig::parse("").unwrap().window_height, 720);
        assert!(EngineConfig::parse("").unwrap().vsync);
        assert!(EngineConfig::parse("").unwrap().shadows);
    }

    #[test]
    fn window_size_boundaries() {
        assert_eq!(EngineConfig::parse("window_width = 320").unwrap().window_width, 320);
        assert_eq!(EngineConfig::parse("window_width = 7680").unwrap().window_width, 7680);
        assert!(matches!(
            EngineConfig::parse("window_width = 319"),
            Err(ConfigError::InvalidValue { .. })
        ));
        assert!(matches!(
            EngineConfig::parse("window_width = 7681"),
            Err(ConfigError::InvalidValue { .. })
        ));
        assert_eq!(EngineConfig::parse("window_height = 240").unwrap().window_height, 240);
        assert_eq!(EngineConfig::parse("window_height = 4320").unwrap().window_height, 4320);
        assert!(matches!(
            EngineConfig::parse("window_height = 239"),
            Err(ConfigError::InvalidValue { .. })
        ));
        assert!(matches!(
            EngineConfig::parse("window_height = 4321"),
            Err(ConfigError::InvalidValue { .. })
        ));
        // Non-integer / negative / overflow values are InvalidValue, never silent.
        assert!(matches!(
            EngineConfig::parse("window_width = -1"),
            Err(ConfigError::InvalidValue { .. })
        ));
        assert!(matches!(
            EngineConfig::parse("window_width = 12.5"),
            Err(ConfigError::InvalidValue { .. })
        ));
        assert!(matches!(
            EngineConfig::parse("window_height = -1"),
            Err(ConfigError::InvalidValue { .. })
        ));
        assert!(matches!(
            EngineConfig::parse("window_height = 12.5"),
            Err(ConfigError::InvalidValue { .. })
        ));
    }

    #[test]
    fn bool_parsing_variants_and_invalid() {
        assert!(EngineConfig::parse("vsync = true").unwrap().vsync);
        assert!(!EngineConfig::parse("vsync = false").unwrap().vsync);
        assert!(EngineConfig::parse("vsync = 1").unwrap().vsync);
        assert!(!EngineConfig::parse("vsync = 0").unwrap().vsync);
        assert!(EngineConfig::parse("shadows = true").unwrap().shadows);
        assert!(!EngineConfig::parse("shadows = false").unwrap().shadows);
        assert!(EngineConfig::parse("shadows = 1").unwrap().shadows);
        assert!(!EngineConfig::parse("shadows = 0").unwrap().shadows);
        for bad in ["yes", "no", "on", "off", "TRUE", "True", "2", "-1", "tru", "enabled"] {
            assert!(
                matches!(
                    EngineConfig::parse(&format!("vsync = {bad}")),
                    Err(ConfigError::InvalidValue { .. })
                ),
                "vsync = {bad} must be InvalidValue"
            );
            assert!(
                matches!(
                    EngineConfig::parse(&format!("shadows = {bad}")),
                    Err(ConfigError::InvalidValue { .. })
                ),
                "shadows = {bad} must be InvalidValue"
            );
        }
    }

    #[test]
    fn duplicate_window_presentation_keys_are_rejected() {
        for text in [
            "window_width = 800\nwindow_width = 1024",
            "window_height = 600\nwindow_height = 768",
            "vsync = true\nvsync = false",
            "shadows = true\nshadows = 0",
        ] {
            assert!(
                matches!(
                    EngineConfig::parse(text),
                    Err(ConfigError::DuplicateKey { .. })
                ),
                "{text:?} must be DuplicateKey"
            );
        }
    }

    #[test]
    fn serialization_emits_window_presentation_keys_in_canonical_order() {
        assert_eq!(
            EngineConfig::default().to_config_string(),
            "tick_rate_hz = 60\nseed = 1592590337\ngravity = 9.81\nground_y = 0\n\
             max_entities = 1024\nplayer_accel = 30\njump_velocity = 5\nfriction = 0.98\n\
             step_height = 0.55\nwindow_width = 1280\nwindow_height = 720\nvsync = true\n\
             shadows = true\n"
        );
    }

    #[test]
    fn roundtrip_is_bit_exact() {
        let mut cfg = EngineConfig::default();
        cfg.gravity = 1.0 / 3.0;
        cfg.friction = 0.1;
        cfg.seed = u64::MAX;
        cfg.window_width = 1920;
        cfg.window_height = 1080;
        cfg.vsync = false;
        cfg.shadows = false;
        let text = cfg.to_config_string();
        assert_eq!(EngineConfig::parse(&text).unwrap(), cfg);
        // Defaults (window/presentation included) also round-trip.
        let cfg = EngineConfig::default();
        assert_eq!(EngineConfig::parse(&cfg.to_config_string()).unwrap(), cfg);
    }

    #[test]
    fn boundary_values() {
        assert!(EngineConfig::parse("tick_rate_hz = 1").is_ok());
        assert!(EngineConfig::parse("tick_rate_hz = 1000").is_ok());
        assert!(EngineConfig::parse("tick_rate_hz = 0").is_err());
        assert!(EngineConfig::parse("tick_rate_hz = 1001").is_err());
        assert!(EngineConfig::parse("friction = 0").is_ok());
        assert!(EngineConfig::parse("friction = 1").is_ok());
        assert!(EngineConfig::parse("friction = 1.0001").is_err());
        assert!(EngineConfig::parse("gravity = 0").is_ok());
        assert!(EngineConfig::parse("gravity = -0.1").is_err());
        assert!(EngineConfig::parse("max_entities = 0").is_err());
        assert!(EngineConfig::parse("step_height = 0").is_ok());
        assert!(EngineConfig::parse("step_height = -0.1").is_err());
    }

    #[test]
    fn rejects_malformed_unknown_duplicate_and_nonfinite() {
        assert!(matches!(
            EngineConfig::parse("no equals here"),
            Err(ConfigError::MalformedLine { .. })
        ));
        assert!(matches!(
            EngineConfig::parse("bogus = 1"),
            Err(ConfigError::UnknownKey { .. })
        ));
        assert!(matches!(
            EngineConfig::parse("seed = 1\nseed = 2"),
            Err(ConfigError::DuplicateKey { .. })
        ));
        assert!(EngineConfig::parse("gravity = inf").is_err());
        assert!(EngineConfig::parse("gravity = NaN").is_err());
        assert!(EngineConfig::parse("gravity = ").is_err());
        assert!(EngineConfig::parse("seed = 18446744073709551616").is_err()); // u64 overflow
        assert!(EngineConfig::parse("seed = -1").is_err());
    }
}
