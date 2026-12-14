//! Heightfield terrain: grid surface sampled bilinearly.
//!
//! Asset format (plain text, strict parser — see `parse`):
//! ```text
//! # comment
//! origin = <x> <z>
//! cell = <cell_size_m>
//! width = <points along x, >= 2>
//! depth = <points along z, >= 2>
//! heights =
//! <depth rows, each with <width> finite heights>
//! ```
//! Grid point `(ix, iz)` sits at `(origin_x + ix*cell, origin_z + iz*cell)`;
//! `height_at` bilinearly interpolates between points and returns
//! `None` outside the grid domain.

use crate::math::Vec3;

/// Allocation bound: exactly one full Crysis island heightmap
/// (4096² samples at 2 m unit size = 8192 m across, 67 MB of f32).
/// Larger inputs stay rejected; smaller grids are unaffected.
pub const MAX_TERRAIN_POINTS: usize = 4096;
pub const MAX_TERRAIN_CELLS: usize = 4096 * 4096;

#[derive(Debug, Clone, PartialEq)]
pub struct Heightfield {
    pub origin_x: f32,
    pub origin_z: f32,
    pub cell_size: f32,
    pub width: u32,
    pub depth: u32,
    /// Row-major heights, `depth * width` entries, finite.
    pub heights: Vec<f32>,
}

impl Heightfield {
    pub fn new(
        origin_x: f32,
        origin_z: f32,
        cell_size: f32,
        width: u32,
        depth: u32,
        heights: Vec<f32>,
    ) -> Result<Self, String> {
        if !origin_x.is_finite() || !origin_z.is_finite() {
            return Err("origin must be finite".to_string());
        }
        if !cell_size.is_finite() || cell_size <= 0.0 {
            return Err("cell_size must be finite and > 0".to_string());
        }
        if width < 2 || depth < 2 || width > MAX_TERRAIN_POINTS as u32 || depth > MAX_TERRAIN_POINTS as u32 {
            return Err(format!("width/depth must be in 2..={MAX_TERRAIN_POINTS}"));
        }
        if heights.len() != width as usize * depth as usize {
            return Err(format!(
                "expected {} heights, got {}",
                width as usize * depth as usize,
                heights.len()
            ));
        }
        if heights.iter().any(|h| !h.is_finite()) {
            return Err("heights must be finite".to_string());
        }
        Ok(Self { origin_x, origin_z, cell_size, width, depth, heights })
    }

    pub fn max_x(&self) -> f32 {
        self.origin_x + (self.width - 1) as f32 * self.cell_size
    }

    pub fn max_z(&self) -> f32 {
        self.origin_z + (self.depth - 1) as f32 * self.cell_size
    }

    fn at(&self, ix: u32, iz: u32) -> f32 {
        self.heights[iz as usize * self.width as usize + ix as usize]
    }

    /// Bilinear surface height at `(x, z)`, or `None` outside the grid.
    pub fn height_at(&self, x: f32, z: f32) -> Option<f32> {
        if x < self.origin_x || x > self.max_x() || z < self.origin_z || z > self.max_z() {
            return None;
        }
        let gx = ((x - self.origin_x) / self.cell_size).clamp(0.0, (self.width - 1) as f32);
        let gz = ((z - self.origin_z) / self.cell_size).clamp(0.0, (self.depth - 1) as f32);
        let x0 = gx.floor() as u32;
        let z0 = gz.floor() as u32;
        let x1 = (x0 + 1).min(self.width - 1);
        let z1 = (z0 + 1).min(self.depth - 1);
        let tx = if x1 > x0 { gx - x0 as f32 } else { 0.0 };
        let tz = if z1 > z0 { gz - z0 as f32 } else { 0.0 };
        let h00 = self.at(x0, z0);
        let h10 = self.at(x1, z0);
        let h01 = self.at(x0, z1);
        let h11 = self.at(x1, z1);
        let top = h00 + (h10 - h00) * tx;
        let bottom = h01 + (h11 - h01) * tx;
        Some(top + (bottom - top) * tz)
    }

    /// Surface normal via central differences of `height_at`
    /// (one-sided at the domain edges through clamped sampling).
    pub fn normal_at(&self, x: f32, z: f32) -> Option<Vec3> {
        if self.height_at(x, z).is_none() {
            return None;
        }
        let e = self.cell_size * 0.5;
        let xm = (x - e).max(self.origin_x);
        let xp = (x + e).min(self.max_x());
        let zm = (z - e).max(self.origin_z);
        let zp = (z + e).min(self.max_z());
        let dx = xp - xm;
        let dz = zp - zm;
        if dx <= 0.0 || dz <= 0.0 {
            return Some(Vec3::new(0.0, 1.0, 0.0));
        }
        let dhdx = (self.height_at(xp, z).unwrap() - self.height_at(xm, z).unwrap()) / dx;
        let dhdz = (self.height_at(x, zp).unwrap() - self.height_at(x, zm).unwrap()) / dz;
        Some(Vec3::new(-dhdx, 1.0, -dhdz).normalized())
    }

    /// Deterministic procedural terrain used as the app fallback when
    /// no terrain asset exists: gentle analytic hills on a 25×25 grid
    /// with 2 m cells centred at the origin. No RNG involved.
    pub fn procedural_default() -> Self {
        let (width, depth, cell) = (25u32, 25u32, 2.0f32);
        let origin = -24.0;
        let mut heights = Vec::with_capacity(width as usize * depth as usize);
        for iz in 0..depth {
            for ix in 0..width {
                let x = origin + ix as f32 * cell;
                let z = origin + iz as f32 * cell;
                let h = 1.6 * (-(x * x + z * z) / 220.0).exp()
                    + 0.5 * (x * 0.08).sin() * (z * 0.06).cos();
                heights.push(h.max(0.0));
            }
        }
        // Heights are finite by construction.
        Self { origin_x: origin, origin_z: origin, cell_size: cell, width, depth, heights }
    }

    /// Parse the strict text format described in the module docs.
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut origin: Option<(f32, f32)> = None;
        let mut cell: Option<f32> = None;
        let mut width: Option<u32> = None;
        let mut depth: Option<u32> = None;
        let mut heights: Vec<f32> = Vec::new();
        let mut in_heights = false;

        for (idx, raw) in text.lines().enumerate() {
            let line_no = idx + 1;
            let without_comment = match raw.find('#') {
                Some(p) => &raw[..p],
                None => raw,
            };
            let line = without_comment.trim();
            if line.is_empty() {
                continue;
            }
            if in_heights {
                for tok in line.split_whitespace() {
                    let v: f32 = tok
                        .parse()
                        .map_err(|_| format!("line {line_no}: invalid height {tok:?}"))?;
                    if !v.is_finite() {
                        return Err(format!("line {line_no}: non-finite height {tok:?}"));
                    }
                    heights.push(v);
                }
                continue;
            }
            if line == "heights =" || line == "heights=" {
                in_heights = true;
                continue;
            }
            let (key, value) = line
                .split_once('=')
                .ok_or_else(|| format!("line {line_no}: expected 'key = value' or 'heights ='"))?;
            let key = key.trim();
            let value = value.trim();
            match key {
                "origin" => {
                    if origin.is_some() {
                        return Err(format!("line {line_no}: duplicate origin"));
                    }
                    let parts: Vec<&str> = value.split_whitespace().collect();
                    if parts.len() != 2 {
                        return Err(format!("line {line_no}: origin expects 2 numbers"));
                    }
                    origin = Some((parse_f(parts[0], line_no)?, parse_f(parts[1], line_no)?));
                }
                "cell" => {
                    if cell.is_some() {
                        return Err(format!("line {line_no}: duplicate cell"));
                    }
                    cell = Some(parse_f(value, line_no)?);
                }
                "width" => {
                    if width.is_some() {
                        return Err(format!("line {line_no}: duplicate width"));
                    }
                    width = Some(parse_u(value, line_no)?);
                }
                "depth" => {
                    if depth.is_some() {
                        return Err(format!("line {line_no}: duplicate depth"));
                    }
                    depth = Some(parse_u(value, line_no)?);
                }
                other => return Err(format!("line {line_no}: unknown key {other:?}")),
            }
        }
        let (ox, oz) = origin.ok_or("missing origin")?;
        let cell_size = cell.ok_or("missing cell")?;
        let width = width.ok_or("missing width")?;
        let depth = depth.ok_or("missing depth")?;
        if !in_heights {
            return Err("missing 'heights =' section".to_string());
        }
        Self::new(ox, oz, cell_size, width, depth, heights)
    }
}

fn parse_f(s: &str, line_no: usize) -> Result<f32, String> {
    let v: f32 = s.parse().map_err(|_| format!("line {line_no}: invalid number {s:?}"))?;
    if !v.is_finite() {
        return Err(format!("line {line_no}: non-finite number {s:?}"));
    }
    Ok(v)
}

fn parse_u(s: &str, line_no: usize) -> Result<u32, String> {
    s.parse::<u32>().map_err(|_| format!("line {line_no}: invalid integer {s:?}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat() -> Heightfield {
        Heightfield::new(0.0, 0.0, 2.0, 3, 3, vec![2.0; 9]).unwrap()
    }

    #[test]
    fn height_at_bilinear_and_bounds() {
        // Heights: corners 0, centre 2, edges 1 (symmetric bump).
        let tf = Heightfield::new(
            0.0, 0.0, 1.0, 3, 3,
            vec![0.0, 1.0, 0.0, 1.0, 2.0, 1.0, 0.0, 1.0, 0.0],
        )
        .unwrap();
        assert_eq!(tf.height_at(0.0, 0.0), Some(0.0));
        assert_eq!(tf.height_at(1.0, 1.0), Some(2.0));
        assert_eq!(tf.height_at(0.5, 0.5), Some(1.0)); // bilinear centre of corner cell
        assert_eq!(tf.height_at(2.0, 2.0), Some(0.0));
        assert_eq!(tf.height_at(-0.1, 1.0), None);
        assert_eq!(tf.height_at(1.0, 2.1), None);
        assert_eq!(flat().height_at(100.0, 0.0), None);
    }

    #[test]
    fn normal_flat_and_slope() {
        assert_eq!(flat().normal_at(2.0, 2.0), Some(Vec3::new(0.0, 1.0, 0.0)));
        // Rising along +X: normal tilts toward -X.
        let slope = Heightfield::new(0.0, 0.0, 1.0, 3, 2, vec![0.0, 1.0, 2.0, 0.0, 1.0, 2.0]).unwrap();
        let n = slope.normal_at(1.0, 0.5).unwrap();
        assert!(n.x < -0.6 && n.y > 0.6 && n.z.abs() < 1e-5, "n={n:?}");
        assert!((n.length() - 1.0).abs() < 1e-5);
        assert_eq!(slope.normal_at(99.0, 0.0), None);
    }

    #[test]
    fn parse_valid_and_errors() {
        let ok = "origin = -1 -2\ncell = 2\nwidth = 2\ndepth = 2\nheights =\n0 1\n2 3\n";
        let tf = Heightfield::parse(ok).unwrap();
        assert_eq!(tf.height_at(-1.0, -2.0), Some(0.0));
        assert_eq!(tf.height_at(1.0, 0.0), Some(3.0)); // origin + (w-1)*cell = -1+2=1, -2+2=0

        assert!(Heightfield::parse("cell = 1\nwidth = 2\ndepth = 2\nheights =\n0 0\n0 0").is_err()); // missing origin
        assert!(Heightfield::parse("origin = 0 0\ncell = 0\nwidth = 2\ndepth = 2\nheights =\n0 0\n0 0").is_err()); // cell 0
        assert!(Heightfield::parse("origin = 0 0\ncell = 1\nwidth = 1\ndepth = 2\nheights =\n0\n0").is_err()); // width < 2
        assert!(Heightfield::parse("origin = 0 0\ncell = 1\nwidth = 2\ndepth = 2\nheights =\n0 0\n0").is_err()); // too few
        assert!(Heightfield::parse("origin = 0 0\ncell = 1\nwidth = 2\ndepth = 2\nheights =\n0 0\n0 0 0").is_err()); // too many
        assert!(Heightfield::parse("origin = 0 0\ncell = 1\nwidth = 2\ndepth = 2\nheights =\n0 inf\n0 0").is_err());
        assert!(Heightfield::parse("origin = 0 0\norigin = 1 1\ncell = 1\nwidth = 2\ndepth = 2\nheights =\n0 0\n0 0").is_err());
        assert!(Heightfield::parse("origin = 0 0\ncell = 1\nwidth = 2\ndepth = 2\nbogus = 1\nheights =\n0 0\n0 0").is_err());
        assert!(Heightfield::parse("origin = 0 0\ncell = 1\nwidth = 2\ndepth = 2\n0 0\n0 0").is_err()); // missing heights section
    }

    #[test]
    fn procedural_default_is_deterministic_and_valid() {
        let a = Heightfield::procedural_default();
        let b = Heightfield::procedural_default();
        assert_eq!(a, b);
        assert_eq!(a.heights.len(), 25 * 25);
        assert!(a.heights.iter().all(|h| *h >= 0.0 && h.is_finite()));
        // Centre is the hill peak area.
        let centre = a.height_at(0.0, 0.0).unwrap();
        assert!(centre > 1.5, "centre={centre}");
    }

    #[test]
    fn new_validates_inputs() {
        assert!(Heightfield::new(0.0, 0.0, 1.0, 2, 2, vec![0.0; 3]).is_err());
        assert!(Heightfield::new(0.0, 0.0, -1.0, 2, 2, vec![0.0; 4]).is_err());
        assert!(Heightfield::new(f32::NAN, 0.0, 1.0, 2, 2, vec![0.0; 4]).is_err());
        assert!(Heightfield::new(0.0, 0.0, 1.0, 2, 2, vec![0.0, f32::INFINITY, 0.0, 0.0]).is_err());
    }
}
