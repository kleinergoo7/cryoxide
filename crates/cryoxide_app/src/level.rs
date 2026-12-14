//! Text level asset parser (`assets/level1.txt` format).
//!
//! Strict parser: unknown directives, malformed numbers, non-finite
//! values, inverted boxes, and bad colors are errors (never silently
//! dropped). The app falls back to a built-in default layout only when
//! no asset file exists at all, and says so on stderr.

use bevy::prelude::Resource;
use cryoxide_core::math::{Aabb, Vec3};

#[derive(Debug, Clone, PartialEq)]
pub struct LevelBox {
    pub aabb: Aabb,
    pub rgb: (u8, u8, u8),
}

#[derive(Debug, Clone, PartialEq, Resource)]
pub struct LevelData {
    pub spawn: Vec3,
    pub boxes: Vec<LevelBox>,
}

impl Default for LevelData {
    fn default() -> Self {
        // Built-in fallback layout (also exercised by the app when no
        // asset file is found).
        Self {
            spawn: Vec3::new(0.0, 1.0, 6.0),
            boxes: vec![
                LevelBox { aabb: Aabb::new(Vec3::new(-3.0, 0.2, -2.0), Vec3::new(0.0, 2.2, 1.0)), rgb: (0x8a, 0x8f, 0x98) },
                LevelBox { aabb: Aabb::new(Vec3::new(2.0, 0.2, -3.0), Vec3::new(5.0, 1.2, -1.0)), rgb: (0xc9, 0x6f, 0x4a) },
            ],
        }
    }
}

impl LevelData {
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut level = LevelData { spawn: Vec3::new(0.0, 1.0, 6.0), boxes: Vec::new() };
        let mut seen_spawn = false;
        for (idx, raw) in text.lines().enumerate() {
            let line_no = idx + 1;
            let line = match raw.find('#') {
                Some(p) => raw[..p].trim(),
                None => raw.trim(),
            };
            if line.is_empty() {
                continue;
            }
            let (directive, rest) = line
                .split_once('=')
                .ok_or_else(|| format!("line {line_no}: expected 'name = values'"))?;
            let directive = directive.trim();
            let rest = rest.trim();
            let nums: Vec<&str> = rest.split_whitespace().collect();
            match directive {
                "spawn" => {
                    if seen_spawn {
                        return Err(format!("line {line_no}: duplicate spawn"));
                    }
                    seen_spawn = true;
                    if nums.len() != 3 {
                        return Err(format!("line {line_no}: spawn expects 3 numbers"));
                    }
                    let v = parse3(&nums, line_no)?;
                    level.spawn = v;
                }
                "box" => {
                    if nums.len() != 7 {
                        return Err(format!("line {line_no}: box expects 6 numbers and a RRGGBB color"));
                    }
                    let min = Vec3::new(parse_f32(nums[0], line_no)?, parse_f32(nums[1], line_no)?, parse_f32(nums[2], line_no)?);
                    let max = Vec3::new(parse_f32(nums[3], line_no)?, parse_f32(nums[4], line_no)?, parse_f32(nums[5], line_no)?);
                    if min.x > max.x || min.y > max.y || min.z > max.z {
                        return Err(format!("line {line_no}: box min must be <= max"));
                    }
                    let rgb = parse_color(nums[6]).map_err(|e| format!("line {line_no}: {e}"))?;
                    level.boxes.push(LevelBox { aabb: Aabb::new(min, max), rgb });
                }
                other => return Err(format!("line {line_no}: unknown directive {other:?}")),
            }
        }
        Ok(level)
    }
}

fn parse3(nums: &[&str], line_no: usize) -> Result<Vec3, String> {
    Ok(Vec3::new(
        parse_f32(nums[0], line_no)?,
        parse_f32(nums[1], line_no)?,
        parse_f32(nums[2], line_no)?,
    ))
}

fn parse_f32(s: &str, line_no: usize) -> Result<f32, String> {
    let v: f32 = s.parse().map_err(|_| format!("line {line_no}: invalid number {s:?}"))?;
    if !v.is_finite() {
        return Err(format!("line {line_no}: non-finite number {s:?}"));
    }
    Ok(v)
}

fn parse_color(s: &str) -> Result<(u8, u8, u8), String> {
    if s.len() != 6 || !s.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!("invalid RRGGBB color {s:?}"));
    }
    let v = u32::from_str_radix(s, 16).map_err(|_| format!("invalid RRGGBB color {s:?}"))?;
    Ok(((v >> 16) as u8, (v >> 8) as u8, v as u8))
}

/// Locate `assets/level1.txt`: explicit env override, then paths
/// relative to the working directory and the executable.
pub fn find_level_file() -> Option<std::path::PathBuf> {
    let mut candidates: Vec<std::path::PathBuf> = Vec::new();
    if let Ok(p) = std::env::var("FPS_LEVEL") {
        candidates.push(p.into());
    }
    candidates.push("assets/level1.txt".into());
    candidates.push("crates/cryoxide_app/assets/level1.txt".into());
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("../../assets/level1.txt"));
            candidates.push(dir.join("../assets/level1.txt"));
            candidates.push(dir.join("assets/level1.txt"));
        }
    }
    candidates.into_iter().find(|p| p.is_file())
}

/// Locate `assets/terrain1.txt` (same search rules as the level file).
pub fn find_terrain_file() -> Option<std::path::PathBuf> {
    let mut candidates: Vec<std::path::PathBuf> = Vec::new();
    if let Ok(p) = std::env::var("FPS_TERRAIN") {
        candidates.push(p.into());
    }
    candidates.push("assets/terrain1.txt".into());
    candidates.push("crates/cryoxide_app/assets/terrain1.txt".into());
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("../../assets/terrain1.txt"));
            candidates.push(dir.join("../assets/terrain1.txt"));
            candidates.push(dir.join("assets/terrain1.txt"));
        }
    }
    candidates.into_iter().find(|p| p.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_spawn_and_boxes() {
        let lvl = LevelData::parse(
            "# comment\nspawn = 1 2 3\nbox = -1 0 -1 1 2 1 ff8040\nbox = 5 0 5 6 1 6 00ff00 # trailing\n",
        )
        .unwrap();
        assert_eq!(lvl.spawn, Vec3::new(1.0, 2.0, 3.0));
        assert_eq!(lvl.boxes.len(), 2);
        assert_eq!(lvl.boxes[0].rgb, (0xff, 0x80, 0x40));
        assert_eq!(lvl.boxes[1].aabb.max, Vec3::new(6.0, 1.0, 6.0));
    }

    #[test]
    fn rejects_malformed_levels() {
        assert!(LevelData::parse("bogus = 1").is_err());
        assert!(LevelData::parse("spawn = 1 2").is_err());
        assert!(LevelData::parse("spawn = 1 2 3\nspawn = 1 2 3").is_err());
        assert!(LevelData::parse("box = 2 0 0 1 1 1 aabbcc").is_err()); // min > max
        assert!(LevelData::parse("box = 0 0 0 1 1 1 zzzzzz").is_err()); // bad color
        assert!(LevelData::parse("box = 0 0 inf 1 1 1 aabbcc").is_err()); // non-finite
        assert!(LevelData::parse("no equals sign").is_err());
    }

    #[test]
    fn bundled_terrain_asset_parses() {
        let text = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/terrain1.txt"
        ))
        .expect("workspace assets/terrain1.txt must exist");
        let tf = cryoxide_core::terrain::Heightfield::parse(&text).unwrap();
        assert_eq!((tf.width, tf.depth), (13, 13));
        assert!(tf.height_at(0.0, 0.0).unwrap() > 1.5);
    }

    #[test]
    fn bundled_asset_parses() {
        let text = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/level1.txt"
        ))
        .expect("workspace assets/level1.txt must exist");
        let lvl = LevelData::parse(&text).unwrap();
        assert!(!lvl.boxes.is_empty());
    }
}
