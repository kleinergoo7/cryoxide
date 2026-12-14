//! NPC AI: perception, grid navigation (A*), and agent state.
//!
//! Pure planning helpers plus the `AiAgent`/`AiConfig` state that
//! `Simulation` steps deterministically each tick:
//! - Perception: nearest alive entity within range, inside the
//!   facing FOV (or within `close_range`, omnidirectional), with
//!   line-of-sight unblocked by statics/terrain (raycast).
//! - Memory: a lost target is investigated at its last seen
//!   position for `memory_ticks`, then forgotten.
//! - States: `Idle` (no patrol), `Patrol` (cycle patrol points),
//!   `Chase` (path to target, attack in range), `Investigate`
//!   (path to last seen position).
//! - Navigation: uniform grid built from static colliders
//!   (`NavGrid::build`), 4-neighbour A* with deterministic
//!   tie-breaking, then greedy line-of-sight waypoint smoothing
//!   (string pulling) that only removes waypoints. Provisional:
//!   grid is against the ground plane (ramp footprints block;
//!   terrain height is not baked in).

use crate::combat::raycast;
use crate::math::Vec3;
use crate::sim::{Entity, StaticCollider};
use crate::terrain::Heightfield;
use std::cmp::Reverse;
use std::collections::BinaryHeap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiState {
    Idle = 0,
    Patrol = 1,
    Chase = 2,
    Investigate = 3,
}

impl AiState {
    pub fn from_byte(b: u8) -> Option<Self> {
        match b {
            0 => Some(Self::Idle),
            1 => Some(Self::Patrol),
            2 => Some(Self::Chase),
            3 => Some(Self::Investigate),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AiConfig {
    pub perception_range: f32,
    /// Cosine of the half-FOV (-1..=1): target direction dot facing
    /// must be >= this (unless within `close_range`).
    pub fov_cos: f32,
    /// Omnidirectional perception radius.
    pub close_range: f32,
    pub memory_ticks: u64,
    pub move_speed: f32,
    pub attack_range: f32,
    pub attack_damage: f32,
    pub attack_cooldown_ticks: u64,
    pub repath_interval_ticks: u64,
    pub patrol_points: Vec<Vec3>,
}

impl AiConfig {
    pub fn validate(&self) -> Result<(), String> {
        if !(self.perception_range > 0.0 && self.perception_range.is_finite()) {
            return Err("perception_range must be finite and > 0".to_string());
        }
        if !(-1.0..=1.0).contains(&self.fov_cos) {
            return Err("fov_cos must be in [-1, 1]".to_string());
        }
        if !(self.close_range >= 0.0 && self.close_range.is_finite()) {
            return Err("close_range must be finite and >= 0".to_string());
        }
        if !(self.move_speed > 0.0 && self.move_speed.is_finite()) {
            return Err("move_speed must be finite and > 0".to_string());
        }
        if !(self.attack_range >= 0.0 && self.attack_range.is_finite()) {
            return Err("attack_range must be finite and >= 0".to_string());
        }
        if !(self.attack_damage >= 0.0 && self.attack_damage.is_finite()) {
            return Err("attack_damage must be finite and >= 0".to_string());
        }
        for p in &self.patrol_points {
            if !p.is_finite() {
                return Err("non-finite patrol point".to_string());
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AiAgent {
    pub entity_id: u64,
    pub config: AiConfig,
    pub state: AiState,
    pub target: Option<u64>,
    pub last_seen: Option<Vec3>,
    pub last_seen_tick: u64,
    pub facing: Vec3,
    pub path: Vec<Vec3>,
    pub path_index: usize,
    pub patrol_index: usize,
    pub next_attack_tick: u64,
    pub next_repath_tick: u64,
}

impl AiAgent {
    pub fn new(entity_id: u64, config: AiConfig, facing: Vec3) -> Self {
        Self {
            entity_id,
            config,
            state: AiState::Idle,
            target: None,
            last_seen: None,
            last_seen_tick: 0,
            facing: if facing.is_finite() && facing.length_squared() > 0.0 {
                Vec3::new(facing.x, 0.0, facing.z).normalized()
            } else {
                Vec3::new(0.0, 0.0, -1.0)
            },
            path: Vec::new(),
            path_index: 0,
            patrol_index: 0,
            next_attack_tick: 0,
            next_repath_tick: 0,
        }
    }
}

/// Eye position used for perception (entity centre height).
pub fn eye_position(e: &Entity) -> Vec3 {
    e.position + Vec3::new(0.0, e.height * 0.5, 0.0)
}

/// Find the nearest perceivable target for `observer`.
/// Returns `(entity_id, target_eye_position, distance)`.
pub fn perceive(
    observer: &Entity,
    facing: Vec3,
    entities: &[Entity],
    statics: &[StaticCollider],
    terrain: Option<&Heightfield>,
    cfg: &AiConfig,
) -> Option<(u64, Vec3, f32)> {
    let eye = eye_position(observer);
    let facing = {
        let f = Vec3::new(facing.x, 0.0, facing.z);
        if f.length_squared() > 0.0 { f.normalized() } else { Vec3::new(0.0, 0.0, -1.0) }
    };
    let mut best: Option<(u64, Vec3, f32)> = None;
    for e in entities {
        if e.id == observer.id || !e.alive {
            continue;
        }
        let target_eye = eye_position(e);
        let to = target_eye - eye;
        let dist = to.length();
        if dist > cfg.perception_range || dist == 0.0 {
            continue;
        }
        if dist > cfg.close_range {
            let dot = to.normalized().dot(facing);
            if dot < cfg.fov_cos {
                continue;
            }
        }
        // Line of sight: blocked if any static/terrain hit lands
        // strictly before the target eye.
        if dist > 1e-4 {
            if let Some(hit) = raycast(eye, to, dist, statics, terrain, -1.0e30, &[], &[]) {
                if hit.distance < dist - 1e-3 {
                    continue;
                }
            }
        }
        if best.as_ref().is_none_or(|(_, _, bd)| dist < *bd) {
            best = Some((e.id, target_eye, dist));
        }
    }
    best
}

/// Uniform XZ navigation grid. `blocked[i]` with i = iz*width+ix.
#[derive(Debug, Clone, PartialEq)]
pub struct NavGrid {
    pub origin_x: f32,
    pub origin_z: f32,
    pub cell_size: f32,
    pub width: u32,
    pub depth: u32,
    pub blocked: Vec<bool>,
}

impl NavGrid {
    /// Build from static colliders: a cell is blocked when any
    /// collider footprint (expanded by `agent_radius`) overlaps the
    /// cell and its vertical span overlaps the agent's standing
    /// span `[ground_y, ground_y + agent_height]`.
    pub fn build(
        origin_x: f32,
        origin_z: f32,
        cell_size: f32,
        width: u32,
        depth: u32,
        colliders: &[StaticCollider],
        agent_radius: f32,
        ground_y: f32,
        agent_height: f32,
    ) -> Result<Self, String> {
        if !origin_x.is_finite() || !origin_z.is_finite() || !(cell_size > 0.0 && cell_size.is_finite()) {
            return Err("invalid nav grid origin/cell size".to_string());
        }
        if width == 0 || depth == 0 || width > 1024 || depth > 1024 {
            return Err("invalid nav grid dimensions".to_string());
        }
        if !(agent_radius >= 0.0 && agent_radius.is_finite()) || !(agent_height > 0.0) {
            return Err("invalid agent dimensions".to_string());
        }
        let mut blocked = vec![false; (width * depth) as usize];
        for iz in 0..depth {
            for ix in 0..width {
                let min_x = origin_x + ix as f32 * cell_size;
                let max_x = min_x + cell_size;
                let min_z = origin_z + iz as f32 * cell_size;
                let max_z = min_z + cell_size;
                for col in colliders {
                    let aabb = col.aabb();
                    let vertical_overlap =
                        aabb.min.y < ground_y + agent_height && aabb.max.y > ground_y;
                    if !vertical_overlap {
                        continue;
                    }
                    if aabb.min.x - agent_radius < max_x
                        && aabb.max.x + agent_radius > min_x
                        && aabb.min.z - agent_radius < max_z
                        && aabb.max.z + agent_radius > min_z
                    {
                        blocked[(iz * width + ix) as usize] = true;
                        break;
                    }
                }
            }
        }
        Ok(Self { origin_x, origin_z, cell_size, width, depth, blocked })
    }

    pub fn validate(&self) -> Result<(), String> {
        if !(self.cell_size > 0.0 && self.cell_size.is_finite())
            || !self.origin_x.is_finite()
            || !self.origin_z.is_finite()
        {
            return Err("invalid nav grid origin/cell size".to_string());
        }
        if self.width == 0 || self.depth == 0 {
            return Err("empty nav grid".to_string());
        }
        if self.blocked.len() != (self.width * self.depth) as usize {
            return Err("blocked length mismatch".to_string());
        }
        Ok(())
    }

    pub fn world_to_cell(&self, x: f32, z: f32) -> Option<(u32, u32)> {
        let ix = ((x - self.origin_x) / self.cell_size).floor();
        let iz = ((z - self.origin_z) / self.cell_size).floor();
        if ix < 0.0 || iz < 0.0 || ix >= self.width as f32 || iz >= self.depth as f32 {
            return None;
        }
        Some((ix as u32, iz as u32))
    }

    pub fn cell_center(&self, ix: u32, iz: u32) -> Vec3 {
        Vec3::new(
            self.origin_x + (ix as f32 + 0.5) * self.cell_size,
            0.0,
            self.origin_z + (iz as f32 + 0.5) * self.cell_size,
        )
    }

    pub fn is_blocked(&self, ix: u32, iz: u32) -> bool {
        if ix >= self.width || iz >= self.depth {
            return true;
        }
        self.blocked[(iz * self.width + ix) as usize]
    }

    /// Straight XZ segment visibility: sample every
    /// `cell_size * 0.25` along `from -> to` (both endpoints
    /// included); clear iff every sampled point lies in an
    /// in-bounds, unblocked cell. Conservative: any doubt
    /// (non-finite geometry, out-of-bounds or blocked sample)
    /// returns `false`.
    fn has_clear_line_of_sight(&self, from: Vec3, to: Vec3) -> bool {
        let dx = to.x - from.x;
        let dz = to.z - from.z;
        let dist = (dx * dx + dz * dz).sqrt();
        if !dist.is_finite() || !(self.cell_size > 0.0 && self.cell_size.is_finite()) {
            return false;
        }
        if dist == 0.0 {
            return self
                .world_to_cell(from.x, from.z)
                .is_some_and(|(cx, cz)| !self.is_blocked(cx, cz));
        }
        let step = self.cell_size * 0.25;
        let steps = (dist / step).ceil();
        if !steps.is_finite() || steps > u32::MAX as f32 {
            return false;
        }
        let steps = steps as u32;
        for i in 0..=steps {
            let d = (i as f32 * step).min(dist);
            let frac = d / dist;
            let (x, z) = (from.x + dx * frac, from.z + dz * frac);
            match self.world_to_cell(x, z) {
                Some((cx, cz)) if !self.is_blocked(cx, cz) => {}
                _ => return false,
            }
        }
        true
    }

    /// Greedy string pulling over A* waypoints: from the current
    /// point (`start`, then each kept waypoint) keep the farthest
    /// subsequent waypoint with clear line of sight, then repeat
    /// from it. Only removes waypoints, never adds any; if no
    /// subsequent waypoint is visible, keep the next one.
    fn smooth_path(&self, start: Vec3, points: Vec<Vec3>) -> Vec<Vec3> {
        if points.len() <= 1 {
            return points;
        }
        let mut smoothed = Vec::with_capacity(points.len());
        let mut anchor = start;
        let mut i = 0;
        while i < points.len() {
            let mut farthest = i;
            for j in (i..points.len()).rev() {
                if self.has_clear_line_of_sight(anchor, points[j]) {
                    farthest = j;
                    break;
                }
            }
            smoothed.push(points[farthest]);
            anchor = points[farthest];
            i = farthest + 1;
        }
        smoothed
    }

    /// 4-neighbour A* from `start` to `goal` (world XZ; y ignored),
    /// followed by greedy line-of-sight smoothing (see
    /// `smooth_path`). Returns waypoints after the start cell, with
    /// the final point replaced by the exact goal position. `None`
    /// when start/goal is out of bounds, in a blocked cell, or
    /// unreachable. Tie-breaking is deterministic: `(f, h, cell_index)`.
    pub fn find_path(&self, start: Vec3, goal: Vec3) -> Option<Vec<Vec3>> {
        let (sx, sz) = self.world_to_cell(start.x, start.z)?;
        let (gx, gz) = self.world_to_cell(goal.x, goal.z)?;
        if self.is_blocked(sx, sz) || self.is_blocked(gx, gz) {
            return None;
        }
        let w = self.width as usize;
        let n = w * self.depth as usize;
        let idx = |x: u32, z: u32| z as usize * w + x as usize;
        let start_i = idx(sx, sz);
        let goal_i = idx(gx, gz);
        let heuristic = |x: u32, z: u32| -> u32 {
            x.abs_diff(gx) + z.abs_diff(gz)
        };
        let mut g_score = vec![u32::MAX; n];
        let mut came_from = vec![usize::MAX; n];
        let mut heap: BinaryHeap<Reverse<(u32, u32, usize)>> = BinaryHeap::new();
        g_score[start_i] = 0;
        heap.push(Reverse((heuristic(sx, sz), heuristic(sx, sz), start_i)));
        const DIRS: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];
        let mut found = false;
        while let Some(Reverse((_, _, cur))) = heap.pop() {
            if cur == goal_i {
                found = true;
                break;
            }
            let (cx, cz) = ((cur % w) as u32, (cur / w) as u32);
            let cur_g = g_score[cur];
            for (dx, dz) in DIRS {
                let (nx_i, nz_i) = (cx as i32 + dx, cz as i32 + dz);
                if nx_i < 0 || nz_i < 0 || nx_i >= self.width as i32 || nz_i >= self.depth as i32 {
                    continue;
                }
                let (nx, nz) = (nx_i as u32, nz_i as u32);
                if self.is_blocked(nx, nz) {
                    continue;
                }
                let ni = idx(nx, nz);
                let tentative = cur_g + 1;
                if tentative < g_score[ni] {
                    g_score[ni] = tentative;
                    came_from[ni] = cur;
                    let h = heuristic(nx, nz);
                    heap.push(Reverse((tentative + h, h, ni)));
                }
            }
        }
        if !found {
            return None;
        }
        // Reconstruct cell path start..goal.
        let mut cells = Vec::new();
        let mut cur = goal_i;
        loop {
            cells.push(cur);
            if cur == start_i {
                break;
            }
            cur = came_from[cur];
            if cur == usize::MAX {
                return None;
            }
        }
        cells.reverse();
        let mut points: Vec<Vec3> = cells[1..]
            .iter()
            .map(|&i| self.cell_center((i % w) as u32, (i / w) as u32))
            .collect();
        if let Some(last) = points.last_mut() {
            *last = Vec3::new(goal.x, last.y, goal.z);
        } else {
            points.push(Vec3::new(goal.x, 0.0, goal.z));
        }
        Some(self.smooth_path(start, points))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::Aabb;

    fn flat_grid() -> NavGrid {
        NavGrid::build(0.0, 0.0, 1.0, 10, 10, &[], 0.4, 0.0, 1.8).unwrap()
    }

    /// Independent segment check (mirrors the documented sampling):
    /// every sample at `cell_size * 0.25` steps must lie in a free cell.
    fn assert_segment_stays_in_free_cells(grid: &NavGrid, from: Vec3, to: Vec3) {
        let dx = to.x - from.x;
        let dz = to.z - from.z;
        let dist = (dx * dx + dz * dz).sqrt();
        let step = grid.cell_size * 0.25;
        let steps = if dist == 0.0 { 0 } else { (dist / step).ceil() as u32 };
        for i in 0..=steps {
            let d = (i as f32 * step).min(dist);
            let frac = if dist == 0.0 { 0.0 } else { d / dist };
            let (x, z) = (from.x + dx * frac, from.z + dz * frac);
            let (cx, cz) = grid
                .world_to_cell(x, z)
                .unwrap_or_else(|| panic!("sample ({x}, {z}) on {from:?}->{to:?} out of bounds"));
            assert!(!grid.is_blocked(cx, cz), "sample ({x}, {z}) on {from:?}->{to:?} in blocked cell ({cx}, {cz})");
        }
    }

    fn assert_path_stays_in_free_cells(grid: &NavGrid, start: Vec3, path: &[Vec3]) {
        let mut prev = start;
        for p in path {
            assert_segment_stays_in_free_cells(grid, prev, *p);
            prev = *p;
        }
    }

    #[test]
    fn ai_matches_python_oracle() {
        // Independent differential: tools/ai_oracle.py
        // reimplements NavGrid::build, 4-neighbour A* with
        // (f,h,idx) tie-breaking, LOS string-pulling, and
        // perceive() from spec; paths match exactly.
        // Regenerate with `python3 tools/ai_oracle.py`.
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../analysis/fixtures/ai_oracle.txt");
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("ai fixture {}: {e}", path.display()));
        struct Scene {
            grid: Option<NavGrid>,
            cols: Vec<StaticCollider>,
            dims: (f32, f32, f32, u32, u32, f32, f32, f32),
        }
        let mut scene = Scene { grid: None, cols: Vec::new(), dims: (0.0, 0.0, 0.0, 0, 0, 0.0, 0.0, 0.0) };
        let mut perc_boxes: Vec<StaticCollider> = Vec::new();
        let mut facing = Vec3::ZERO;
        let mut pcfg = (0.0f32, 0.0f32, 0.0f32);
        let mut obs_pos = Vec3::ZERO;
        let mut ents: Vec<Entity> = Vec::new();
        let mut queries = 0usize;
        let mut percs = 0usize;
        let fv = |t: &[&str]| -> Vec<f32> { t.iter().map(|x| x.parse().unwrap()).collect() };
        for line in text.lines() {
            let t: Vec<&str> = line.split_whitespace().collect();
            if t.is_empty() {
                continue;
            }
            match t[0] {
                "scene" => {
                    scene.dims = (
                        t[2].parse().unwrap(),
                        t[3].parse().unwrap(),
                        t[4].parse().unwrap(),
                        t[5].parse().unwrap(),
                        t[6].parse().unwrap(),
                        t[7].parse().unwrap(),
                        t[8].parse().unwrap(),
                        t[9].parse().unwrap(),
                    );
                    scene.cols.clear();
                    scene.grid = None;
                }
                "box" => {
                    let v = fv(&t[1..]);
                    scene.cols.push(StaticCollider::Box(Aabb::new(
                        Vec3::new(v[0], v[1], v[2]),
                        Vec3::new(v[3], v[4], v[5]),
                    )));
                }
                "blocked" => {
                    let (ox, oz, cell, w, d, radius, gy, ah) = scene.dims;
                    let grid = NavGrid::build(ox, oz, cell, w, d, &scene.cols, radius, gy, ah).unwrap();
                    let want: Vec<bool> = t[1].bytes().map(|b| b == b'1').collect();
                    assert_eq!(grid.blocked, want, "blocked grid mismatch");
                    scene.grid = Some(grid);
                }
                "query" => {
                    let v = fv(&t[1..7]);
                    let start = Vec3::new(v[0], v[1], v[2]);
                    let goal = Vec3::new(v[3], v[4], v[5]);
                    assert_eq!(t[7], "->");
                    let got = scene.grid.as_ref().unwrap().find_path(start, goal);
                    if t[8] == "none" {
                        assert!(got.is_none(), "query {queries}: oracle none, rust {got:?}");
                    } else {
                        let want: Vec<Vec3> = t[9]
                            .split(';')
                            .map(|p| {
                                let c: Vec<f32> = p.split(',').map(|x| x.parse().unwrap()).collect();
                                Vec3::new(c[0], c[1], c[2])
                            })
                            .collect();
                        let got = got.unwrap_or_else(|| panic!("query {queries}: oracle path, rust none"));
                        // Exact equality: the Python oracle now
                        // reimplements the LOS string-pulling too
                        // (tools/ai_oracle.py smooth_path), so the
                        // smoothed paths must match waypoint-for-
                        // waypoint.
                        assert_eq!(got.len(), want.len(), "query {queries} path len");
                        for (g, w) in got.iter().zip(&want) {
                            assert!(
                                (g.x - w.x).abs() <= 1e-6 && (g.y - w.y).abs() <= 1e-6 && (g.z - w.z).abs() <= 1e-6,
                                "query {queries} point {g:?} vs {w:?}"
                            );
                        }
                    }
                    queries += 1;
                }
                "percbox" => {
                    let v = fv(&t[1..]);
                    perc_boxes.push(StaticCollider::Box(Aabb::new(
                        Vec3::new(v[0], v[1], v[2]),
                        Vec3::new(v[3], v[4], v[5]),
                    )));
                }
                "perceive" => {
                    facing = Vec3::new(t[1].parse().unwrap(), t[2].parse().unwrap(), t[3].parse().unwrap());
                    pcfg = (t[4].parse().unwrap(), t[5].parse().unwrap(), t[6].parse().unwrap());
                    obs_pos = Vec3::new(t[8].parse().unwrap(), t[9].parse().unwrap(), t[10].parse().unwrap());
                    ents.clear();
                }
                "ent" => {
                    let id: u64 = t[1].parse().unwrap();
                    let mut e = Entity::new(
                        id,
                        Vec3::new(t[2].parse().unwrap(), t[3].parse().unwrap(), t[4].parse().unwrap()),
                        100.0,
                    );
                    e.alive = t[5] == "1";
                    ents.push(e);
                }
                "percexp" => {
                    let observer = Entity::new(1, obs_pos, 100.0);
                    let mut all = vec![observer.clone()];
                    all.extend(ents.iter().cloned());
                    let cfg = AiConfig {
                        perception_range: pcfg.0,
                        fov_cos: pcfg.1,
                        close_range: pcfg.2,
                        memory_ticks: 50,
                        move_speed: 3.0,
                        attack_range: 1.5,
                        attack_damage: 10.0,
                        attack_cooldown_ticks: 10,
                        repath_interval_ticks: 5,
                        patrol_points: vec![],
                    };
                    let got = perceive(&observer, facing, &all, &perc_boxes, None, &cfg);
                    if t[1] == "none" {
                        assert!(got.is_none(), "perc {percs}: oracle none, rust {got:?}");
                    } else {
                        let want_id: u64 = t[1].parse().unwrap();
                        let (gid, geye, gdist) = got.unwrap_or_else(|| panic!("perc {percs}: oracle {want_id}, rust none"));
                        assert_eq!(gid, want_id, "perc {percs} id");
                        let weye = Vec3::new(t[2].parse().unwrap(), t[3].parse().unwrap(), t[4].parse().unwrap());
                        assert!(
                            (geye - weye).length() <= 1e-5 && (gdist - t[5].parse::<f32>().unwrap()).abs() <= 1e-5,
                            "perc {percs} eye/dist {geye:?}/{gdist} vs {weye:?}"
                        );
                    }
                    percs += 1;
                    perc_boxes.clear();
                }
                other => panic!("unknown fixture line {other}"),
            }
        }
        assert_eq!(queries, 52, "oracle query count");
        assert_eq!(percs, 30, "oracle perception count");
    }

    #[test]
    fn grid_build_blocks_collider_footprint() {
        let wall = [StaticCollider::Box(Aabb::new(Vec3::new(4.0, 0.0, 0.0), Vec3::new(5.0, 2.0, 10.0)))];
        let grid = NavGrid::build(0.0, 0.0, 1.0, 10, 10, &wall, 0.4, 0.0, 1.8).unwrap();
        // Column ix=4 (x 4..5) expanded by radius blocks cells 3..5 partially:
        // expanded footprint x in [3.6, 5.4] overlaps cells ix=3,4,5.
        assert!(grid.is_blocked(4, 5));
        assert!(!grid.is_blocked(7, 5));
        assert!(!grid.is_blocked(1, 5));
        // A low/high box outside the agent span does not block.
        let high = [StaticCollider::Box(Aabb::new(Vec3::new(4.0, 3.0, 0.0), Vec3::new(5.0, 4.0, 10.0)))];
        let grid2 = NavGrid::build(0.0, 0.0, 1.0, 10, 10, &high, 0.4, 0.0, 1.8).unwrap();
        assert!(!grid2.is_blocked(4, 5));
    }

    #[test]
    fn astar_straight_and_detour_paths() {
        let grid = flat_grid();
        let path = grid.find_path(Vec3::new(0.5, 0.0, 0.5), Vec3::new(9.5, 0.0, 0.5)).unwrap();
        // Pre-smoothing A* returned the 9 cell centres along the row.
        // Greedy farthest-visible smoothing keeps only the exact goal:
        // the whole straight run is visible from the start.
        assert_eq!(path, vec![Vec3::new(9.5, 0.0, 0.5)]);
        // Wall with a gap at iz=9 (z 9..10 cell row is open between zones):
        // full-height wall at ix=5, z 0..9, leaving the top row open.
        let wall = [StaticCollider::Box(Aabb::new(Vec3::new(5.0, 0.0, 0.0), Vec3::new(6.0, 2.0, 9.0)))];
        let grid = NavGrid::build(0.0, 0.0, 1.0, 10, 10, &wall, 0.0, 0.0, 1.8).unwrap();
        let path = grid.find_path(Vec3::new(0.5, 0.0, 0.5), Vec3::new(9.5, 0.0, 0.5)).unwrap();
        // Must route through the gap row iz=9 and reach the goal.
        // Pre-smoothing A* path: 27 waypoints (up to row 9, across,
        // back down). Smoothing collapses it to the 3 waypoints below.
        assert_eq!(
            path,
            vec![
                Vec3::new(4.5, 0.0, 9.5),
                Vec3::new(6.5, 0.0, 9.5),
                Vec3::new(9.5, 0.0, 0.5),
            ]
        );
        assert!(path.iter().any(|p| p.z > 8.5), "path must detour: {path:?}");
        assert_eq!(*path.last().unwrap(), Vec3::new(9.5, 0.0, 0.5));
        // Every waypoint sits in a free cell.
        for p in &path {
            let (cx, cz) = grid.world_to_cell(p.x, p.z).unwrap();
            assert!(!grid.is_blocked(cx, cz));
        }
    }

    #[test]
    fn astar_diagonal_shortcut_on_flat_grid() {
        let grid = flat_grid();
        let start = Vec3::new(0.5, 0.0, 0.5);
        let goal = Vec3::new(9.5, 0.0, 9.5);
        let path = grid.find_path(start, goal).unwrap();
        // Unsmoothed Manhattan path has 18 waypoints; the diagonal
        // is clear on a flat grid, so it collapses to the goal alone.
        assert_eq!(path, vec![goal]);
        assert_path_stays_in_free_cells(&grid, start, &path);
    }

    #[test]
    fn astar_smoothing_does_not_cut_through_wall() {
        // Blocked column ix=5 for iz=0..=8; gap only at iz=9.
        let mut blocked = vec![false; 100];
        for iz in 0..=8 {
            blocked[iz * 10 + 5] = true;
        }
        let grid = NavGrid { origin_x: 0.0, origin_z: 0.0, cell_size: 1.0, width: 10, depth: 10, blocked };
        let start = Vec3::new(0.5, 0.0, 0.5);
        let goal = Vec3::new(9.5, 0.0, 0.5);
        let path = grid.find_path(start, goal).unwrap();
        // Still detours through the gap row and reaches the exact goal;
        // no kept segment may cross the blocked column. Pre-smoothing
        // shortest path here has 27 waypoints; smoothed path has 3.
        assert_eq!(path.len(), 3, "smoothed path through gap: {path:?}");
        assert!(path.iter().any(|p| p.z > 8.5), "path must detour through gap: {path:?}");
        assert_eq!(*path.last().unwrap(), goal);
        assert_path_stays_in_free_cells(&grid, start, &path);
        for p in &path {
            let (cx, cz) = grid.world_to_cell(p.x, p.z).unwrap();
            assert!(!grid.is_blocked(cx, cz));
        }
    }

    #[test]
    fn astar_start_equals_goal_cell() {
        let grid = flat_grid();
        // Same cell (0,0), different exact positions: single goal point.
        let path = grid.find_path(Vec3::new(0.5, 0.0, 0.5), Vec3::new(0.75, 0.0, 0.9)).unwrap();
        assert_eq!(path, vec![Vec3::new(0.75, 0.0, 0.9)]);
        // Identical start and goal position.
        let here = Vec3::new(2.5, 0.0, 3.5);
        let path = grid.find_path(here, here).unwrap();
        assert_eq!(path, vec![here]);
    }

    #[test]
    fn astar_failures() {
        let grid = flat_grid();
        // Goal out of bounds.
        assert!(grid.find_path(Vec3::new(0.5, 0.0, 0.5), Vec3::new(99.0, 0.0, 0.5)).is_none());
        // Enclosed goal: ring of blocked cells around (8,8).
        let mut blocked = vec![false; 100];
        for iz in 7..=9 {
            for ix in 7..=9 {
                if !(ix == 8 && iz == 8) {
                    blocked[iz * 10 + ix] = true;
                }
            }
        }
        let grid = NavGrid { origin_x: 0.0, origin_z: 0.0, cell_size: 1.0, width: 10, depth: 10, blocked };
        assert!(grid.find_path(Vec3::new(0.5, 0.0, 0.5), Vec3::new(8.5, 0.0, 8.5)).is_none());
        // Start in blocked cell.
        let mut blocked2 = vec![false; 100];
        blocked2[0] = true;
        let grid2 = NavGrid { blocked: blocked2, ..flat_grid() };
        assert!(grid2.find_path(Vec3::new(0.5, 0.0, 0.5), Vec3::new(9.5, 0.0, 9.5)).is_none());
    }

    fn cfg() -> AiConfig {
        AiConfig {
            perception_range: 20.0,
            fov_cos: 0.5,
            close_range: 1.0,
            memory_ticks: 50,
            move_speed: 3.0,
            attack_range: 1.5,
            attack_damage: 10.0,
            attack_cooldown_ticks: 10,
            repath_interval_ticks: 5,
            patrol_points: vec![],
        }
    }

    #[test]
    fn perception_fov_range_and_los() {
        let observer = Entity::new(1, Vec3::ZERO, 100.0);
        let ahead = Entity::new(2, Vec3::new(5.0, 0.0, 0.0), 100.0);
        let behind = Entity::new(3, Vec3::new(-5.0, 0.0, 0.0), 100.0);
        let far = Entity::new(4, Vec3::new(50.0, 0.0, 0.0), 100.0);
        let close_behind = Entity::new(5, Vec3::new(-0.5, 0.0, 0.0), 100.0);
        let entities = [observer.clone(), ahead.clone(), behind.clone(), far.clone(), close_behind.clone()];
        let facing = Vec3::new(1.0, 0.0, 0.0);
        // Nearest perceivable: close_behind (omnidirectional) wins at 0.5m.
        let seen = perceive(&observer, facing, &entities, &[], None, &cfg()).unwrap();
        assert_eq!(seen.0, 5);
        let entities2 = [observer.clone(), ahead, behind, far];
        let seen = perceive(&observer, facing, &entities2, &[], None, &cfg()).unwrap();
        assert_eq!(seen.0, 2);
        // Wall between observer and target blocks LOS.
        let wall = [StaticCollider::Box(Aabb::new(Vec3::new(2.0, 0.0, -2.0), Vec3::new(3.0, 3.0, 2.0)))];
        let entities3 = [observer.clone(), Entity::new(2, Vec3::new(5.0, 0.0, 0.0), 100.0)];
        assert!(perceive(&observer, facing, &entities3, &wall, None, &cfg()).is_none());
        // Dead targets are not perceived.
        let mut dead = Entity::new(2, Vec3::new(5.0, 0.0, 0.0), 100.0);
        dead.alive = false;
        let entities4 = [observer.clone(), dead];
        assert!(perceive(&observer, facing, &entities4, &[], None, &cfg()).is_none());
    }

    #[test]
    fn config_validation() {
        assert!(cfg().validate().is_ok());
        let mut bad = cfg();
        bad.fov_cos = 2.0;
        assert!(bad.validate().is_err());
        let mut bad = cfg();
        bad.move_speed = 0.0;
        assert!(bad.validate().is_err());
        let mut bad = cfg();
        bad.patrol_points = vec![Vec3::new(f32::NAN, 0.0, 0.0)];
        assert!(bad.validate().is_err());
    }
}
