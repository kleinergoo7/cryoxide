//! Resolving CGF material names to `.mtl` parameters + diffuse texture.
//!
//! Island prop meshes are built from CGF models in `Objects.pak`.
//! Each CGF declares material names (0x14 chunks, surfaced by
//! `cryoxide_core::cgf::CgfFile::material_names`); this module maps
//! such a name to the surface parameters of its `.mtl` file and,
//! when possible, its decoded diffuse texture, so props no longer
//! have to render as untextured vertex colour.
//!
//! Resolution order for the `.mtl` bytes:
//!
//! 1. Loose filesystem files under the game directory (and, for
//!    editor materials, its parent — e.g. `editor/objects/grid`
//!    resolves to `../Editor/Objects/grid.mtl`).
//! 2. `GameData.pak`, then `Objects.pak` (GameData wins ties),
//!    looked up in a lazily built lowercase entry index.
//!
//! Provisional simplifications (documented, not exact equivalence):
//!
//! - Sub-material selection: `resolve` returns the root
//!   `<Material>` element of the `.mtl` file. `resolve_sub` looks
//!   the requested name up (case-insensitively, trimmed) among the
//!   root's `<SubMaterials>` children (`mtl::Material::sub_materials`,
//!   in document order, each carrying its own params/textures) and
//!   returns that child's params + diffuse texture. An empty or
//!   unmatched sub name falls back to the root material: the root
//!   params are the best available approximation and match the
//!   pre-subset (root-only) behaviour.
//! - Binary XML materials (`CryXmlB…` / `pbxml…` payloads) are
//!   unsupported and resolve as misses; only the text parser exists.
//! - Texture files are often authored as `.tif`/`.tga`/`.png`/`.jpg`
//!   whose `.dds` twin is substituted (see [`texture_candidates`]);
//!   twins live in Textures.pak, Objects.pak, or GameData.pak
//!   depending on the path (census: most Objects .mtl diffuses
//!   resolve inside Objects.pak itself), so all three are indexed.
//! - The editor placeholder diffuse (any path containing
//!   `defaultnouvs`) is skipped: binding it would tile magenta
//!   "No UV Map" lettering over the geometry.
//!
//! All failures (missing files, bad UTF-8, parse/decode errors)
//! resolve to `None`; this module never panics on malformed assets.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use cryoxide_core::pak::PakArchive;

/// Parameters of one `.mtl` material plus its decoded diffuse
/// texture `(width, height, RGBA8)` when one could be resolved.
#[derive(Debug, Clone, PartialEq)]
pub struct PropMaterialData {
    /// Shader name of the selected material (e.g. "Illum",
    /// "Nodraw"); the app skips rendering Nodraw subsets.
    pub shader: String,
    pub diffuse: [f32; 3],
    pub specular: [f32; 3],
    pub emissive: [f32; 3],
    pub opacity: f32,
    pub shininess: f32,
    pub texture: Option<(u32, u32, Vec<u8>)>,
}

/// Which pak a `.mtl` index entry was found in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MtlPak {
    GameData,
    Objects,
}

/// Which pak a diffuse texture lives in. Textures are NOT only in
/// Textures.pak: census showed most Objects .mtl diffuse paths
/// (e.g. `objects/autotest/grass_mix13.tif`) resolve to a `.dds`
/// twin inside Objects.pak itself. Search order: Textures,
/// Objects, GameData (first index insert wins ties).
#[derive(Clone, Copy)]
enum TexPak {
    Textures,
    Objects,
    GameData,
}

/// Stateful resolver: owns the pak handles and the result caches
/// (hits *and* misses, keyed by the lowercased material name —
/// and, for `resolve_sub`, by the `(root, sub)` pair).
pub struct PropMaterialResolver<'a> {
    game_dir: &'a Path,
    cache: HashMap<String, Option<PropMaterialData>>,
    /// `resolve_sub` cache: lowercased `(root, sub)` → result
    /// (hits and misses; `sub` is trimmed before lowercasing).
    sub_cache: HashMap<(String, String), Option<PropMaterialData>>,
    game_data_pak: Option<PakArchive>,
    objects_pak: Option<PakArchive>,
    textures_pak: Option<PakArchive>,
    /// Lowercase normalised entry name → (pak, original entry name)
    /// for every `.mtl` entry in GameData.pak / Objects.pak.
    mtl_index: HashMap<String, (MtlPak, String)>,
    /// Lowercase normalised entry name → (pak, original entry
    /// name) for every `.dds` entry in Textures.pak / Objects.pak /
    /// GameData.pak.
    texture_index: HashMap<String, (TexPak, String)>,
    mtl_indexes_built: bool,
    texture_index_built: bool,
    /// Resolution diagnostics (cache misses only): selection
    /// outcomes and diffuse-texture outcomes, for the startup log.
    /// Census context: most untextured resolved materials turned
    /// out to be library-root fallbacks (roots usually declare no
    /// diffuse of their own), not undecodable formats.
    sel_child: usize,
    sel_fallback: usize,
    sel_root_direct: usize,
    tex_ok: usize,
    tex_no_diffuse: usize,
    tex_placeholder: usize,
    tex_not_found: usize,
    tex_unsupported: usize,
    tex_decode_failed: usize,
}

impl<'a> PropMaterialResolver<'a> {
    pub fn new(game_dir: &'a Path) -> Self {
        Self {
            game_dir,
            cache: HashMap::new(),
            sub_cache: HashMap::new(),
            game_data_pak: None,
            objects_pak: None,
            textures_pak: None,
            mtl_index: HashMap::new(),
            texture_index: HashMap::new(),
            mtl_indexes_built: false,
            texture_index_built: false,
            sel_child: 0,
            sel_fallback: 0,
            sel_root_direct: 0,
            tex_ok: 0,
            tex_no_diffuse: 0,
            tex_placeholder: 0,
            tex_not_found: 0,
            tex_unsupported: 0,
            tex_decode_failed: 0,
        }
    }

    /// One-line diagnostic summary of resolution outcomes over
    /// distinct (uncached) materials, for the startup log.
    pub fn stats_summary(&self) -> String {
        format!(
            "child={} fallback={} root={} | tex ok={} no_diffuse={} placeholder={} not_found={} unsupported={} decode_failed={}",
            self.sel_child,
            self.sel_fallback,
            self.sel_root_direct,
            self.tex_ok,
            self.tex_no_diffuse,
            self.tex_placeholder,
            self.tex_not_found,
            self.tex_unsupported,
            self.tex_decode_failed
        )
    }

    /// Resolve `material_name` (as declared by a CGF, with or
    /// without a trailing `.mtl`) to its parameters + diffuse
    /// texture. `model_entry` is the pak entry of the owning model,
    /// used for model-directory-relative `.mtl` candidates.
    pub fn resolve(
        &mut self,
        material_name: &str,
        model_entry: &str,
    ) -> Option<PropMaterialData> {
        let normalized = normalize_material_name(material_name);
        let key = normalized.to_ascii_lowercase();
        if let Some(cached) = self.cache.get(&key) {
            return cached.clone();
        }
        let result = self.resolve_uncached(&normalized, model_entry);
        self.cache.insert(key, result.clone());
        result
    }

    /// Resolve `root_name`'s sub-material `sub_name` (e.g. a CGF
    /// subset's material inside a library `.mtl`'s `<SubMaterials>`)
    /// to that child's parameters + diffuse texture. `root_name`
    /// is normalised with [`normalize_material_name`]; `sub_name`
    /// is trimmed only and matched case-insensitively against the
    /// children's `Name`s. An empty or unmatched `sub_name` falls
    /// back to the root material (documented approximation: root
    /// params are the best available and match pre-subset
    /// behaviour). `model_entry` is used as in [`Self::resolve`]
    /// for model-directory-relative `.mtl` candidates. Results
    /// (hits and misses) are cached by lowercased `(root, sub)`.
    pub fn resolve_sub(
        &mut self,
        root_name: &str,
        sub_name: &str,
        model_entry: &str,
    ) -> Option<PropMaterialData> {
        let normalized = normalize_material_name(root_name);
        let sub = sub_name.trim();
        let key = (
            normalized.to_ascii_lowercase(),
            sub.to_ascii_lowercase(),
        );
        if let Some(cached) = self.sub_cache.get(&key) {
            return cached.clone();
        }
        let result = self.resolve_sub_uncached(&normalized, sub, model_entry);
        self.sub_cache.insert(key, result.clone());
        result
    }

    fn resolve_uncached(
        &mut self,
        normalized: &str,
        model_entry: &str,
    ) -> Option<PropMaterialData> {
        if normalized.is_empty() {
            return None;
        }
        let bytes = self.find_mtl_bytes(normalized, model_entry)?;
        let mat = parse_mtl_bytes(&bytes)?;
        self.sel_root_direct += 1;
        let selected = effective_selected(&mat);
        Some(self.data_from_material(selected))
    }

    fn resolve_sub_uncached(
        &mut self,
        normalized: &str,
        sub_name: &str,
        model_entry: &str,
    ) -> Option<PropMaterialData> {
        if normalized.is_empty() {
            return None;
        }
        let bytes = self.find_mtl_bytes(normalized, model_entry)?;
        let mat = parse_mtl_bytes(&bytes)?;
        let sub = sub_name.trim();
        if !sub.is_empty()
            && mat
                .sub_materials
                .iter()
                .any(|c| c.name.eq_ignore_ascii_case(sub))
        {
            self.sel_child += 1;
        } else {
            self.sel_fallback += 1;
        }
        let selected = effective_selected(select_submaterial(&mat, sub_name));
        Some(self.data_from_material(selected))
    }

    /// Shared tail: one selected material → params + its diffuse
    /// texture.
    fn data_from_material(
        &mut self,
        mat: &cryoxide_core::mtl::Material,
    ) -> PropMaterialData {
        let texture = self.resolve_diffuse_texture(mat);
        PropMaterialData {
            shader: mat.shader.clone(),
            diffuse: mat.diffuse,
            specular: mat.specular,
            emissive: mat.emissive,
            opacity: mat.opacity,
            shininess: mat.shininess,
            texture,
        }
    }

    /// First existing `.mtl` payload: loose filesystem first, then
    /// the pak indexes.
    fn find_mtl_bytes(&mut self, normalized: &str, model_entry: &str) -> Option<Vec<u8>> {
        for path in self.loose_candidate_paths(normalized) {
            if let Ok(bytes) = std::fs::read(&path) {
                return Some(bytes);
            }
        }
        self.ensure_indexes();
        for candidate in mtl_candidates(normalized, model_entry) {
            let Some((which, entry)) = self.mtl_index.get(&candidate) else {
                continue;
            };
            let entry = entry.clone();
            let pak = match which {
                MtlPak::GameData => self.game_data_pak.as_ref(),
                MtlPak::Objects => self.objects_pak.as_ref(),
            };
            if let Some(pak) = pak {
                if let Ok(bytes) = pak.extract(&entry) {
                    return Some(bytes);
                }
            }
        }
        None
    }

    /// Open GameData.pak / Objects.pak (file-backed, cheap tail
    /// read) and build the combined lowercase `.mtl` index.
    /// GameData entries are inserted first and win ties.
    fn ensure_indexes(&mut self) {
        if self.mtl_indexes_built {
            return;
        }
        self.mtl_indexes_built = true;
        for (which, file_name) in [
            (MtlPak::GameData, "GameData.pak"),
            (MtlPak::Objects, "Objects.pak"),
        ] {
            let path = self.game_dir.join(file_name);
            let Ok(pak) = PakArchive::open_file(&path) else {
                continue;
            };
            for entry in pak.entries() {
                let key = entry.name.replace('\\', "/").to_ascii_lowercase();
                if key.ends_with(".mtl") {
                    self.mtl_index
                        .entry(key)
                        .or_insert((which, entry.name.clone()));
                }
            }
            match which {
                MtlPak::GameData => self.game_data_pak = Some(pak),
                MtlPak::Objects => self.objects_pak = Some(pak),
            }
        }
    }

    /// Open Textures.pak / Objects.pak / GameData.pak (in that
    /// priority order) and build the combined lowercase `.dds`
    /// texture index. Handles already opened by `ensure_indexes`
    /// are reused, not reopened.
    fn ensure_texture_index(&mut self) {
        if self.texture_index_built {
            return;
        }
        self.texture_index_built = true;
        // Textures.pak first (authored textures home; wins ties).
        if let Ok(pak) = PakArchive::open_file(&self.game_dir.join("Textures.pak")) {
            for entry in pak.entries() {
                let key = entry.name.replace('\\', "/").to_ascii_lowercase();
                if key.ends_with(".dds") {
                    self.texture_index
                        .entry(key)
                        .or_insert((TexPak::Textures, entry.name.clone()));
                }
            }
            self.textures_pak = Some(pak);
        }
        for (which, file_name) in [
            (TexPak::Objects, "Objects.pak"),
            (TexPak::GameData, "GameData.pak"),
        ] {
            let handle = match which {
                TexPak::Objects => &mut self.objects_pak,
                TexPak::GameData => &mut self.game_data_pak,
                TexPak::Textures => unreachable!(),
            };
            if handle.is_none() {
                let Ok(pak) = PakArchive::open_file(&self.game_dir.join(file_name)) else {
                    continue;
                };
                *handle = Some(pak);
            }
            let pak = handle.as_ref().unwrap();
            for entry in pak.entries() {
                let key = entry.name.replace('\\', "/").to_ascii_lowercase();
                if key.ends_with(".dds") {
                    self.texture_index.entry(key).or_insert((which, entry.name.clone()));
                }
            }
        }
    }

    /// Loose-file candidates: `[game_dir, game_dir.parent()]` ×
    /// segment-casing variants of the material path.
    fn loose_candidate_paths(&self, normalized: &str) -> Vec<PathBuf> {
        let mut dirs: Vec<PathBuf> = vec![self.game_dir.to_path_buf()];
        if let Some(parent) = self.game_dir.parent() {
            dirs.push(parent.to_path_buf());
        }
        let variants = loose_rel_variants(normalized);
        let mut out: Vec<PathBuf> = Vec::new();
        for dir in &dirs {
            for rel in &variants {
                let path = dir.join(rel);
                if !out.contains(&path) {
                    out.push(path);
                }
            }
        }
        out
    }

    /// Decode the first `Diffuse`-mapped texture of `mat`, or
    /// `None` (parameters are still usable without a texture).
    fn resolve_diffuse_texture(
        &mut self,
        mat: &cryoxide_core::mtl::Material,
    ) -> Option<(u32, u32, Vec<u8>)> {
        let Some(tex) = mat
            .textures
            .iter()
            .find(|t| t.map.eq_ignore_ascii_case("Diffuse"))
        else {
            self.tex_no_diffuse += 1;
            if std::env::var_os("CRYOXIDE_MAT_DEBUG").is_some() {
                let maps: Vec<String> = mat
                    .textures
                    .iter()
                    .map(|t| format!("{}={}", t.map, t.file))
                    .collect();
                eprintln!(
                    "cryoxide-mat-debug: no Diffuse on material {:?} (shader={:?}, textures=[{}])",
                    mat.name,
                    mat.shader,
                    maps.join(", ")
                );
            }
            return None;
        };
        let file = tex.file.trim();
        if file.is_empty() {
            self.tex_no_diffuse += 1;
            return None;
        }
        // Editor placeholder ("No UV Map") — never bound.
        if file.to_ascii_lowercase().contains("defaultnouvs") {
            self.tex_placeholder += 1;
            return None;
        }
        self.ensure_texture_index();
        let mut any_hit = false;
        let mut last_unsupported = false;
        for candidate in texture_candidates(file) {
            let Some((which, entry)) = self.texture_index.get(&candidate) else {
                continue;
            };
            any_hit = true;
            let (which, entry) = (*which, entry.clone());
            let pak = match which {
                TexPak::Textures => self.textures_pak.as_ref(),
                TexPak::Objects => self.objects_pak.as_ref(),
                TexPak::GameData => self.game_data_pak.as_ref(),
            };
            let Some(pak) = pak else { continue };
            let Ok(bytes) = pak.extract(&entry) else {
                continue;
            };
            match cryoxide_core::dds::decode_level(&bytes, 0) {
                Ok(img) => {
                    self.tex_ok += 1;
                    return Some((img.width, img.height, img.rgba));
                }
                Err(e) => {
                    last_unsupported = matches!(
                        e,
                        cryoxide_core::dds::DdsError::UnsupportedFourCc(_)
                            | cryoxide_core::dds::DdsError::UnsupportedBitCount(_)
                    );
                }
            }
            // Found but undecodable: try the next candidate.
        }
        if !any_hit {
            self.tex_not_found += 1;
        } else if last_unsupported {
            self.tex_unsupported += 1;
        } else {
            self.tex_decode_failed += 1;
        }
        None
    }
}

/// Decode `.mtl` bytes to the parsed root material (with its
/// `sub_materials` children). Binary XML payloads are unsupported
/// (text parser only); bad UTF-8 / parse errors are misses.
fn parse_mtl_bytes(bytes: &[u8]) -> Option<cryoxide_core::mtl::Material> {
    if bytes.starts_with(b"CryXmlB") || bytes.starts_with(b"pbxml") {
        return None;
    }
    let text = std::str::from_utf8(bytes).ok()?;
    cryoxide_core::mtl::parse_mtl(text).ok()
}

/// Whole-material fallback for library roots: shipped roots
/// usually declare NO diffuse of their own (the diffuse lives on
/// the children; census of the island prop set: ~86 root
/// selections had no Diffuse entry). When `mat` has children but
/// no Diffuse entry of its own, render its first child that has
/// one (skipping e.g. leading proxy children). Leaf materials
/// (no children) are returned unchanged.
fn effective_selected<'a>(mat: &'a cryoxide_core::mtl::Material) -> &'a cryoxide_core::mtl::Material {
    let has_diffuse = mat
        .textures
        .iter()
        .any(|t| t.map.eq_ignore_ascii_case("Diffuse"));
    if has_diffuse || mat.sub_materials.is_empty() {
        return mat;
    }
    mat.sub_materials
        .iter()
        .find(|c| {
            c.textures
                .iter()
                .any(|t| t.map.eq_ignore_ascii_case("Diffuse"))
        })
        .unwrap_or(&mat.sub_materials[0])
}

/// Select the material to render for subset `sub_name`: the child
/// of `mat` whose `name` matches `sub_name` (trimmed,
/// case-insensitive), or `mat` itself when `sub_name` is empty or
/// matches no child (documented fallback-to-root).
fn select_submaterial<'a>(
    mat: &'a cryoxide_core::mtl::Material,
    sub_name: &str,
) -> &'a cryoxide_core::mtl::Material {
    let sub = sub_name.trim();
    if sub.is_empty() {
        return mat;
    }
    mat.sub_materials
        .iter()
        .find(|child| child.name.eq_ignore_ascii_case(sub))
        .unwrap_or(mat)
}

/// Trim, normalise separators to `/`, strip leading `/`/`./` and a
/// single trailing `.mtl` (case-insensitive). Case is preserved.
fn normalize_material_name(raw: &str) -> String {
    let mut s = raw.trim().replace('\\', "/");
    while let Some(rest) = s.strip_prefix("./") {
        s = rest.to_string();
    }
    s = s.trim_start_matches('/').trim_end_matches('/').to_string();
    if s.len() >= 4 && s[s.len() - 4..].eq_ignore_ascii_case(".mtl") {
        s.truncate(s.len() - 4);
    }
    s.trim_end_matches('/').to_string()
}

/// Lowercase directory part of `model_entry` ("" when it has none).
fn model_dir_of(model_entry: &str) -> String {
    let m = model_entry.trim().replace('\\', "/");
    match m.rfind('/') {
        Some(i) => m[..i].to_ascii_lowercase(),
        None => String::new(),
    }
}

/// Pure pak-lookup candidates for a material name: the name as
/// given, then relative to the model's directory. All lowercase
/// (matching the pak index keys), `.mtl` appended exactly once,
/// duplicates removed, order preserved.
fn mtl_candidates(name: &str, model_entry: &str) -> Vec<String> {
    let normalized = normalize_material_name(name).to_ascii_lowercase();
    if normalized.is_empty() {
        return Vec::new();
    }
    let mut out = vec![format!("{normalized}.mtl")];
    let model_dir = model_dir_of(model_entry);
    if !model_dir.is_empty() {
        let candidate = format!("{model_dir}/{normalized}.mtl");
        if !out.contains(&candidate) {
            out.push(candidate);
        }
    }
    out
}

/// Uppercase the first character of one path segment.
fn capitalize_first_letter(segment: &str) -> String {
    let mut chars = segment.chars();
    match chars.next() {
        None => String::new(),
        Some(first) => {
            let mut out: String = first.to_uppercase().collect();
            out.push_str(chars.as_str());
            out
        }
    }
}

/// Relative loose-file variants of a material path (each with
/// `.mtl` appended): as-is, directory segments capitalised
/// (`editor/objects/grid` → `Editor/Objects/grid`), every segment
/// capitalised, and first segment capitalised. Deduped.
fn loose_rel_variants(name: &str) -> Vec<String> {
    let normalized = normalize_material_name(name);
    if normalized.is_empty() {
        return Vec::new();
    }
    let segments: Vec<&str> = normalized.split('/').collect();
    let join = |segs: &[String]| segs.join("/");
    let capitalized: Vec<String> = segments.iter().map(|s| capitalize_first_letter(s)).collect();
    let mut capitalized_dirs = capitalized.clone();
    if let Some(last) = capitalized_dirs.last_mut() {
        *last = segments[segments.len() - 1].to_string();
    }
    let mut capitalized_first = segments.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    if let Some(first) = capitalized_first.first_mut() {
        *first = capitalize_first_letter(&segments[0]);
    }
    let mut variants: Vec<String> = Vec::new();
    for variant in [normalized.clone(), join(&capitalized_dirs), join(&capitalized), join(&capitalized_first)] {
        let with_ext = format!("{variant}.mtl");
        if !variants.contains(&with_ext) {
            variants.push(with_ext);
        }
    }
    variants
}

/// `.dds` twin of `path`, for authored texture extensions
/// (`.tif`/`.tga`/`.png`/`.jpg`/`.jpeg`) or extensionless paths;
/// `None` for `.dds` itself and other extensions.
fn dds_twin(path: &str) -> Option<String> {
    let last_start = path.rfind('/').map(|i| i + 1).unwrap_or(0);
    let last = &path[last_start..];
    match last.rfind('.') {
        None => Some(format!("{path}.dds")),
        Some(dot) if dot == 0 => Some(format!("{path}.dds")),
        Some(dot) => {
            let ext = &last[dot + 1..];
            if ext == "dds" {
                None
            } else if ["tif", "tga", "png", "jpg", "jpeg"].contains(&ext) {
                Some(format!("{}.dds", &path[..last_start + dot]))
            } else {
                None
            }
        }
    }
}

/// Pure Textures.pak lookup candidates (all lowercase, matching
/// the texture index): the file as-is, `Textures/`-prefixed when
/// it does not already start with `textures/`, then the `.dds`
/// twin of each of those. Deduped, order preserved.
fn texture_candidates(file: &str) -> Vec<String> {
    let normalized = normalize_material_name(file).to_ascii_lowercase();
    if normalized.is_empty() {
        return Vec::new();
    }
    let mut bases = vec![normalized.clone()];
    if !normalized.starts_with("textures/") {
        bases.push(format!("textures/{normalized}"));
    }
    let mut out = bases.clone();
    for base in &bases {
        if let Some(twin) = dds_twin(base) {
            if !out.contains(&twin) {
                out.push(twin);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn real_game_dir() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game")
    }

    #[test]
    fn pure_mtl_candidates_model_dir_suffix_and_case() {
        // Name without a directory + model in a subdirectory yields
        // the model-directory-relative candidate.
        let cands = mtl_candidates("widget_mat", "Objects/props/widget.cgf");
        assert_eq!(cands[0], "widget_mat.mtl");
        assert!(
            cands.contains(&"objects/props/widget_mat.mtl".to_string()),
            "candidates: {cands:?}"
        );

        // A `.mtl` suffix (any case) is stripped once, never doubled.
        let cands = mtl_candidates("Foo/Bar.MTL", "Objects/props/widget.cgf");
        assert_eq!(cands[0], "foo/bar.mtl");
        assert!(cands.iter().all(|c| !c.ends_with(".mtl.mtl")));

        // Lowercase normalisation applies to name and model entry.
        let cands = mtl_candidates("Foo/BAR", "Objects/Props/Widget.CGF");
        assert!(cands.iter().all(|c| *c == c.to_ascii_lowercase()), "{cands:?}");
        assert!(cands.contains(&"objects/props/foo/bar.mtl".to_string()));

        // Empty names and dir-less models produce no spurious entries.
        assert!(mtl_candidates("", "Objects/props/widget.cgf").is_empty());
        assert!(mtl_candidates("   ", "widget.cgf").is_empty());
        assert_eq!(mtl_candidates("widget_mat", "widget.cgf"), vec!["widget_mat.mtl"]);
        assert_eq!(mtl_candidates(".mtl", "widget.cgf"), Vec::<String>::new());
    }

    #[test]
    fn pure_texture_candidates_dds_twin() {
        // Already `textures/`-prefixed: as-is, then the .dds twin.
        let cands = texture_candidates("textures/alien_level_texture/base_metal/generic_b.tif");
        assert_eq!(
            cands,
            vec![
                "textures/alien_level_texture/base_metal/generic_b.tif".to_string(),
                "textures/alien_level_texture/base_metal/generic_b.dds".to_string(),
            ]
        );
        // Unprefixed: `Textures/` variant inserted before the twins.
        let cands = texture_candidates("Props/Crate.TGA");
        assert_eq!(
            cands,
            vec![
                "props/crate.tga".to_string(),
                "textures/props/crate.tga".to_string(),
                "props/crate.dds".to_string(),
                "textures/props/crate.dds".to_string(),
            ]
        );
        // A `.dds` file has no twin; empty input yields nothing.
        assert_eq!(texture_candidates("textures/x/y.dds"), vec!["textures/x/y.dds"]);
        assert!(texture_candidates("").is_empty());
    }

    #[test]
    fn pure_loose_variants_editor_grid() {
        // Capitalised directory segments, filename untouched:
        // `editor/objects/grid` → `Editor/Objects/grid.mtl`.
        let variants = loose_rel_variants("editor/objects/grid");
        assert_eq!(variants[0], "editor/objects/grid.mtl");
        assert!(
            variants.contains(&"Editor/Objects/grid.mtl".to_string()),
            "variants: {variants:?}"
        );
        assert!(loose_rel_variants("").is_empty());
    }

    /// Python-zipfile verified facts (see module task notes):
    /// `GameData.pak` entry `Materials/alien_level_material/
    /// generic_surfaces/generic_b.mtl` has Diffuse
    /// `0.192157,0.192157,0.192157` and Diffuse texture
    /// `textures/alien_level_texture/base_metal/generic_b.tif`,
    /// whose twin `Textures/alien_level_texture/base_metal/
    /// generic_B.dds` (512×512 DXT1) exists in `Textures.pak`.
    #[test]
    fn real_generic_b_params_texture_and_cache() {
        let game_dir = real_game_dir();
        if !game_dir.join("GameData.pak").exists() {
            eprintln!("skipping real-asset test: {} absent", game_dir.join("GameData.pak").display());
            return;
        }
        let mut resolver = PropMaterialResolver::new(&game_dir);
        let resolved = resolver
            .resolve(
                "Materials/alien_level_material/generic_surfaces/generic_b",
                "Objects/whatever/something.cgf",
            )
            .expect("generic_b material must resolve from GameData.pak");
        assert!((resolved.diffuse[0] - 0.192157).abs() < 1e-4, "diffuse {:?}", resolved.diffuse);
        assert!((resolved.diffuse[1] - 0.192157).abs() < 1e-4);
        assert!((resolved.diffuse[2] - 0.192157).abs() < 1e-4);
        // The .dds twin exists (verified above), so the texture
        // must be present and well-formed.
        let (w, h, rgba) = resolved
            .texture
            .as_ref()
            .expect("generic_B.dds twin exists in Textures.pak (python-verified)");
        assert!(*w > 0 && *h > 0, "texture dims {w}x{h}");
        assert_eq!(rgba.len(), (*w as usize) * (*h as usize) * 4);

        // Second resolve of the same name (different case/suffix)
        // hits the cache and returns an equal result.
        let again = resolver
            .resolve(
                "MATERIALS/alien_level_material/generic_surfaces/generic_b.MTL",
                "Objects/other/model.cgf",
            )
            .expect("cached resolve must succeed");
        assert_eq!(again, resolved);

        // Unknown materials miss (and are cached as misses).
        assert!(resolver.resolve("no/such/material", "Objects/whatever/something.cgf").is_none());
        assert!(resolver.resolve("NO/SUCH/MATERIAL", "Objects/whatever/something.cgf").is_none());
    }

    /// Loose editor material `Editor/Objects/grid.mtl` (verified
    /// present): Diffuse `1,1,1`, Diffuse texture is the
    /// `defaultnouvs` placeholder, which must be skipped.
    #[test]
    fn real_editor_grid_loose_material() {
        let game_dir = real_game_dir();
        let grid = game_dir
            .parent()
            .map(|p| p.join("Editor/Objects/grid.mtl"))
            .unwrap_or_default();
        if !grid.exists() {
            eprintln!("skipping real-asset test: {} absent", grid.display());
            return;
        }
        let mut resolver = PropMaterialResolver::new(&game_dir);
        let resolved = resolver
            .resolve("editor/objects/grid", "Objects/whatever/widget.cgf")
            .expect("editor grid material must resolve from the loose Editor tree");
        assert_eq!(resolved.diffuse, [1.0, 1.0, 1.0]);
        assert!(resolved.texture.is_none(), "defaultnouvs placeholder must be skipped");
    }

    #[test]
    fn pure_select_submaterial_match_and_root_fallback() {
        fn make(name: &str, diffuse: [f32; 3]) -> cryoxide_core::mtl::Material {
            cryoxide_core::mtl::Material {
                name: name.to_string(),
                shader: String::new(),
                diffuse,
                specular: [0.0; 3],
                emissive: [0.0; 3],
                opacity: 1.0,
                shininess: 0.0,
                flags: 0,
                textures: Vec::new(),
                sub_materials: Vec::new(),
            }
        }
        let mut root = make("Alienbase", [9.0, 9.0, 9.0]);
        root.sub_materials = vec![
            make("Body", [1.0, 0.0, 0.0]),
            make("head", [0.0, 1.0, 0.0]),
        ];
        // Case-insensitive match selects the child (trimmed).
        assert!(std::ptr::eq(
            select_submaterial(&root, "body"),
            &root.sub_materials[0]
        ));
        assert!(std::ptr::eq(
            select_submaterial(&root, " HEAD "),
            &root.sub_materials[1]
        ));
        assert_eq!(select_submaterial(&root, "Body").diffuse, [1.0, 0.0, 0.0]);
        // Empty / whitespace-only / unmatched subs fall back to root.
        assert!(std::ptr::eq(select_submaterial(&root, ""), &root));
        assert!(std::ptr::eq(select_submaterial(&root, "   "), &root));
        assert!(std::ptr::eq(
            select_submaterial(&root, "no_such_sub"),
            &root
        ));
    }

    #[test]
    fn pure_effective_selected_picks_first_diffuse_child() {
        fn make(name: &str, tex: Option<&str>) -> cryoxide_core::mtl::Material {
            cryoxide_core::mtl::Material {
                name: name.to_string(),
                shader: String::new(),
                diffuse: [0.0; 3],
                specular: [0.0; 3],
                emissive: [0.0; 3],
                opacity: 1.0,
                shininess: 0.0,
                flags: 0,
                textures: tex
                    .map(|f| vec![cryoxide_core::mtl::TextureRef {
                        map: "Diffuse".to_string(),
                        file: f.to_string(),
                    }])
                    .unwrap_or_default(),
                sub_materials: Vec::new(),
            }
        }
        // Library root with no own Diffuse; first child is a
        // textureless proxy, second carries the diffuse.
        let mut root = make("", None);
        root.sub_materials = vec![make("proxy", None), make("grass", Some("textures/grass.dds"))];
        assert!(std::ptr::eq(effective_selected(&root), &root.sub_materials[1]));
        // Root with its own Diffuse stays selected.
        let mut own = make("", Some("textures/root.dds"));
        own.sub_materials = vec![make("grass", Some("textures/grass.dds"))];
        assert!(std::ptr::eq(effective_selected(&own), &own));
        // Leaf without Diffuse is unchanged (nothing to fall to).
        let leaf = make("proxy", None);
        assert!(std::ptr::eq(effective_selected(&leaf), &leaf));
        // Children present but none with Diffuse: first child.
        let mut bare = make("", None);
        bare.sub_materials = vec![make("a", None), make("b", None)];
        assert!(std::ptr::eq(effective_selected(&bare), &bare.sub_materials[0]));
    }

    /// Python-zipfile verified facts: `Objects.pak` entry
    /// `Objects/Library/Architecture/Aircraftcarrier/props/pipes/
    /// testmaterial.mtl` is a library file whose root
    /// `<Material MtlFlags="256">` (no Diffuse attr) holds child
    /// `pipetest` with Diffuse `0.87450999,0.184314,0.184314`,
    /// Specular `1,1,1`, Shininess `9.9700003`, Diffuse texture
    /// `objects/library/architecture/aircraftcarrier/128gray.tif`
    /// whose `.dds` twin (16×16 DXT1) sits in Objects.pak at
    /// `Objects/Library/Architecture/Aircraftcarrier/128gray.dds`.
    #[test]
    fn real_testmaterial_submaterial_and_root_fallback() {
        let game_dir = real_game_dir();
        if !game_dir.join("Objects.pak").exists() {
            eprintln!(
                "skipping real-asset test: {} absent",
                game_dir.join("Objects.pak").display()
            );
            return;
        }
        const ROOT: &str =
            "Objects/Library/Architecture/Aircraftcarrier/props/pipes/testmaterial";
        fn assert_params_eq(a: &PropMaterialData, b: &PropMaterialData) {
            assert_eq!(a.diffuse, b.diffuse, "diffuse");
            assert_eq!(a.specular, b.specular, "specular");
            assert_eq!(a.emissive, b.emissive, "emissive");
            assert_eq!(a.opacity, b.opacity, "opacity");
            assert_eq!(a.shininess, b.shininess, "shininess");
        }
        let mut resolver = PropMaterialResolver::new(&game_dir);

        // Child selection: params come from `pipetest`, not root.
        let child = resolver
            .resolve_sub(ROOT, "pipetest", "")
            .expect("pipetest sub-material must resolve from Objects.pak");
        let expected = [0.87450999f32, 0.184314, 0.184314];
        for i in 0..3 {
            assert!(
                (child.diffuse[i] - expected[i]).abs() < 1e-4,
                "child diffuse[{i}] {} != {}",
                child.diffuse[i],
                expected[i]
            );
        }
        assert_eq!(child.specular, [1.0, 1.0, 1.0]);
        assert!((child.shininess - 9.9700003).abs() < 1e-4, "shininess {}", child.shininess);
        // The child's own diffuse twin exists and decodes (root has
        // no textures, so a texture proves child selection).
        let (w, h, rgba) = child
            .texture
            .as_ref()
            .expect("pipetest diffuse twin 128gray.dds exists in Objects.pak (python-verified)");
        assert_eq!((*w, *h), (16, 16), "child texture dims");
        assert_eq!(rgba.len(), 16 * 16 * 4);

        // Trimmed + differently-cased sub name hits the same entry.
        let again = resolver
            .resolve_sub(ROOT, " PIPETEST ", "")
            .expect("cached resolve_sub must succeed");
        assert_eq!(again, child);

        // Root resolution: the root declares no Diffuse of its own,
        // so the documented fallback renders its first child that
        // has one — here `pipetest` itself (the only child), i.e.
        // root resolution now equals child resolution.
        let root_resolved = resolver
            .resolve(ROOT, "")
            .expect("testmaterial root must resolve from Objects.pak");
        assert_eq!(root_resolved, child);

        // Unmatched sub falls back to the root material.
        let missing = resolver
            .resolve_sub(ROOT, "no_such_sub", "")
            .expect("unmatched sub must fall back to root");
        assert_params_eq(&missing, &root_resolved);
        assert_eq!(missing, root_resolved);

        // Empty sub falls back to the root material.
        let empty = resolver
            .resolve_sub(ROOT, "", "")
            .expect("empty sub must fall back to root");
        assert_params_eq(&empty, &root_resolved);
        assert_eq!(empty, root_resolved);
    }
}
