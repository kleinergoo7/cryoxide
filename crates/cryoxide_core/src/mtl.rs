//! CryEngine `.mtl` material parser (legacy asset compatibility).
//!
//! Subset parser for the XML dialect shipped in the authorized
//! extracted game (`Editor/Materials/*.mtl`): a root `<Material>`
//! element with scalar/channel attributes and nested `<Texture
//! Map=".." File="..">` references. Library files nest child
//! `<Material>` elements under `<SubMaterials>`; those parse as the
//! root's `sub_materials` (in document order), each keeping only its
//! own textures. Hand-written scanner (core is dependency-free);
//! unknown attributes/elements are ignored, malformed numbers/maps
//! are typed errors, never panics.

use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub struct TextureRef {
    pub map: String,
    pub file: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Material {
    pub shader: String,
    pub diffuse: [f32; 3],
    pub specular: [f32; 3],
    pub emissive: [f32; 3],
    pub opacity: f32,
    pub shininess: f32,
    pub flags: u32,
    pub textures: Vec<TextureRef>,
    /// The `Name` attribute (default "" when absent).
    pub name: String,
    /// Child materials in document order (empty for leaf materials).
    pub sub_materials: Vec<Material>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MtlError {
    NoMaterial,
    Malformed(String),
}

impl fmt::Display for MtlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoMaterial => write!(f, "no <Material> element found"),
            Self::Malformed(m) => write!(f, "malformed material: {m}"),
        }
    }
}

impl std::error::Error for MtlError {}

/// Mean luminance of decoded RGBA8 pixels as a heightfield in [0, 1].
pub fn luminance_rgba(rgba: &[u8], width: u32, height: u32) -> Vec<f32> {
    let n = (width as usize) * (height as usize);
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let o = i * 4;
        if o + 2 < rgba.len() {
            let r = rgba[o] as f32 / 255.0;
            let g = rgba[o + 1] as f32 / 255.0;
            let b = rgba[o + 2] as f32 / 255.0;
            out.push(0.2126 * r + 0.7152 * g + 0.0722 * b);
        } else {
            out.push(0.0);
        }
    }
    out
}

/// Convert a heightfield to tangent-space normals (Sobel gradients).
/// Convention: `n = normalize(-s·dh/dx, -s·dh/dy_row, 1)` where `dy` runs
/// along image rows; encoded normals are stored as `[x, y, z]` in [−1, 1].
/// A flat field yields `(0, 0, 1)` exactly.
pub fn height_to_normal(height: &[f32], width: usize, height_px: usize, strength: f32) -> Vec<[f32; 3]> {
    let mut out = Vec::with_capacity(width * height_px);
    let at = |x: isize, y: isize| -> f32 {
        let cx = x.clamp(0, width as isize - 1) as usize;
        let cy = y.clamp(0, height_px as isize - 1) as usize;
        height.get(cy * width + cx).copied().unwrap_or(0.0)
    };
    for y in 0..height_px as isize {
        for x in 0..width as isize {
            let dx = (at(x + 1, y - 1) + 2.0 * at(x + 1, y) + at(x + 1, y + 1))
                - (at(x - 1, y - 1) + 2.0 * at(x - 1, y) + at(x - 1, y + 1));
            let dy = (at(x - 1, y + 1) + 2.0 * at(x, y + 1) + at(x + 1, y + 1))
                - (at(x - 1, y - 1) + 2.0 * at(x, y - 1) + at(x + 1, y - 1));
            let n = [-dx * strength / 8.0, -dy * strength / 8.0, 1.0];
            let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            out.push(if len > 0.0 { [n[0] / len, n[1] / len, n[2] / len] } else { [0.0, 0.0, 1.0] });
        }
    }
    out
}

/// Encode tangent-space normals ([−1, 1]) as RGBA8 pixels.
pub fn normals_to_rgba(normals: &[[f32; 3]]) -> Vec<u8> {
    let mut out = Vec::with_capacity(normals.len() * 4);
    for n in normals {
        for c in n {
            out.push(((c.clamp(-1.0, 1.0) * 0.5 + 0.5) * 255.0).round() as u8);
        }
        out.push(255);
    }
    out
}

/// Extract `name="value"` (or single-quoted) attributes from a tag.
fn parse_attrs(tag: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let bytes = tag.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        // Find a name start: letter/underscore.
        while i < bytes.len() && !(bytes[i].is_ascii_alphabetic() || bytes[i] == b'_') {
            i += 1;
        }
        let name_start = i;
        while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' || bytes[i] == b'-') {
            i += 1;
        }
        if i == name_start {
            break;
        }
        let name = &tag[name_start..i];
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b'=' {
            continue;
        }
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || (bytes[i] != b'"' && bytes[i] != b'\'') {
            continue;
        }
        let quote = bytes[i];
        i += 1;
        let val_start = i;
        while i < bytes.len() && bytes[i] != quote {
            i += 1;
        }
        out.push((name.to_string(), tag[val_start..i].to_string()));
        i += 1; // closing quote (or end)
    }
    out
}

fn attr<'a>(attrs: &'a [(String, String)], name: &str) -> Option<&'a str> {
    attrs.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
}

fn parse_triplet(value: &str, field: &str) -> Result<[f32; 3], MtlError> {
    let parts: Vec<&str> = value.split(',').collect();
    if parts.len() != 3 {
        return Err(MtlError::Malformed(format!("{field} needs 3 comma-separated numbers")));
    }
    let mut out = [0.0f32; 3];
    for (i, p) in parts.iter().enumerate() {
        out[i] = p
            .trim()
            .parse::<f32>()
            .map_err(|_| MtlError::Malformed(format!("bad {field} number {p:?}")))?;
        if !out[i].is_finite() {
            return Err(MtlError::Malformed(format!("non-finite {field} number {p:?}")));
        }
    }
    Ok(out)
}

fn parse_f32(value: &str, field: &str) -> Result<f32, MtlError> {
    let v: f32 = value
        .trim()
        .parse()
        .map_err(|_| MtlError::Malformed(format!("bad {field} number {value:?}")))?;
    if !v.is_finite() {
        return Err(MtlError::Malformed(format!("non-finite {field}")));
    }
    Ok(v)
}

pub fn parse_mtl(text: &str) -> Result<Material, MtlError> {
    // All parsed materials in document order; `current` is the index of
    // the most recently opened <Material> (the one <Texture> tags belong to).
    let mut materials: Vec<Material> = Vec::new();
    let mut current: Option<usize> = None;
    let mut rest = text;
    while let Some(open) = rest.find('<') {
        let Some(close_rel) = rest[open..].find('>') else {
            break;
        };
        let close = open + close_rel;
        let tag = &rest[open + 1..close];
        let tag_trimmed = tag.trim();
        if let Some(root) = tag_trimmed.strip_prefix("Material") {
            // Element name must end at whitespace, '/', or end.
            if root.is_empty() || root.starts_with(|c: char| c.is_whitespace() || c == '/') {
                let attrs = parse_attrs(root);
                let triplet = |name: &str| -> Result<[f32; 3], MtlError> {
                    match attr(&attrs, name) {
                        Some(v) => parse_triplet(v, name),
                        None => Ok([0.0; 3]),
                    }
                };
                materials.push(Material {
                    shader: attr(&attrs, "Shader").unwrap_or_default().to_string(),
                    diffuse: triplet("Diffuse")?,
                    specular: triplet("Specular")?,
                    emissive: triplet("Emissive")?,
                    opacity: match attr(&attrs, "Opacity") {
                        Some(v) => parse_f32(v, "Opacity")?,
                        None => 1.0,
                    },
                    shininess: match attr(&attrs, "Shininess") {
                        Some(v) => parse_f32(v, "Shininess")?,
                        None => 0.0,
                    },
                    flags: match attr(&attrs, "MtlFlags") {
                        Some(v) => v.trim().parse::<u32>().map_err(|_| {
                            MtlError::Malformed(format!("bad MtlFlags {v:?}"))
                        })?,
                        None => 0,
                    },
                    textures: Vec::new(),
                    name: attr(&attrs, "Name").unwrap_or_default().to_string(),
                    sub_materials: Vec::new(),
                });
                current = Some(materials.len() - 1);
            }
        } else if let Some(tex) = tag_trimmed.strip_prefix("Texture") {
            if tex.is_empty() || tex.starts_with(|c: char| c.is_whitespace() || c == '/') {
                // A <Texture> before any <Material> has no owner: ignore it.
                if let Some(idx) = current {
                    let attrs = parse_attrs(tex);
                    materials[idx].textures.push(TextureRef {
                        map: attr(&attrs, "Map").unwrap_or_default().to_string(),
                        file: attr(&attrs, "File").unwrap_or_default().to_string(),
                    });
                }
            }
        }
        rest = &rest[close + 1..];
    }
    // Root is the first material; the rest (e.g. <SubMaterials> children)
    // become its sub_materials in document order. Root.textures holds
    // ONLY the root element's own <Texture> tags — previously all
    // textures merged onto the last material, which was the bug.
    let mut iter = materials.into_iter();
    let mut root = iter.next().ok_or(MtlError::NoMaterial)?;
    root.sub_materials = iter.collect();
    Ok(root)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "<Material MtlFlags=\"0\" Shader=\"Illum\" GenMask=\"268435456\" SurfaceType=\"\" Diffuse=\"1,0.5,0.25\" Specular=\"0,0,0\" Emissive=\"0.1,0,0\" Shininess=\"10\" Opacity=\"1\">\n <Textures>\n  <Texture Map=\"Diffuse\" File=\"textures/defaults/defaultnouvs.dds\">\n   <TexMod />\n  </Texture>\n </Textures>\n <PublicParams DebugUVScale=\"64\"/>\n <MaterialLayers />\n</Material>\n";

    #[test]
    fn synthetic_material_parses() {
        let m = parse_mtl(SAMPLE).unwrap();
        assert_eq!(m.shader, "Illum");
        assert_eq!(m.diffuse, [1.0, 0.5, 0.25]);
        assert_eq!(m.specular, [0.0, 0.0, 0.0]);
        assert_eq!(m.emissive, [0.1, 0.0, 0.0]);
        assert_eq!(m.opacity, 1.0);
        assert_eq!(m.shininess, 10.0);
        assert_eq!(m.flags, 0);
        assert_eq!(m.textures.len(), 1);
        assert_eq!(m.textures[0].map, "Diffuse");
        assert_eq!(m.textures[0].file, "textures/defaults/defaultnouvs.dds");
        // SAMPLE has no Name attr and no nested <Material>.
        assert_eq!(m.name, "");
        assert!(m.sub_materials.is_empty());
    }

    #[test]
    fn library_submaterials_parse_per_material() {
        let text = "<Material Name=\"Lib\" Diffuse=\"1,1,1\">\
            <SubMaterials>\
            <Material Name=\"Body\" Diffuse=\"0.2,0,0\" Shininess=\"10\">\
            <Textures><Texture Map=\"Diffuse\" File=\"textures/body.dds\"/></Textures>\
            </Material>\
            <Material Name=\"head\" Diffuse=\"0,0.3,0\"/>\
            </SubMaterials></Material>";
        let m = parse_mtl(text).unwrap();
        assert_eq!(m.name, "Lib");
        assert_eq!(m.diffuse, [1.0, 1.0, 1.0]);
        assert!(m.textures.is_empty());
        assert_eq!(m.sub_materials.len(), 2);
        let body = &m.sub_materials[0];
        assert_eq!(body.name, "Body");
        assert_eq!(body.diffuse, [0.2, 0.0, 0.0]);
        assert_eq!(body.shininess, 10.0);
        assert_eq!(body.textures.len(), 1);
        assert_eq!(body.textures[0].file, "textures/body.dds");
        assert!(body.sub_materials.is_empty());
        let head = &m.sub_materials[1];
        assert_eq!(head.name, "head");
        assert_eq!(head.diffuse, [0.0, 0.3, 0.0]);
        assert!(head.textures.is_empty());
    }

    #[test]
    fn texture_before_any_material_is_ignored() {
        let text = "<Texture Map=\"Diffuse\" File=\"orphan.dds\"/>\
            <Material Name=\"Solo\" Diffuse=\"1,0,0\"/>";
        let m = parse_mtl(text).unwrap();
        assert_eq!(m.name, "Solo");
        assert!(m.textures.is_empty());
        // No Material at all still errors (orphan texture alone is not a material).
        assert_eq!(
            parse_mtl("<Texture Map=\"Diffuse\" File=\"orphan.dds\"/>"),
            Err(MtlError::NoMaterial)
        );
    }

    #[test]
    fn defaults_and_error_cases() {
        let m = parse_mtl("<Material Shader=\"Lambert\"/>").unwrap();
        assert_eq!(m.opacity, 1.0);
        assert_eq!(m.diffuse, [0.0; 3]);
        assert!(m.textures.is_empty());
        assert_eq!(parse_mtl(""), Err(MtlError::NoMaterial));
        assert_eq!(parse_mtl("<NotAMaterial/>"), Err(MtlError::NoMaterial));
        assert!(matches!(
            parse_mtl("<Material Diffuse=\"1,2\"/>"),
            Err(MtlError::Malformed(_))
        ));
        assert!(matches!(
            parse_mtl("<Material Opacity=\"abc\"/>"),
            Err(MtlError::Malformed(_))
        ));
        assert!(matches!(
            parse_mtl("<Material MtlFlags=\"x\"/>"),
            Err(MtlError::Malformed(_))
        ));
        // Unterminated/malformed markup must not panic.
        let _ = parse_mtl("<Material Shader=");
        let _ = parse_mtl("<<<>>>\"\"\"");
    }

    #[test]
    fn real_default_rope_matches_oracle() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Editor/Materials/default_rope.mtl");
        let Ok(text) = std::fs::read_to_string(&path) else {
            eprintln!("skipping real-file differential: {} absent", path.display());
            return;
        };
        let m = parse_mtl(&text).unwrap();
        assert_eq!(m.shader, "Illum");
        assert_eq!(m.diffuse, [1.0, 1.0, 1.0]);
        assert_eq!(m.opacity, 1.0);
        assert_eq!(m.shininess, 10.0);
        assert_eq!(m.textures.len(), 1);
        assert_eq!(m.textures[0].file, "textures/defaults/defaultnouvs.dds");
    }

    #[test]
    fn real_library_submaterials_in_gamedata_pak() {
        use crate::pak::PakArchive;
        // Verified via python3+zipfile against GameData.pak:
        // Materials/Ocean/river_frozen_sss.mtl has root
        // <Material MtlFlags="256"> (no Name) and 3 <SubMaterials>
        // children: top (Diffuse 0.286275,0.286275,0.286275), side, proxy.
        let pak_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game/GameData.pak");
        let pak = match PakArchive::open_file(&pak_path) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("skipping real-file differential: {} ({e})", pak_path.display());
                return;
            }
        };
        let bytes = match pak.extract("Materials/Ocean/river_frozen_sss.mtl") {
            Ok(b) => b,
            Err(e) => {
                eprintln!("skipping real-file differential: entry absent ({e})");
                return;
            }
        };
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("<SubMaterials>"));
        let m = parse_mtl(&text).unwrap();
        assert_eq!(m.name, "");
        assert!(m.textures.is_empty());
        assert_eq!(m.sub_materials.len(), 3);
        assert_eq!(m.sub_materials[0].name, "top");
        assert_eq!(m.sub_materials[1].name, "side");
        assert_eq!(m.sub_materials[2].name, "proxy");
        assert!(m.sub_materials.iter().all(|s| !s.name.is_empty()));
        assert_eq!(m.sub_materials[0].diffuse, [0.286275, 0.286275, 0.286275]);
        assert!(m.sub_materials.iter().all(|s| s.sub_materials.is_empty()));
        assert!(!m.sub_materials[0].textures.is_empty());
    }

    #[test]
    fn height_to_normal_flat_and_ramps() {
        // Flat field -> exact (0, 0, 1).
        let flat = vec![0.5f32; 16];
        let n = height_to_normal(&flat, 4, 4, 1.0);
        assert!(n.iter().all(|v| *v == [0.0, 0.0, 1.0]));
        // Ramp rising in +x: normal tilts toward -x (nx < 0, nz > 0).
        let mut ramp_x = vec![0.0f32; 25];
        for y in 0..5 {
            for x in 0..5 {
                ramp_x[y * 5 + x] = x as f32 * 0.1;
            }
        }
        let n = height_to_normal(&ramp_x, 5, 5, 1.0);
        let center = n[2 * 5 + 2];
        assert!(center[0] < -0.05 && center[2] > 0.9, "x-ramp normal {center:?}");
        assert!(center[1].abs() < 1e-6);
        // Ramp rising in +y (rows): ny < 0 by our documented convention.
        let mut ramp_y = vec![0.0f32; 25];
        for y in 0..5 {
            for x in 0..5 {
                ramp_y[y * 5 + x] = y as f32 * 0.1;
            }
        }
        let n = height_to_normal(&ramp_y, 5, 5, 2.0);
        let center = n[2 * 5 + 2];
        assert!(center[1] < -0.1 && center[2] > 0.8, "y-ramp normal {center:?}");
        assert!(center[0].abs() < 1e-6);
        // Luminance + encoding round-trip endpoints.
        let lum = luminance_rgba(&[255, 255, 255, 255, 0, 0, 0, 255], 2, 1);
        assert!((lum[0] - 1.0).abs() < 1e-6 && lum[1] == 0.0);
        let px = normals_to_rgba(&[[0.0, 0.0, 1.0], [-1.0, 0.0, 0.0]]);
        assert_eq!(px, vec![128, 128, 255, 255, 0, 128, 128, 255]);
    }
}
