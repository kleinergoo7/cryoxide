//! World materials: texture/material resolution from the
//! authorized paks (terrain/brush params, diffuse + normal maps)
//! and Bevy `StandardMaterial` creation for the static scene.

use bevy::prelude::*;
use crate::tex::make_image;

/// Material texture index meaning "no texture bound" (sentinel;
/// `Vec::get` on it yields `None`). Used for the brush material,
/// whose authored diffuse is the editor `defaultnoUVs.dds`
/// "No UV Map" placeholder — binding it tiled magenta lettering
/// over every solid brush in screenshots.
pub(crate) const NO_TEXTURE: usize = usize::MAX;

/// Material textures used by the static world plus the material
/// index of each geometry group.
pub(crate) struct WorldMaterials {
    pub(crate) textures: Vec<(u32, u32, Vec<u8>)>,
    pub(crate) terrain: usize,
    pub(crate) brush: usize,
    pub(crate) terrain_params: MaterialParams,
    pub(crate) brush_params: MaterialParams,
    /// Brush tangent-space normal map (from `Normalmap`, or converted
    /// from `Bumpmap` height), if the material references one.
    pub(crate) normal_texture: Option<(u32, u32, Vec<u8>)>,
}

/// `.mtl` surface parameters mapped onto Bevy `StandardMaterial`.
///
/// Documented provisional mapping (CryEngine's Illum shader has no
/// direct StandardMaterial equivalent): diffuse RGB → base-color tint,
/// opacity → base-color alpha + blend mode, specular luminance →
/// metallic, shininess → roughness (`1 − shininess/128`, clamped),
/// emissive → emissive color.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct MaterialParams {
    pub(crate) diffuse: [f32; 3],
    pub(crate) specular: [f32; 3],
    pub(crate) emissive: [f32; 3],
    pub(crate) opacity: f32,
    pub(crate) shininess: f32,
}

impl Default for MaterialParams {
    fn default() -> Self {
        Self {
            diffuse: [1.0, 1.0, 1.0],
            specular: [0.0, 0.0, 0.0],
            emissive: [0.0, 0.0, 0.0],
            opacity: 1.0,
            shininess: 12.8, // roughness 0.9 under the mapping below
        }
    }
}

impl MaterialParams {
    pub(crate) fn from_mtl(m: &cryoxide_core::mtl::Material) -> Self {
        Self {
            diffuse: m.diffuse,
            specular: m.specular,
            emissive: m.emissive,
            opacity: m.opacity,
            shininess: m.shininess,
        }
    }

    pub(crate) fn roughness(&self) -> f32 {
        (1.0 - (self.shininess / 128.0).clamp(0.0, 1.0)).clamp(0.05, 1.0)
    }

    pub(crate) fn metallic(&self) -> f32 {
        let lum = 0.2126 * self.specular[0] + 0.7152 * self.specular[1] + 0.0722 * self.specular[2];
        lum.clamp(0.0, 1.0)
    }

    pub(crate) fn base_color(&self) -> Color {
        Color::srgba(
            self.diffuse[0].clamp(0.0, 1.0),
            self.diffuse[1].clamp(0.0, 1.0),
            self.diffuse[2].clamp(0.0, 1.0),
            self.opacity.clamp(0.0, 1.0),
        )
    }

    pub(crate) fn emissive_color(&self) -> bevy::color::LinearRgba {
        bevy::color::LinearRgba::from(Color::srgb(
            self.emissive[0].clamp(0.0, 1.0),
            self.emissive[1].clamp(0.0, 1.0),
            self.emissive[2].clamp(0.0, 1.0),
        ))
    }

    pub(crate) fn alpha_mode(&self) -> AlphaMode {
        if self.opacity >= 0.999 {
            AlphaMode::Opaque
        } else {
            AlphaMode::Blend
        }
    }
}

impl WorldMaterials {
    pub(crate) fn empty() -> Self {
        Self {
            textures: Vec::new(),
            terrain: 0,
            brush: NO_TEXTURE,
            terrain_params: MaterialParams::default(),
            brush_params: MaterialParams::default(),
            normal_texture: None,
        }
    }

    #[cfg(test)]
    pub(crate) fn fallback() -> Self {
        Self {
            textures: Vec::new(),
            terrain: 0,
            brush: NO_TEXTURE,
            terrain_params: MaterialParams::default(),
            brush_params: MaterialParams::default(),
            normal_texture: None,
        }
    }
}

/// Locate `<name>.mtl` under the engine root. The original ran on
/// case-insensitive Windows paths; on Linux we try the conventional
/// capitalized directory names first, then lowercase, under both the
/// engine root and the Game directory. Heuristic, documented.
pub(crate) fn find_material_file(game_dir: &std::path::Path, name: &str) -> Option<std::path::PathBuf> {
    let root = game_dir.parent().unwrap_or(game_dir);
    let segs: Vec<&str> = name.split('/').filter(|s| !s.is_empty()).collect();
    let (file, dirs) = segs.split_last()?;
    let mut candidates = Vec::new();
    for base in [root.to_path_buf(), game_dir.to_path_buf()] {
        for cap in [true, false] {
            let mut p = base.clone();
            for d in dirs {
                if cap {
                    let mut c = d.chars();
                    let seg = match c.next() {
                        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                        None => String::new(),
                    };
                    p.push(seg);
                } else {
                    p.push(*d);
                }
            }
            p.push(format!("{file}.mtl"));
            if !candidates.contains(&p) {
                candidates.push(p);
            }
        }
    }
    candidates.into_iter().find(|p| p.exists())
}

/// Load the static world's material textures (Bevy StandardMaterial): the terrain grass DDS and
/// the brush material's `.mtl` diffuse texture (resolved from the legacy
/// material name through the pak archives). Missing pieces fall back to
/// material 0; an empty texture list means untextured vertex-color materials.
pub(crate) fn load_world_materials(game_dir: &std::path::Path) -> WorldMaterials {
    use cryoxide_core::pak::PakArchive;
    let mut textures: Vec<(u32, u32, Vec<u8>)> = Vec::new();
    let mut terrain = 0;
    if let Ok(pak) = PakArchive::open_file(&game_dir.join("Textures.pak")) {
        if let Some(tex) = pak
            .extract("Textures/Terrain/plains_grass_green.dds")
            .ok()
            .and_then(|dds| cryoxide_core::dds::decode_level(&dds, 0).ok())
        {
            terrain = textures.len();
            textures.push((tex.width, tex.height, tex.rgba));
        }
    }
    let mut brush = NO_TEXTURE;
    let brush_mtl = find_material_file(game_dir, "editor/objects/grid")
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|text| cryoxide_core::mtl::parse_mtl(&text).ok());
    let brush_params = brush_mtl.as_ref().map(MaterialParams::from_mtl).unwrap_or_default();
    let decode_pak_dds = |file: &str| {
        let pak = PakArchive::open_file(&game_dir.join("Textures.pak")).ok()?;
        let entry = pak
            .entries()
            .iter()
            .find(|e| e.name.eq_ignore_ascii_case(file))?
            .name
            .clone();
        let dds = pak.extract(&entry).ok()?;
        cryoxide_core::dds::decode_level(&dds, 0).ok()
    };
    // The island brushes' material (`editor/objects/grid`) references
    // `textures/defaults/defaultnouvs.dds` — the editor placeholder
    // whose pixels literally read "No UV Map" in mauve. Binding it
    // (tiled by brush world-scale UVs) painted magenta crosses over
    // every brush; treat that placeholder as untextured and let the
    // flat .mtl tint + vertex colors carry the brushes instead.
    let brush_texture = brush_mtl
        .as_ref()
        .and_then(|m| m.textures.iter().find(|t| t.map == "Diffuse").map(|t| t.file.clone()))
        .filter(|file| !file.to_lowercase().contains("defaultnouvs"))
        .and_then(|file| decode_pak_dds(&file));
    // Normalmap (direct) or Bumpmap (height -> tangent-space normals).
    let normal_texture = brush_mtl.as_ref().and_then(|m| {
        let direct = m
            .textures
            .iter()
            .find(|t| t.map.eq_ignore_ascii_case("Normalmap"))
            .map(|t| (t.file.clone(), false));
        let bump = m
            .textures
            .iter()
            .find(|t| t.map.eq_ignore_ascii_case("Bumpmap"))
            .map(|t| (t.file.clone(), true));
        let (file, is_bump) = direct.or(bump)?;
        let img = decode_pak_dds(&file)?;
        if is_bump {
            let height = cryoxide_core::mtl::luminance_rgba(&img.rgba, img.width, img.height);
            let normals = cryoxide_core::mtl::height_to_normal(
                &height,
                img.width as usize,
                img.height as usize,
                1.0,
            );
            Some((img.width, img.height, cryoxide_core::mtl::normals_to_rgba(&normals)))
        } else {
            Some((img.width, img.height, img.rgba))
        }
    });
    if let Some(tex) = brush_texture {
        brush = textures.len();
        textures.push((tex.width, tex.height, tex.rgba));
    }
    WorldMaterials {
        textures,
        terrain,
        brush,
        terrain_params: MaterialParams::default(),
        brush_params,
        normal_texture,
    }
}


/// Build the terrain + brush StandardMaterials from resolved
/// world materials (textures + mapped .mtl parameters). Shared by
/// startup and scene transitions.
pub(crate) fn make_scene_materials(
    world_materials: &WorldMaterials,
    images: &mut Assets<Image>,
    materials: &mut Assets<StandardMaterial>,
) -> (Handle<StandardMaterial>, Handle<StandardMaterial>) {
    let terrain_tex = world_materials
        .textures
        .get(world_materials.terrain)
        .map(|t| make_image(images, t, true));
    let brush_tex = world_materials
        .textures
        .get(world_materials.brush)
        .map(|t| make_image(images, t, true));
    let tp = &world_materials.terrain_params;
    let terrain_mat = materials.add(StandardMaterial {
        base_color: tp.base_color(),
        base_color_texture: terrain_tex,
        emissive: tp.emissive_color(),
        perceptual_roughness: tp.roughness(),
        metallic: tp.metallic(),
        alpha_mode: tp.alpha_mode(),
        ..Default::default()
    });
    let bp = &world_materials.brush_params;
    // Normal maps are linear data (not sRGB).
    let brush_normal = world_materials
        .normal_texture
        .as_ref()
        .map(|t| make_image(images, t, false));
    let brush_mat = materials.add(StandardMaterial {
        base_color: bp.base_color(),
        base_color_texture: brush_tex,
        normal_map_texture: brush_normal,
        emissive: bp.emissive_color(),
        perceptual_roughness: bp.roughness(),
        metallic: bp.metallic(),
        alpha_mode: bp.alpha_mode(),
        ..Default::default()
    });
    (terrain_mat, brush_mat)
}

