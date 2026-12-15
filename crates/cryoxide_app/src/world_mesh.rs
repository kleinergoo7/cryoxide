//! Bevy-side world geometry built from the authoritative sim state.
//!
//! This replaces the archived ash-presenter static builders: the same
//! terrain grid, brush/prop placements and per-frame dynamic boxes are
//! now ordinary Bevy `Mesh` assets drawn by wgpu's Vulkan backend.
//! Vertex colors (`COLOR_0`) multiply into `StandardMaterial`, so the
//! per-object colors the ash path baked in are preserved.

use bevy::prelude::*;
use bevy_asset::RenderAssetUsages;
use bevy_mesh::{Indices, PrimitiveTopology};

/// CPU-side mesh buffers (positions/normals/uvs/colors + u32 indices).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MeshData {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub colors: Vec<[f32; 4]>,
    pub indices: Vec<u32>,
}

impl MeshData {
    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }

    pub fn vertex_count(&self) -> usize {
        self.positions.len()
    }

    /// Append one colored box (24 vertices, 12 triangles, per-face
    /// normals and 0..1 face UVs). The archived builder shared 8
    /// corners with a single up-normal, which lit every side face as
    /// if it faced the sky (screenshots showed near-black box sides);
    /// split corners fix the lighting at a small vertex cost.
    pub fn push_box(&mut self, center: [f32; 3], half: [f32; 3], color: [f32; 3], alpha: f32) {
        self.push_box_basis(center, half, color, alpha, [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
    }

    /// Append a box rotated about Y. Local axes: `right` = local X,
    /// `up` = local Y, `forward` = local Z (half extents are in
    /// right/up/forward order). For the sim's camera convention
    /// (forward = (sin yaw, 0, −cos yaw), right = (cos yaw, 0,
    /// sin yaw)) use [`Self::push_box_yaw`].
    pub fn push_box_basis(
        &mut self,
        center: [f32; 3],
        half: [f32; 3],
        color: [f32; 3],
        alpha: f32,
        right: [f32; 3],
        up: [f32; 3],
        forward: [f32; 3],
    ) {
        // (normal, four corner sign triples in CCW order seen from
        // outside the face, matching Bevy's CCW front face.)
        let faces: [([f32; 3], [[f32; 3]; 4]); 6] = [
            ([0.0, 1.0, 0.0], [[-1.0, 1.0, -1.0], [-1.0, 1.0, 1.0], [1.0, 1.0, 1.0], [1.0, 1.0, -1.0]]),
            ([0.0, -1.0, 0.0], [[-1.0, -1.0, -1.0], [1.0, -1.0, -1.0], [1.0, -1.0, 1.0], [-1.0, -1.0, 1.0]]),
            ([1.0, 0.0, 0.0], [[1.0, -1.0, 1.0], [1.0, -1.0, -1.0], [1.0, 1.0, -1.0], [1.0, 1.0, 1.0]]),
            ([-1.0, 0.0, 0.0], [[-1.0, -1.0, -1.0], [-1.0, -1.0, 1.0], [-1.0, 1.0, 1.0], [-1.0, 1.0, -1.0]]),
            ([0.0, 0.0, 1.0], [[-1.0, -1.0, 1.0], [1.0, -1.0, 1.0], [1.0, 1.0, 1.0], [-1.0, 1.0, 1.0]]),
            ([0.0, 0.0, -1.0], [[1.0, -1.0, -1.0], [-1.0, -1.0, -1.0], [-1.0, 1.0, -1.0], [1.0, 1.0, -1.0]]),
        ];
        let face_uvs = [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]];
        let xf = |v: [f32; 3], s: [f32; 3]| -> [f32; 3] {
            [
                right[0] * v[0] * s[0] + up[0] * v[1] * s[1] + forward[0] * v[2] * s[2],
                right[1] * v[0] * s[0] + up[1] * v[1] * s[1] + forward[1] * v[2] * s[2],
                right[2] * v[0] * s[0] + up[2] * v[1] * s[1] + forward[2] * v[2] * s[2],
            ]
        };
        for (normal, corners) in faces {
            let base = self.positions.len() as u32;
            for (signs, uv) in corners.iter().zip(face_uvs) {
                let off = xf(half, *signs);
                self.positions.push([center[0] + off[0], center[1] + off[1], center[2] + off[2]]);
                self.normals.push(xf([1.0, 1.0, 1.0], normal));
                self.uvs.push(uv);
                self.colors.push([color[0], color[1], color[2], alpha]);
            }
            self.indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }

    /// Append a box yawed to the sim camera convention: local
    /// forward = (sin yaw, 0, −cos yaw), right = (cos yaw, 0,
    /// sin yaw); `half` is (right, up, forward) extents.
    pub fn push_box_yaw(
        &mut self,
        center: [f32; 3],
        half: [f32; 3],
        color: [f32; 3],
        alpha: f32,
        yaw: f32,
    ) {
        let (s, c) = yaw.sin_cos();
        self.push_box_basis(center, half, color, alpha, [c, 0.0, s], [0.0, 1.0, 0.0], [s, 0.0, -c]);
    }

    /// Append a transformed CGF-style vertex stream.
    pub fn extend_transformed(
        &mut self,
        source_positions: &[[f32; 3]],
        source_normals: &[[f32; 3]],
        source_uvs: &[[f32; 2]],
        source_indices: &[u32],
        rotation: Quat,
        translation: Vec3,
        scale: Vec3,
        color: [f32; 4],
    ) {
        let base = self.positions.len() as u32;
        for (vi, v) in source_positions.iter().enumerate() {
            let w = rotation * (Vec3::new(v[0], v[1], v[2]) * scale) + translation;
            let n = source_normals
                .get(vi)
                .map(|n| {
                    let r = rotation * Vec3::new(n[0], n[1], n[2]);
                    [r.x, r.y, r.z]
                })
                .unwrap_or([0.0, 1.0, 0.0]);
            self.positions.push([w.x, w.y, w.z]);
            self.normals.push(n);
            self.uvs.push(source_uvs.get(vi).copied().unwrap_or([0.0, 0.0]));
            self.colors.push(color);
        }
        self.indices.extend(source_indices.iter().map(|i| i + base));
    }

    /// Per-vertex tangents from positions+UVs (triangle accumulation,
    /// normalized; handedness +1). Vertices without usable UV area fall
    /// back to +X so the attribute is always well-defined.
    pub fn compute_tangents(&self) -> Vec<[f32; 4]> {
        let n = self.positions.len();
        let mut acc = vec![[0.0f32; 3]; n];
        for tri in self.indices.chunks_exact(3) {
            let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
            if i0 >= n || i1 >= n || i2 >= n {
                continue;
            }
            let (p0, p1, p2) = (
                Vec3::from_array(self.positions[i0]),
                Vec3::from_array(self.positions[i1]),
                Vec3::from_array(self.positions[i2]),
            );
            let (t0, t1, t2) = (self.uvs.get(i0).copied().unwrap_or([0.0, 0.0]),
                                self.uvs.get(i1).copied().unwrap_or([0.0, 0.0]),
                                self.uvs.get(i2).copied().unwrap_or([0.0, 0.0]));
            let e1 = p1 - p0;
            let e2 = p2 - p0;
            let d1 = Vec2::new(t1[0] - t0[0], t1[1] - t0[1]);
            let d2 = Vec2::new(t2[0] - t0[0], t2[1] - t0[1]);
            let det = d1.x * d2.y - d2.x * d1.y;
            if det.abs() < 1e-12 {
                continue;
            }
            let tangent = (e1 * d2.y - e2 * d1.y) / det;
            for i in [i0, i1, i2] {
                acc[i][0] += tangent.x;
                acc[i][1] += tangent.y;
                acc[i][2] += tangent.z;
            }
        }
        acc.iter()
            .map(|a| {
                let v = Vec3::from_array(*a);
                if v.length_squared() > 1e-12 {
                    let t = v.normalize();
                    [t.x, t.y, t.z, 1.0]
                } else {
                    [1.0, 0.0, 0.0, 1.0]
                }
            })
            .collect()
    }

    /// Convert to a Bevy mesh (with tangents for normal mapping). Empty
    /// data becomes a degenerate triangle far below the world.
    pub fn to_mesh(&self) -> Mesh {
        if self.is_empty() || self.positions.is_empty() {
            return mesh_app(
                vec![[0.0, -1000.0, 0.0]; 3],
                vec![[0.0, 1.0, 0.0]; 3],
                vec![[0.0, 0.0]; 3],
                vec![[1.0, 0.0, 0.0, 1.0]; 3],
                vec![[1.0, 1.0, 1.0, 1.0]; 3],
                vec![0, 1, 2],
            );
        }
        mesh_app(
            self.positions.clone(),
            self.normals.clone(),
            self.uvs.clone(),
            self.compute_tangents(),
            self.colors.clone(),
            self.indices.clone(),
        )
    }
}

/// Heightfield grid identical in shape to the archived ash builder:
/// row-major positions, central-difference normals, two triangles per cell.
pub fn grid_mesh_app(
    heights: &[f32],
    width: usize,
    depth: usize,
    cell: f32,
    color: [f32; 3],
) -> (Vec<[f32; 3]>, Vec<[f32; 3]>, Vec<[f32; 2]>, Vec<[f32; 3]>, Vec<u32>) {
    assert_eq!(heights.len(), width * depth);
    let mut positions = Vec::with_capacity(width * depth);
    let mut normals = Vec::with_capacity(width * depth);
    let mut colors = Vec::with_capacity(width * depth);
    let mut uvs = Vec::with_capacity(width * depth);
    let h = |ix: isize, iz: isize| -> f32 {
        let x = ix.clamp(0, width as isize - 1) as usize;
        let z = iz.clamp(0, depth as isize - 1) as usize;
        heights[z * width + x]
    };
    for iz in 0..depth {
        for ix in 0..width {
            let dx = (h(ix as isize + 1, iz as isize) - h(ix as isize - 1, iz as isize)) / (2.0 * cell);
            let dz = (h(ix as isize, iz as isize + 1) - h(ix as isize, iz as isize - 1)) / (2.0 * cell);
            let n = [-dx, 1.0, -dz];
            let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            positions.push([ix as f32 * cell, heights[iz * width + ix], iz as f32 * cell]);
            normals.push([n[0] / len, n[1] / len, n[2] / len]);
            colors.push(color);
            uvs.push([0.0, 0.0]);
        }
    }
    let mut idx = Vec::with_capacity((width - 1) * (depth - 1) * 6);
    for iz in 0..depth - 1 {
        for ix in 0..width - 1 {
            let a = (iz * width + ix) as u32;
            let b = a + 1;
            let c = a + width as u32;
            let d = c + 1;
            idx.extend([a, c, b, b, c, d]);
        }
    }
    (positions, normals, uvs, colors, idx)
}

/// Box-filter mip chain for an RGBA8 image: level 0 is the input,
/// each next level halves both axes (minimum 1) averaging the
/// available 2x2 texels (truncating integer mean). Authored DDS mip
/// levels are not retained by the loader (it decodes level 0), so the
/// presentation layer synthesises the chain — without it, minified
/// terrain/brush textures alias badly at distance.
pub fn mip_chain(rgba: &[u8], width: u32, height: u32) -> Vec<Vec<u8>> {
    assert_eq!(rgba.len(), (width * height * 4) as usize);
    let mut levels = vec![rgba.to_vec()];
    let (mut w, mut h) = (width.max(1), height.max(1));
    while w > 1 || h > 1 {
        let src = levels.last().unwrap();
        let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
        let mut dst = vec![0u8; (nw * nh * 4) as usize];
        for y in 0..nh {
            for x in 0..nw {
                let mut sum = [0u32; 4];
                let mut count = 0u32;
                for dy in 0..2u32 {
                    for dx in 0..2u32 {
                        let (sx, sy) = (2 * x + dx, 2 * y + dy);
                        if sx < w && sy < h {
                            let o = ((sy * w + sx) * 4) as usize;
                            for c in 0..4 {
                                sum[c] += src[o + c] as u32;
                            }
                            count += 1;
                        }
                    }
                }
                let o = ((y * nw + x) * 4) as usize;
                for c in 0..4 {
                    dst[o + c] = (sum[c] / count.max(1)) as u8;
                }
            }
        }
        levels.push(dst);
        w = nw;
        h = nh;
    }
    levels
}

/// Gradient sky dome centred on the origin (the app recentres it on
/// the camera each frame): zenith → horizon vertex colors, lower
/// hemisphere clamped to the horizon color. Radius is in metres;
/// the app keeps it inside the camera far plane.
pub fn sky_dome_mesh(radius: f32) -> MeshData {
    const SEGMENTS: usize = 32;
    const RINGS: usize = 12;
    let zenith = [0.22f32, 0.46, 0.82];
    let horizon = [0.72f32, 0.82, 0.92];
    let mut data = MeshData::default();
    for ring in 0..=RINGS {
        let v = ring as f32 / RINGS as f32; // 0 = top, 1 = bottom
        let phi = v * std::f32::consts::PI;
        let (sinp, cosp) = phi.sin_cos();
        // Above-horizon fraction drives the gradient; below stays
        // horizon-colored (occluded by terrain in practice).
        let t = (cosp.max(0.0)).powf(0.65);
        let color = [
            horizon[0] + (zenith[0] - horizon[0]) * t,
            horizon[1] + (zenith[1] - horizon[1]) * t,
            horizon[2] + (zenith[2] - horizon[2]) * t,
            1.0,
        ];
        for seg in 0..SEGMENTS {
            let theta = seg as f32 / SEGMENTS as f32 * std::f32::consts::TAU;
            let (sint, cost) = theta.sin_cos();
            data.positions.push([radius * sinp * cost, radius * cosp, radius * sinp * sint]);
            data.normals.push([sinp * cost, cosp, sinp * sint]);
            data.uvs.push([seg as f32 / SEGMENTS as f32, v]);
            data.colors.push(color);
        }
    }
    for ring in 0..RINGS {
        for seg in 0..SEGMENTS {
            let a = (ring * SEGMENTS + seg) as u32;
            let b = (ring * SEGMENTS + (seg + 1) % SEGMENTS) as u32;
            let c = ((ring + 1) * SEGMENTS + seg) as u32;
            let d = ((ring + 1) * SEGMENTS + (seg + 1) % SEGMENTS) as u32;
            data.indices.extend([a, c, b, b, c, d]);
        }
    }
    data
}

/// Build a Bevy mesh from world-space positions/normals/uvs/colors and
/// u32 indices. Colors are stored as the `COLOR_0` attribute.
pub fn mesh_app(
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    tangents: Vec<[f32; 4]>,
    colors: Vec<[f32; 4]>,
    indices: Vec<u32>,
) -> Mesh {
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_attribute(Mesh::ATTRIBUTE_TANGENT, tangents)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_indices(Indices::U32(indices))
}

/// Distance-based LOD selection: `thresholds[i]` is the camera distance
/// (metres) beyond which level `i + 1` replaces level `i`.
#[derive(Debug, Clone, PartialEq)]
pub struct LodSelector {
    pub thresholds: Vec<f32>,
}

impl Default for LodSelector {
    fn default() -> Self {
        Self { thresholds: vec![80.0, 200.0] }
    }
}

impl LodSelector {
    #[allow(dead_code)] // constructor used by tests/custom thresholds
    pub fn new(mut thresholds: Vec<f32>) -> Self {
        thresholds.retain(|t| t.is_finite() && *t > 0.0);
        thresholds.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        thresholds.dedup();
        Self { thresholds }
    }

    /// Level for a camera distance (non-finite/negative treated as 0).
    #[allow(dead_code)] // stateless query used by tests/callers
    pub fn lod_at(&self, dist: f32) -> usize {
        if !dist.is_finite() || dist <= 0.0 {
            return 0;
        }
        self.thresholds.iter().filter(|&&t| dist > t).count()
    }
}

/// Stateful selector with a hysteresis band so a camera hovering at a
/// threshold does not flap between levels.
#[derive(Debug, Clone, PartialEq)]
pub struct LodTracker {
    selector: LodSelector,
    hysteresis: f32,
    current: usize,
}

impl Default for LodTracker {
    fn default() -> Self {
        Self { selector: LodSelector::default(), hysteresis: 0.1, current: 0 }
    }
}

impl LodTracker {
    #[allow(dead_code)] // custom thresholds used by tests/callers
    pub fn new(selector: LodSelector, hysteresis: f32) -> Self {
        Self { selector, hysteresis: hysteresis.clamp(0.0, 0.9), current: 0 }
    }

    pub fn lod(&self) -> usize {
        self.current
    }

    /// Feed a new distance; returns true when the level changed.
    pub fn update(&mut self, dist: f32) -> bool {
        if !dist.is_finite() || dist < 0.0 {
            return false;
        }
        let h = self.hysteresis;
        let mut lod = self.current;
        while lod < self.selector.thresholds.len() && dist > self.selector.thresholds[lod] * (1.0 + h) {
            lod += 1;
        }
        while lod > 0 && dist < self.selector.thresholds[lod - 1] * (1.0 - h) {
            lod -= 1;
        }
        let changed = lod != self.current;
        self.current = lod;
        changed
    }
}

/// One impact decal: a quad at `center` facing `normal`, `size` across.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Decal {
    pub center: [f32; 3],
    pub normal: [f32; 3],
    pub size: f32,
}

/// Bounded FIFO decal store (oldest evicted past capacity).
#[derive(Debug, Clone, PartialEq)]
pub struct DecalStore {
    pub decals: Vec<Decal>,
    pub capacity: usize,
}

impl Default for DecalStore {
    fn default() -> Self {
        Self { decals: Vec::new(), capacity: 32 }
    }
}

impl DecalStore {
    pub fn add(&mut self, decal: Decal) {
        if self.capacity == 0 {
            return;
        }
        self.decals.push(decal);
        while self.decals.len() > self.capacity {
            self.decals.remove(0);
        }
    }

    #[allow(dead_code)]
    pub fn len(&self) -> usize {
        self.decals.len()
    }

    #[allow(dead_code)]
    pub fn is_empty(&self) -> bool {
        self.decals.is_empty()
    }
}

/// Append one decal quad to `data`, offset 0.02 m along its normal to
/// avoid z-fighting with the struck surface.
pub fn decal_quad(data: &mut MeshData, decal: &Decal, color: [f32; 4]) {
    let mut n = Vec3::from_array(decal.normal);
    if n.length_squared() < 1e-12 {
        n = Vec3::Y;
    } else {
        n = n.normalize();
    }
    let reference = if n.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
    let t1 = reference.cross(n).normalize();
    let t2 = n.cross(t1);
    let center = Vec3::from_array(decal.center) + n * 0.02;
    let s = decal.size * 0.5;
    let base = data.positions.len() as u32;
    for (a, b) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        let p = center + t1 * (a * s) + t2 * (b * s);
        data.positions.push(p.to_array());
        data.normals.push(n.to_array());
        data.uvs.push([(a + 1.0) * 0.5, (b + 1.0) * 0.5]);
        data.colors.push(color);
    }
    data.indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
}

/// All live decals as one mesh (dark scorch quads, alpha in color).
pub fn build_decal_mesh(decals: &[Decal]) -> MeshData {
    let mut data = MeshData::default();
    for d in decals {
        decal_quad(&mut data, d, [0.05, 0.05, 0.05, 0.65]);
    }
    data
}

/// Marked ranges within a merged static mesh (diagnostics: which material
/// each span was authored for; the mesh is drawn once per material entity).
#[derive(Debug, Clone, PartialEq)]
pub struct MeshRange {
    pub first_index: u32,
    pub index_count: u32,
    pub material: usize,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_mesh_app_shape_matches_the_archived_builder() {
        let heights = vec![0.0f32, 1.0, 2.0, 3.0];
        let (pos, nrm, uv, colors, idx) = grid_mesh_app(&heights, 2, 2, 1.0, [0.2, 0.8, 0.2]);
        assert_eq!(pos.len(), 4);
        assert_eq!(nrm.len(), 4);
        assert_eq!(uv.len(), 4);
        assert_eq!(colors.len(), 4);
        assert_eq!(colors[0], [0.2, 0.8, 0.2]);
        assert_eq!(idx, vec![0, 2, 1, 1, 2, 3]);
        assert_eq!(pos[3], [1.0, 3.0, 1.0]);
    }

    #[test]
    fn tangents_follow_uv_axes_on_flat_quad() {
        // Quad in XZ plane with uv=(x,z): tangent must be +X.
        let mut data = MeshData::default();
        data.positions = vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 0.0, 1.0], [0.0, 0.0, 1.0]];
        data.normals = vec![[0.0, 1.0, 0.0]; 4];
        data.uvs = vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        data.colors = vec![[1.0, 1.0, 1.0, 1.0]; 4];
        data.indices = vec![0, 1, 2, 0, 2, 3];
        let tangents = data.compute_tangents();
        assert_eq!(tangents.len(), 4);
        for t in tangents {
            assert!((t[0] - 1.0).abs() < 1e-5 && t[1].abs() < 1e-5 && t[2].abs() < 1e-5, "tangent {t:?}");
            assert_eq!(t[3], 1.0);
        }
    }

    #[test]
    fn lod_selector_thresholds_and_hysteresis() {
        let sel = LodSelector::default();
        assert_eq!(sel.thresholds, vec![80.0, 200.0]);
        assert_eq!(sel.lod_at(0.0), 0);
        assert_eq!(sel.lod_at(80.0), 0, "at threshold stays lower");
        assert_eq!(sel.lod_at(80.1), 1);
        assert_eq!(sel.lod_at(200.0), 1);
        assert_eq!(sel.lod_at(200.1), 2);
        assert_eq!(sel.lod_at(f32::NAN), 0);
        assert_eq!(sel.lod_at(-5.0), 0);
        assert_eq!(sel.lod_at(f32::INFINITY), 0, "non-finite treated as 0");

        let mut tr = LodTracker::default();
        assert_eq!(tr.lod(), 0);
        assert!(!tr.update(85.0), "inside +10% band of 80: no switch");
        assert_eq!(tr.lod(), 0);
        assert!(tr.update(88.1), "beyond 80*1.1: switch up");
        assert_eq!(tr.lod(), 1);
        assert!(!tr.update(75.0), "inside -10% band of 80: no switch down");
        assert_eq!(tr.lod(), 1);
        assert!(tr.update(71.9), "below 80*0.9: switch down");
        assert_eq!(tr.lod(), 0);
        // Multi-level jump in one update.
        assert!(tr.update(500.0));
        assert_eq!(tr.lod(), 2);
        // Constructor sanitizes thresholds (sorted, deduped, positive).
        let sel = LodSelector::new(vec![200.0, -1.0, 80.0, 80.0, f32::NAN]);
        assert_eq!(sel.thresholds, vec![80.0, 200.0]);
    }

    #[test]
    fn decal_quad_orients_to_surface_normal() {
        // Floor hit (normal +Y): quad lies in XZ at y = center.y + 0.02.
        let mut floor = MeshData::default();
        decal_quad(&mut floor, &Decal { center: [1.0, 2.0, 3.0], normal: [0.0, 1.0, 0.0], size: 0.4 }, [0.0, 0.0, 0.0, 0.65]);
        assert_eq!(floor.positions.len(), 4);
        assert!(floor.positions.iter().all(|p| (p[1] - 2.02).abs() < 1e-6), "floor quad at +eps: {:?}", floor.positions);
        // Wall hit (normal +X): quad lies in YZ at x = center.x + 0.02.
        let mut wall = MeshData::default();
        decal_quad(&mut wall, &Decal { center: [5.0, 1.0, 1.0], normal: [1.0, 0.0, 0.0], size: 0.4 }, [0.0, 0.0, 0.0, 0.65]);
        assert!(wall.positions.iter().all(|p| (p[0] - 5.02).abs() < 1e-6), "wall quad at +eps: {:?}", wall.positions);
        // Degenerate normal falls back to +Y.
        let mut degen = MeshData::default();
        decal_quad(&mut degen, &Decal { center: [0.0, 0.0, 0.0], normal: [0.0, 0.0, 0.0], size: 0.2 }, [0.0, 0.0, 0.0, 0.65]);
        assert!(degen.positions.iter().all(|p| (p[1] - 0.02).abs() < 1e-6));
        // Store evicts oldest past capacity.
        let mut store = DecalStore { decals: Vec::new(), capacity: 2 };
        for i in 0..4 {
            store.add(Decal { center: [i as f32, 0.0, 0.0], normal: [0.0, 1.0, 0.0], size: 0.1 });
        }
        assert_eq!(store.len(), 2);
        assert_eq!(store.decals[0].center[0], 2.0);
        assert_eq!(build_decal_mesh(&store.decals).positions.len(), 8);
    }

    #[test]
    fn mesh_data_box_and_mesh_conversion() {
        let mut data = MeshData::default();
        data.push_box([1.0, 2.0, 3.0], [0.5, 0.5, 0.5], [1.0, 0.0, 0.0], 1.0);
        assert_eq!(data.vertex_count(), 24, "6 faces x 4 split-corner vertices");
        assert_eq!(data.indices.len(), 36);
        assert!(data.indices.iter().all(|&i| (i as usize) < data.vertex_count()));
        // Winding: every triangle's geometric normal must agree with
        // its stored per-face normal (CCW front faces for Bevy).
        for tri in data.indices.chunks_exact(3) {
            let p: Vec<Vec3> = tri.iter().map(|&i| Vec3::from_array(data.positions[i as usize])).collect();
            let geo = (p[1] - p[0]).cross(p[2] - p[0]);
            let stored = Vec3::from_array(data.normals[tri[0] as usize]);
            assert!(geo.dot(stored) > 0.0, "triangle {tri:?} faces away from its normal");
        }
        // All six axis normals present, four vertices each.
        for axis in 0..3 {
            for sign in [-1.0f32, 1.0] {
                let n = data.normals.iter().filter(|v| v[axis] == sign && v.iter().enumerate().all(|(i, c)| i == axis || *c == 0.0)).count();
                assert_eq!(n, 4, "axis {axis} sign {sign}");
            }
        }
        let mesh = data.to_mesh();
        assert_eq!(
            mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap().len(),
            24
        );
        assert_eq!(mesh.attribute(Mesh::ATTRIBUTE_COLOR).unwrap().len(), 24);
        assert_eq!(mesh.attribute(Mesh::ATTRIBUTE_TANGENT).unwrap().len(), 24);
        // Empty data still yields a valid (hidden) mesh.
        let empty = MeshData::default().to_mesh();
        assert_eq!(empty.attribute(Mesh::ATTRIBUTE_POSITION).unwrap().len(), 3);
    }

    #[test]
    fn push_box_yaw_rotates_extents() {
        let mut data = MeshData::default();
        // yaw=pi/2: forward=+X, right=+Z. Half (right=1, up=2,
        // forward=3) must extent x by 3, z by 1, y by 2.
        data.push_box_yaw([10.0, 0.0, 20.0], [1.0, 2.0, 3.0], [1.0, 1.0, 1.0], 1.0, std::f32::consts::FRAC_PI_2);
        let xs: Vec<f32> = data.positions.iter().map(|p| p[0]).collect();
        let zs: Vec<f32> = data.positions.iter().map(|p| p[2]).collect();
        assert!((xs.iter().cloned().fold(f32::INFINITY, f32::min) - 7.0).abs() < 1e-5);
        assert!((zs.iter().cloned().fold(f32::INFINITY, f32::min) - 19.0).abs() < 1e-5);
        assert!((zs.iter().cloned().fold(f32::NEG_INFINITY, f32::max) - 21.0).abs() < 1e-5);
        // yaw=0 keeps local axes aligned with world (forward=-Z).
        let mut flat = MeshData::default();
        flat.push_box_yaw([0.0, 0.0, 0.0], [1.0, 1.0, 4.0], [1.0, 1.0, 1.0], 1.0, 0.0);
        let zs: Vec<f32> = flat.positions.iter().map(|p| p[2]).collect();
        assert!((zs.iter().cloned().fold(f32::NEG_INFINITY, f32::max) - 4.0).abs() < 1e-5);
    }

    #[test]
    fn sky_dome_gradient_and_shape() {
        let dome = sky_dome_mesh(100.0);
        assert_eq!(dome.positions.len(), 13 * 32);
        assert_eq!(dome.colors.len(), dome.positions.len());
        for p in &dome.positions {
            let len = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
            assert!((len - 100.0).abs() < 1e-3, "vertex on sphere: {len}");
        }
        // Ring 0 (zenith) is bluer/deeper than the horizon ring
        // (index 6 of 12 = equator).
        let zenith = dome.colors[0];
        let equator = dome.colors[6 * 32];
        assert!(zenith[2] < equator[2] && zenith[1] < equator[1], "zenith {zenith:?} vs horizon {equator:?}");
        assert!(dome.indices.iter().all(|&i| (i as usize) < dome.positions.len()));
    }

    #[test]
    fn mip_chain_halves_with_box_average() {
        // 4x4: quadrant means are (10,20,30,40)-ish per channel block.
        let mut img = vec![0u8; 4 * 4 * 4];
        for y in 0..4u32 {
            for x in 0..4u32 {
                let o = ((y * 4 + x) * 4) as usize;
                let v = if x < 2 && y < 2 { 40 } else if x >= 2 && y < 2 { 80 } else if y >= 2 { 120 } else { 0 };
                img[o] = v;
                img[o + 1] = v / 2;
                img[o + 2] = 255 - v;
                img[o + 3] = 255;
            }
        }
        let levels = mip_chain(&img, 4, 4);
        assert_eq!(levels.len(), 3, "4x4 -> 2x2 -> 1x1");
        assert_eq!(levels[0], img);
        assert_eq!(levels[1].len(), 2 * 2 * 4);
        assert_eq!(&levels[1][0..4], &[40, 20, 215, 255], "top-left quadrant");
        assert_eq!(&levels[1][4..8], &[80, 40, 175, 255], "top-right quadrant");
        assert_eq!(levels[2].len(), 4);
        // Odd dimensions halve by shift and still terminate at 1x1.
        let odd_levels = mip_chain(&vec![7u8; 5 * 3 * 4], 5, 3);
        assert_eq!(odd_levels.len(), 3, "5x3 -> 2x1 -> 1x1");
        assert_eq!(odd_levels[2], vec![7u8; 4]);
        // 1x1 input is its own chain.
        assert_eq!(mip_chain(&[1, 2, 3, 4], 1, 1).len(), 1);
    }

    #[test]
    fn presentation_oracle_fixture_matches() {
        // Independent differential: tools/presentation_oracle.py
        // reimplements push_box / mip_chain / compute_tangents /
        // sky_dome_mesh from the spec in float64 (no shared code).
        // Regenerate with `python3 tools/presentation_oracle.py`.
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../analysis/fixtures/presentation_oracle.txt");
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("presentation fixture {}: {e}", path.display()));

        fn hex_bytes(s: &str) -> Vec<u8> {
            assert!(s.len() % 2 == 0, "odd hex length {}", s.len());
            (0..s.len() / 2)
                .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
                .collect()
        }
        // Oracle is float64, Rust is f32: absolute tolerance scaled by
        // magnitude (2e-6 for O(1) values, as documented in the fixture).
        let close_at = |ctx: &str, got: f32, want: f32, scale: f32| {
            let tol = 2e-6f32 * scale.abs().max(1.0);
            assert!(
                (got - want).abs() <= tol,
                "{ctx}: got {got} want {want} (tol {tol})"
            );
        };
        let close = |ctx: &str, got: f32, want: f32| close_at(ctx, got, want, want);
        let floats = |t: &[&str]| -> Vec<f32> { t.iter().map(|x| x.parse().unwrap()).collect() };

        let mut box_mesh: Option<MeshData> = None;
        let mut mip_levels: Option<Vec<Vec<u8>>> = None;
        let mut tangent_mesh: Option<MeshData> = None;
        let mut dome: Option<MeshData> = None;
        let mut sky_radius = 0.0f32;
        let (mut box_cases, mut mip_cases, mut tangent_cases, mut sky_cases) = (0, 0, 0, 0);

        for (line_no, line) in text.lines().enumerate() {
            let line_no = line_no + 1;
            let t: Vec<&str> = line.split_whitespace().collect();
            if t.is_empty() || t[0].starts_with('#') {
                continue;
            }
            match t[0] {
                "box" => {
                    let f = floats(&t[1..]);
                    assert_eq!(f.len(), 10, "line {line_no}");
                    let mut data = MeshData::default();
                    data.push_box(
                        [f[0], f[1], f[2]],
                        [f[3], f[4], f[5]],
                        [f[6], f[7], f[8]],
                        f[9],
                    );
                    assert_eq!(data.vertex_count(), 24, "line {line_no}");
                    assert_eq!(data.indices.len(), 36, "line {line_no}");
                    box_mesh = Some(data);
                    box_cases += 1;
                }
                "bv" => {
                    let data = box_mesh.as_ref().expect("bv before box");
                    let i: usize = t[1].parse().unwrap();
                    let f = floats(&t[2..]);
                    assert_eq!(f.len(), 12, "line {line_no}");
                    for k in 0..3 {
                        close(&format!("line {line_no} pos[{i}][{k}]"), data.positions[i][k], f[k]);
                        close(&format!("line {line_no} nrm[{i}][{k}]"), data.normals[i][k], f[3 + k]);
                    }
                    for k in 0..2 {
                        close(&format!("line {line_no} uv[{i}][{k}]"), data.uvs[i][k], f[6 + k]);
                    }
                    for k in 0..4 {
                        close(&format!("line {line_no} col[{i}][{k}]"), data.colors[i][k], f[8 + k]);
                    }
                }
                "bi" => {
                    let data = box_mesh.as_ref().expect("bi before box");
                    let idx: Vec<u32> = t[1..].iter().map(|x| x.parse().unwrap()).collect();
                    assert_eq!(data.indices, idx, "line {line_no}");
                }
                "mip" => {
                    let w: u32 = t[1].parse().unwrap();
                    let h: u32 = t[2].parse().unwrap();
                    let rgba = hex_bytes(t[3]);
                    assert_eq!(rgba.len(), (w * h * 4) as usize, "line {line_no}");
                    mip_levels = Some(mip_chain(&rgba, w, h));
                    mip_cases += 1;
                }
                "ml" => {
                    let levels = mip_levels.as_ref().expect("ml before mip");
                    let level: usize = t[1].parse().unwrap();
                    let w: u32 = t[2].parse().unwrap();
                    let h: u32 = t[3].parse().unwrap();
                    let want = hex_bytes(t[4]);
                    let got = &levels[level];
                    assert_eq!(got.len(), (w * h * 4) as usize, "line {line_no} level {level} size");
                    assert_eq!(got.as_slice(), want.as_slice(), "line {line_no} level {level} bytes");
                }
                "tan" => {
                    tangent_mesh = Some(MeshData::default());
                    tangent_cases += 1;
                }
                "tp" => {
                    let data = tangent_mesh.as_mut().expect("tp before tan");
                    let i: usize = t[1].parse().unwrap();
                    assert_eq!(i, data.positions.len(), "line {line_no}");
                    let f = floats(&t[2..]);
                    assert_eq!(f.len(), 3, "line {line_no}");
                    data.positions.push([f[0], f[1], f[2]]);
                }
                "tu" => {
                    let data = tangent_mesh.as_mut().expect("tu before tan");
                    let i: usize = t[1].parse().unwrap();
                    assert_eq!(i, data.uvs.len(), "line {line_no}");
                    let f = floats(&t[2..]);
                    assert_eq!(f.len(), 2, "line {line_no}");
                    data.uvs.push([f[0], f[1]]);
                }
                "ti" => {
                    let data = tangent_mesh.as_mut().expect("ti before tan");
                    for x in &t[1..] {
                        data.indices.push(x.parse().unwrap());
                    }
                }
                "tx" => {
                    let data = tangent_mesh.as_ref().expect("tx before tan");
                    let i: usize = t[1].parse().unwrap();
                    let f = floats(&t[2..]);
                    assert_eq!(f.len(), 4, "line {line_no}");
                    let tangents = data.compute_tangents();
                    assert_eq!(tangents.len(), data.positions.len(), "line {line_no}");
                    assert!(i < tangents.len(), "line {line_no}");
                    for k in 0..3 {
                        close(&format!("line {line_no} tan[{i}][{k}]"), tangents[i][k], f[k]);
                    }
                    close(&format!("line {line_no} tan[{i}].w"), tangents[i][3], f[3]);
                }
                "sky" => {
                    let radius: f32 = t[1].parse().unwrap();
                    let nv: usize = t[2].parse().unwrap();
                    let ni: usize = t[3].parse().unwrap();
                    let d = sky_dome_mesh(radius);
                    assert_eq!(d.positions.len(), nv, "line {line_no}");
                    assert_eq!(d.indices.len(), ni, "line {line_no}");
                    assert_eq!(d.normals.len(), nv, "line {line_no}");
                    assert_eq!(d.uvs.len(), nv, "line {line_no}");
                    assert_eq!(d.colors.len(), nv, "line {line_no}");
                    dome = Some(d);
                    sky_radius = radius;
                    sky_cases += 1;
                }
                "sv" => {
                    let d = dome.as_ref().expect("sv before sky");
                    let ring: usize = t[1].parse().unwrap();
                    let seg: usize = t[2].parse().unwrap();
                    // positions = (RINGS + 1) * SEGMENTS, RINGS = 12 from the spec.
                    let segments = d.positions.len() / 13;
                    let i = ring * segments + seg;
                    let f = floats(&t[3..]);
                    assert_eq!(f.len(), 12, "line {line_no}");
                    for k in 0..3 {
                        // Position components are O(radius), even near zero.
                        close_at(&format!("line {line_no} sky pos[{ring},{seg}][{k}]"), d.positions[i][k], f[k], sky_radius);
                        close(&format!("line {line_no} sky nrm[{ring},{seg}][{k}]"), d.normals[i][k], f[3 + k]);
                    }
                    for k in 0..2 {
                        close(&format!("line {line_no} sky uv[{ring},{seg}][{k}]"), d.uvs[i][k], f[6 + k]);
                    }
                    for k in 0..4 {
                        close(&format!("line {line_no} sky col[{ring},{seg}][{k}]"), d.colors[i][k], f[8 + k]);
                    }
                }
                "si" => {
                    let d = dome.as_ref().expect("si before sky");
                    let tri: usize = t[1].parse().unwrap();
                    let want: Vec<u32> = t[2..].iter().map(|x| x.parse().unwrap()).collect();
                    assert_eq!(&d.indices[tri * 3..tri * 3 + 3], want.as_slice(), "line {line_no} tri {tri}");
                }
                other => panic!("line {line_no}: unknown record {other}"),
            }
        }
        assert!(box_cases > 0 && mip_cases > 0 && tangent_cases > 0 && sky_cases > 0);
    }
}
