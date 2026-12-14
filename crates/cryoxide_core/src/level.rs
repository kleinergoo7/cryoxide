//! CryEngine level XML subset parser (legacy compatibility).
//!
//! Parses the three text descriptors shipped inside level
//! archives (`level.pak`): `levelinfo.xml` (level + missions),
//! `leveldata.xml` (terrain parameters + surface types with
//! vegetation groups), and `mission_*.xml` (mission header +
//! environment elements). Hand-written tag/attribute scanner in
//! the same bounded style as the `.mtl` parser; unknown elements
//! and attributes are preserved where captured below or ignored.
//! Binary level data (heightmap.dat, .bai navigation, brush
//! placements) is out of scope.

use std::collections::HashMap;
use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub struct LevelInfo {
    pub sandbox_version: String,
    pub name: String,
    pub heightmap_size: u32,
    pub missions: Vec<MissionRef>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissionRef {
    pub name: String,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VegetationGroupRef {
    pub id: u32,
    pub guid: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SurfaceType {
    pub name: String,
    pub detail_texture: String,
    pub detail_scale_x: f32,
    pub detail_scale_y: f32,
    pub detail_material: String,
    pub project_axis: String,
    pub vegetation_groups: Vec<VegetationGroupRef>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LevelDataInfo {
    pub creation_date: String,
    pub name: String,
    pub heightmap_size: u32,
    pub heightmap_unit_size: f32,
    pub heightmap_max_height: f32,
    pub water_level: f32,
    pub terrain_sector_size_m: u32,
    pub surface_types: Vec<SurfaceType>,
}

/// One child element of `<Environment>` with its attributes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnvironmentElement {
    pub tag: String,
    pub attrs: Vec<(String, String)>,
}

impl EnvironmentElement {
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct MissionInfo {
    pub name: String,
    pub description: String,
    pub cgf_count: Option<u32>,
    pub environment: Vec<EnvironmentElement>,
}

/// One placed mission entity from `mission_*.xml`
/// (`<Entity Name=... EntityClass=... Pos="x,y,z"
/// Rotate="qx,qy,qz,qw" Scale="..." ParentId="..." Archetype="Library.name">`).
///
/// Entities with an explicit `Pos` are emitted with that value exactly
/// as authored (source CryEngine space). For a parented entity CryEngine
/// may store `Pos` as a parent-local offset; existing values are
/// deliberately not re-composed, so every previously parsed entity keeps
/// its position. Entities without `Pos` (pure references inside archetype
/// bodies) are skipped unless their `ParentId` chain resolves, in which
/// case `pos` is the composed world-space translation.
#[derive(Debug, Clone, PartialEq)]
pub struct MissionEntity {
    pub name: String,
    pub class: String,
    pub entity_id: Option<u32>,
    pub guid: Option<String>,
    pub layer: Option<String>,
    pub pos: [f32; 3],
    /// CryEngine-space quaternion (x, y, z, w), if present.
    pub rot: Option<[f32; 4]>,
    pub scale: Option<[f32; 3]>,
    /// `"Library.name"` reference (e.g. `Props.domestic/...`).
    pub archetype: Option<String>,
    /// `<Properties .../>` attributes of this entity's block
    /// (entity-level overrides of its archetype): e.g.
    /// `object_Model` (154 in the island mission), `bPhysicalize`
    /// (141), `Mass`, `Density`. Empty when the entity is
    /// self-closing or has no Properties child.
    pub properties: Vec<(String, String)>,
}

impl MissionEntity {
    pub fn property(&self, name: &str) -> Option<&str> {
        self.properties.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }

    /// Entity-level model override (replaces the archetype model).
    pub fn model_override(&self) -> Option<&str> {
        self.property("object_Model").filter(|v| !v.is_empty())
    }

    /// Effective CGF model: entity override first, else the
    /// archetype-resolved model (caller supplies it).
    pub fn effective_model<'a>(&'a self, archetype_model: Option<&'a str>) -> Option<&'a str> {
        self.model_override().or(archetype_model)
    }

    /// `bPhysicalize="1"` (physics-enabled entity).
    pub fn physicalized(&self) -> bool {
        self.property("bPhysicalize") == Some("1")
    }
}

fn parse_f32_list(value: &str, n: usize) -> Option<Vec<f32>> {
    let out: Vec<f32> = value
        .split(',')
        .filter_map(|v| v.trim().parse::<f32>().ok())
        .collect();
    if out.len() == n && out.iter().all(|v| v.is_finite()) {
        Some(out)
    } else {
        None
    }
}

/// Affine transform in CryEngine space (column-vector convention,
/// `v' = lin * v + t`). `lin` folds rotation and scale together so
/// hierarchies compose exactly, including rotated non-uniform scale.
#[derive(Clone, Copy)]
struct Affine {
    lin: [[f32; 3]; 3],
    t: [f32; 3],
}

impl Affine {
    const IDENTITY: Affine = Affine {
        lin: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        t: [0.0; 3],
    };

    /// Local transform from the XML `Pos`/`Rotate`/`Scale` attributes
    /// (`Rotate` is a CryEngine `(qx, qy, qz, qw)` quaternion).
    fn from_trs(pos: [f32; 3], rot: Option<[f32; 4]>, scale: Option<[f32; 3]>) -> Self {
        let r = quat_matrix(rot.unwrap_or([0.0, 0.0, 0.0, 1.0]));
        let s = scale.unwrap_or([1.0; 3]);
        let mut lin = [[0.0f32; 3]; 3];
        for row in 0..3 {
            for col in 0..3 {
                lin[row][col] = r[row][col] * s[col];
            }
        }
        Affine { lin, t: pos }
    }

    /// `self ∘ local` (apply `local` first, then `self`).
    fn compose(&self, local: &Affine) -> Affine {
        let mut lin = [[0.0f32; 3]; 3];
        for row in 0..3 {
            for col in 0..3 {
                lin[row][col] = (0..3).map(|k| self.lin[row][k] * local.lin[k][col]).sum();
            }
        }
        let mut t = self.t;
        for row in 0..3 {
            t[row] += (0..3).map(|k| self.lin[row][k] * local.t[k]).sum::<f32>();
        }
        Affine { lin, t }
    }
}

/// Rotation matrix of a `(x, y, z, w)` quaternion, defensively
/// normalized (degenerate/non-finite quaternions fall back to identity).
fn quat_matrix(q: [f32; 4]) -> [[f32; 3]; 3] {
    let [x, y, z, w] = q;
    let n = x * x + y * y + z * z + w * w;
    if !(n > 0.0) || !n.is_finite() {
        return Affine::IDENTITY.lin;
    }
    let s = 2.0 / n;
    [
        [1.0 - s * (y * y + z * z), s * (x * y - z * w), s * (x * z + y * w)],
        [s * (x * y + z * w), 1.0 - s * (x * x + z * z), s * (y * z - x * w)],
        [s * (x * z - y * w), s * (y * z + x * w), 1.0 - s * (x * x + y * y)],
    ]
}

/// Entity gathered before parent resolution. `has_pos` records whether
/// the XML carried a valid `Pos` (kept verbatim) or the entity must
/// inherit from its `ParentId` chain.
struct UnresolvedEntity {
    entity: MissionEntity,
    parent_id: Option<u32>,
    has_pos: bool,
}

#[derive(Clone, Copy)]
enum Resolution {
    Unvisited,
    Visiting,
    Done(Option<Affine>),
}

/// World transform of `entities[index]`, composing `ParentId` ancestors
/// root-first. Returns `None` for a missing parent target or a cycle
/// (`Visiting` marks the current chain).
fn world_transform(
    index: usize,
    entities: &[UnresolvedEntity],
    by_id: &HashMap<u32, usize>,
    state: &mut [Resolution],
) -> Option<Affine> {
    match state[index] {
        Resolution::Done(world) => return world,
        Resolution::Visiting => return None,
        Resolution::Unvisited => {}
    }
    state[index] = Resolution::Visiting;
    let entity = &entities[index];
    let local = Affine::from_trs(entity.entity.pos, entity.entity.rot, entity.entity.scale);
    let world = match entity.parent_id {
        None => Some(local),
        Some(parent_id) => match by_id.get(&parent_id).copied() {
            Some(parent) if parent != index => {
                world_transform(parent, entities, by_id, state).map(|p| p.compose(&local))
            }
            // Missing parent target or self-parent: no world position.
            _ => None,
        },
    };
    state[index] = Resolution::Done(world);
    world
}

/// Parse all mission entities with a resolvable position from a mission
/// XML document: entities carrying a `Pos`, plus entities without `Pos`
/// whose `ParentId` chain resolves (their `pos` is the composed world
/// translation). Entities with neither, a missing parent target, or a
/// parent cycle are skipped. Attribute-level only; entity bodies
/// (properties, flow graph) are out of scope except `Properties`/
/// `Physics` attribute capture.
pub fn parse_mission_entities(text: &str) -> Result<Vec<MissionEntity>, LevelError> {
    let mut entities: Vec<UnresolvedEntity> = Vec::new();
    // Index of the most recently opened entity (Properties children
    // attach to it until its closing tag).
    let mut open_entity: Option<usize> = None;
    for (tag, attrs, closing, self_closing) in scan_tags(text) {
        if tag == "Entity" {
            if closing {
                open_entity = None;
                continue;
            }
            let pos_attr = attr(&attrs, "Pos");
            let pos = pos_attr.and_then(|v| parse_f32_list(v, 3));
            if pos_attr.is_some() && pos.is_none() {
                // Malformed Pos stays skipped, as before.
                open_entity = None;
                continue;
            }
            let parent_id = attr(&attrs, "ParentId").and_then(|v| v.trim().parse::<u32>().ok());
            if pos.is_none() && parent_id.is_none() {
                open_entity = None;
                continue;
            }
            let pos3 = pos.map(|v| [v[0], v[1], v[2]]);
            let has_pos = pos3.is_some();
            let opt = |name: &str| attr(&attrs, name).map(|s| s.to_string());
            entities.push(UnresolvedEntity {
                entity: MissionEntity {
                    name: opt("Name").unwrap_or_default(),
                    class: opt("EntityClass").unwrap_or_default(),
                    entity_id: opt("EntityId").and_then(|v| v.parse().ok()),
                    guid: opt("EntityGuid"),
                    layer: opt("Layer"),
                    pos: pos3.unwrap_or([0.0; 3]),
                    rot: attr(&attrs, "Rotate")
                        .and_then(|v| parse_f32_list(v, 4))
                        .map(|v| [v[0], v[1], v[2], v[3]]),
                    scale: attr(&attrs, "Scale")
                        .and_then(|v| parse_f32_list(v, 3))
                        .map(|v| [v[0], v[1], v[2]]),
                    archetype: opt("Archetype"),
                    properties: Vec::new(),
                },
                parent_id,
                has_pos,
            });
            open_entity = if self_closing { None } else { Some(entities.len() - 1) };
        } else if (tag == "Properties" || tag == "Physics") && !closing {
            // Entity-level overrides live in Properties (object_Model,
            // bPhysicalize sometimes) and Physics (bPhysicalize, Mass,
            // Density, bRigidBody) children of the entity block.
            if let Some(e) = open_entity.and_then(|i| entities.get_mut(i)) {
                e.entity.properties.extend(attrs);
            }
        }
    }

    // Resolve parent chains; parents may appear after their children in
    // document order. First occurrence of an EntityId wins.
    let mut by_id: HashMap<u32, usize> = HashMap::new();
    for (i, e) in entities.iter().enumerate() {
        if let Some(id) = e.entity.entity_id {
            by_id.entry(id).or_insert(i);
        }
    }
    let mut state = vec![Resolution::Unvisited; entities.len()];
    let world: Vec<Option<Affine>> = (0..entities.len())
        .map(|i| world_transform(i, &entities, &by_id, &mut state))
        .collect();

    let mut out = Vec::new();
    for (i, mut e) in entities.into_iter().enumerate() {
        let pos = if e.has_pos { Some(e.entity.pos) } else { world[i].map(|w| w.t) };
        if let Some(pos) = pos {
            e.entity.pos = pos;
            out.push(e.entity);
        }
    }
    Ok(out)
}

/// One archetype prototype (`Libs/EntityArchetypes/<Library>.xml`):
/// `EntityPrototype Name="..." Class="..."` with `object_Model`
/// (a CGF path) in its `Properties` child.
#[derive(Debug, Clone, PartialEq)]
pub struct ArchetypePrototype {
    pub library: String,
    pub name: String,
    pub class: String,
    pub model: Option<String>,
}

/// Parse one archetype library XML. `library` is the file stem
/// (e.g. `Props` for `Props.xml`); the root attribute is also read
/// but the stem is authoritative for resolution.
pub fn parse_archetype_library(
    text: &str,
    library: &str,
) -> Result<Vec<ArchetypePrototype>, LevelError> {
    let mut out = Vec::new();
    // (name, class, model) of the prototype being assembled.
    let mut current: Option<(String, String, Option<String>)> = None;
    for (tag, attrs, closing, self_closing) in scan_tags(text) {
        match tag.as_str() {
            "EntityPrototype" => {
                if closing {
                    if let Some((name, class, model)) = current.take() {
                        out.push(ArchetypePrototype { library: library.to_string(), name, class, model });
                    }
                } else {
                    let proto = (
                        attr(&attrs, "Name").unwrap_or_default().to_string(),
                        attr(&attrs, "Class").unwrap_or_default().to_string(),
                        None,
                    );
                    if self_closing {
                        out.push(ArchetypePrototype {
                            library: library.to_string(),
                            name: proto.0,
                            class: proto.1,
                            model: None,
                        });
                    } else {
                        current = Some(proto);
                    }
                }
            }
            "Properties" if !closing => {
                if let (Some(cur), Some(model)) = (&mut current, attr(&attrs, "object_Model")) {
                    cur.2 = Some(model.to_string());
                }
            }
            _ => {}
        }
    }
    Ok(out)
}

/// One FlowGraph node (`<Node Id="N" Class="..." pos="x,y,z">`).
#[derive(Debug, Clone, PartialEq)]
pub struct FlowNode {
    pub id: u32,
    pub class: String,
    pub name: Option<String>,
    pub pos: [f32; 3],
    /// Entity reference (e.g. `entity:MissionObjective` nodes carry
    /// `EntityGUID="{...}"`).
    pub entity_guid: Option<String>,
    /// `<Inputs attr="value" .../>` parameters of the node
    /// (e.g. `delay="7"` for Time:Delay, `gametoken_Token`/`Value`
    /// for Mission:SetGameToken), in document order.
    pub inputs: Vec<(String, String)>,
}

impl FlowNode {
    pub fn input(&self, name: &str) -> Option<&str> {
        self.inputs.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }
}

/// One spatial area entity (`AreaShape`/`AreaBox`/`AreaSphere`/
/// `AreaBezierVolume`) from the mission: ground polygon points are
/// entity-local (CryEngine space), `height` is the `<Area Height>`
/// cylinder height above the lowest point. `AreaTrigger` entities
/// themselves carry no geometry in the mission XML; 76 of 175 island
/// triggers share their name with a shape entity — those pairs are
/// what spatial containment can honestly use.
#[derive(Debug, Clone, PartialEq)]
pub struct MissionArea {
    pub name: String,
    pub guid: Option<String>,
    pub pos: [f32; 3],
    /// Entity rotation quaternion (x, y, z, w), CryEngine space.
    pub rot: Option<[f32; 4]>,
    pub points: Vec<[f32; 3]>,
    pub height: f32,
    /// Axis-aligned local box (AreaBox `BoxMin`/`BoxMax`), if present.
    pub bbox: Option<([f32; 3], [f32; 3])>,
}

/// Parse spatial area entities from a mission XML text.
pub fn parse_mission_areas(text: &str) -> Result<Vec<MissionArea>, LevelError> {
    let mut out = Vec::new();
    let mut current: Option<MissionArea> = None;
    // Depth of nested <Entity> elements inside the current shape entity
    // (AreaShape entities carry <Entities><Entity Id=..> references).
    let mut entity_depth = 0usize;
    for (tag, attrs, closing, self_closing) in scan_tags(text) {
        let attr = |name: &str| attrs.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str());
        match tag.as_str() {
            "Entity" if !closing => {
                if current.is_some() {
                    if !self_closing {
                        entity_depth += 1;
                    }
                } else {
                    let class = attr("EntityClass").unwrap_or("");
                    if ["AreaShape", "AreaBox", "AreaSphere", "AreaBezierVolume"].contains(&class) {
                        let pos = attr("Pos").and_then(|v| parse_f32_list(v, 3)).unwrap_or_default();
                        current = Some(MissionArea {
                            name: attr("Name").unwrap_or_default().to_string(),
                            guid: attr("EntityGuid").map(|s| s.to_string()),
                            pos: [pos[0], pos[1], pos[2]],
                            rot: attr("Rotate").and_then(|v| parse_f32_list(v, 4)).map(|v| [v[0], v[1], v[2], v[3]]),
                            points: Vec::new(),
                            height: 0.0,
                            bbox: None,
                        });
                        entity_depth = 1;
                        if self_closing {
                            out.push(current.take().unwrap());
                            entity_depth = 0;
                        }
                    }
                }
            }
            "Entity" if closing => {
                if current.is_some() {
                    entity_depth = entity_depth.saturating_sub(1);
                    if entity_depth == 0 {
                        out.push(current.take().unwrap());
                    }
                }
            }
            "Area" if !closing => {
                if let Some(area) = current.as_mut() {
                    if let Some(h) = attr("Height").and_then(|v| v.parse::<f32>().ok()) {
                        area.height = h;
                    }
                    let bmin = attr("BoxMin").and_then(|v| parse_f32_list(v, 3));
                    let bmax = attr("BoxMax").and_then(|v| parse_f32_list(v, 3));
                    if let (Some(a), Some(b)) = (bmin, bmax) {
                        area.bbox = Some(([a[0], a[1], a[2]], [b[0], b[1], b[2]]));
                    }
                }
            }
            "Point" if !closing => {
                if let Some(area) = current.as_mut() {
                    if let Some(p) = attr("Pos").and_then(|v| parse_f32_list(v, 3)) {
                        area.points.push([p[0], p[1], p[2]]);
                    }
                }
            }
            _ => {}
        }
    }
    Ok(out)
}

/// One FlowGraph edge (`<Edge nodeIn nodeOut portIn portOut>`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlowEdge {
    pub node_in: u32,
    pub node_out: u32,
    pub port_in: String,
    pub port_out: String,
    pub enabled: bool,
}

/// One mission FlowGraph (`<FlowGraph Group="..." enabled="1">`
/// with `Nodes`/`Edges` children). Serialized state: node/edge
/// ids and classes are plain values.
#[derive(Debug, Clone, PartialEq)]
pub struct FlowGraph {
    pub group: String,
    pub enabled: bool,
    pub multiplayer: Option<String>,
    pub nodes: Vec<FlowNode>,
    pub edges: Vec<FlowEdge>,
}

impl FlowGraph {
    /// Nodes whose class indicates a mission objective
    /// (`entity:MissionObjective`).
    pub fn objective_nodes(&self) -> impl Iterator<Item = &FlowNode> {
        self.nodes.iter().filter(|n| n.class == "entity:MissionObjective")
    }
}

/// Parse all FlowGraphs of a mission XML (island: 94 graphs,
/// 4,382 nodes, 4,497 edges).
pub fn parse_flow_graphs(text: &str) -> Result<Vec<FlowGraph>, LevelError> {
    let mut out = Vec::new();
    let mut current: Option<FlowGraph> = None;
    // Index into current graph's nodes of the node being parsed.
    let mut open_node: Option<usize> = None;
    for (tag, attrs, closing, self_closing) in scan_tags(text) {
        match tag.as_str() {
            "FlowGraph" => {
                if closing {
                    if let Some(g) = current.take() {
                        out.push(g);
                    }
                } else {
                    current = Some(FlowGraph {
                        group: attr(&attrs, "Group").unwrap_or_default().to_string(),
                        enabled: attr(&attrs, "enabled") == Some("1"),
                        multiplayer: attr(&attrs, "MultiPlayer").map(|s| s.to_string()),
                        nodes: Vec::new(),
                        edges: Vec::new(),
                    });
                }
            }
            "Inputs" if !closing => {
                if let (Some(g), Some(ni)) = (current.as_mut(), open_node) {
                    for (k, v) in attrs {
                        g.nodes[ni].inputs.push((k, v));
                    }
                }
            }
            "Node" if closing => {
                open_node = None;
            }
            "Node" if !closing => {
                let Some(g) = current.as_mut() else { continue };
                let Some(id) = attr(&attrs, "Id").and_then(|v| v.parse().ok()) else {
                    continue;
                };
                let pos = attr(&attrs, "pos")
                    .and_then(|v| parse_f32_list(v, 3))
                    .map(|v| [v[0], v[1], v[2]])
                    .unwrap_or([0.0; 3]);
                g.nodes.push(FlowNode {
                    id,
                    class: attr(&attrs, "Class").unwrap_or_default().to_string(),
                    name: attr(&attrs, "Name").map(|s| s.to_string()),
                    pos,
                    entity_guid: attr(&attrs, "EntityGUID").map(|s| s.to_string()),
                    inputs: Vec::new(),
                });
                open_node = if self_closing { None } else { Some(g.nodes.len() - 1) };
            }
            "Edge" if !closing => {
                let Some(g) = current.as_mut() else { continue };
                let (Some(node_in), Some(node_out)) = (
                    attr(&attrs, "nodeIn").and_then(|v| v.parse().ok()),
                    attr(&attrs, "nodeOut").and_then(|v| v.parse().ok()),
                ) else {
                    continue;
                };
                g.edges.push(FlowEdge {
                    node_in,
                    node_out,
                    port_in: attr(&attrs, "portIn").unwrap_or_default().to_string(),
                    port_out: attr(&attrs, "portOut").unwrap_or_default().to_string(),
                    enabled: attr(&attrs, "enabled") != Some("0"),
                });
            }
            _ => {}
        }
    }
    Ok(out)
}

/// One game token (`gametokens/*.xml`
/// `<GameToken Name Type Value Description>`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameToken {
    pub name: String,
    pub kind: String,
    pub value: String,
    pub description: Option<String>,
}

/// Parse game tokens from a `gametokens/*.xml` document
/// (island `levelgametokens.xml`: 66 tokens, 13 Bool / 53 Int).
pub fn parse_game_tokens(text: &str) -> Result<Vec<GameToken>, LevelError> {
    let mut out = Vec::new();
    for (tag, attrs, closing, _) in scan_tags(text) {
        if tag != "GameToken" || closing {
            continue;
        }
        let Some(name) = attr(&attrs, "Name") else { continue };
        out.push(GameToken {
            name: name.to_string(),
            kind: attr(&attrs, "Type").unwrap_or_default().to_string(),
            value: attr(&attrs, "Value").unwrap_or_default().to_string(),
            description: attr(&attrs, "Description").map(|s| s.to_string()),
        });
    }
    Ok(out)
}

/// Resolve `"Library.name"` against prototypes (library = text
/// before the first `.`, name = the rest). Returns the model path.
pub fn resolve_archetype<'a>(
    prototypes: &'a [ArchetypePrototype],
    archetype: &str,
) -> Option<&'a ArchetypePrototype> {
    let (library, name) = archetype.split_once('.')?;
    prototypes
        .iter()
        .find(|p| p.library == library && p.name == name)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LevelError {
    MissingElement(&'static str),
    Malformed(String),
}

impl fmt::Display for LevelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingElement(tag) => write!(f, "missing <{tag}> element"),
            Self::Malformed(m) => write!(f, "malformed level XML: {m}"),
        }
    }
}

impl std::error::Error for LevelError {}

/// Yield `(tag_name, attrs, is_closing, is_self_closing)` per tag.
fn scan_tags(text: &str) -> Vec<(String, Vec<(String, String)>, bool, bool)> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find('<') {
        let Some(close_rel) = rest[open..].find('>') else { break };
        let close = open + close_rel;
        let inner = rest[open + 1..close].trim();
        rest = &rest[close + 1..];
        if inner.starts_with('?') || inner.starts_with('!') {
            continue;
        }
        let (closing, body) = match inner.strip_prefix('/') {
            Some(b) => (true, b.trim()),
            None => (false, inner),
        };
        let self_closing = !closing && body.ends_with('/');
        let body = body.trim_end_matches('/');
        let mut parts = body.splitn(2, char::is_whitespace);
        let name = parts.next().unwrap_or("").to_string();
        if name.is_empty() {
            continue;
        }
        let attr_text = parts.next().unwrap_or("");
        out.push((name, parse_attrs(attr_text), closing, self_closing));
    }
    out
}

fn parse_attrs(tag: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let bytes = tag.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        while i < bytes.len() && !(bytes[i].is_ascii_alphabetic() || bytes[i] == b'_') {
            i += 1;
        }
        let name_start = i;
        while i < bytes.len()
            && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' || bytes[i] == b'-')
        {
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
        i += 1;
    }
    out
}

fn attr<'a>(attrs: &'a [(String, String)], name: &str) -> Option<&'a str> {
    attrs.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
}

fn parse_u32(value: &str, field: &str) -> Result<u32, LevelError> {
    value.trim().parse::<u32>().map_err(|_| LevelError::Malformed(format!("bad {field} {value:?}")))
}

fn parse_f32(value: &str, field: &str) -> Result<f32, LevelError> {
    let v: f32 = value
        .trim()
        .parse()
        .map_err(|_| LevelError::Malformed(format!("bad {field} {value:?}")))?;
    if !v.is_finite() {
        return Err(LevelError::Malformed(format!("non-finite {field}")));
    }
    Ok(v)
}

pub fn parse_level_info(text: &str) -> Result<LevelInfo, LevelError> {
    let mut info: Option<LevelInfo> = None;
    for (tag, attrs, closing, _) in scan_tags(text) {
        if closing {
            continue;
        }
        match tag.as_str() {
            "LevelInfo" => {
                info = Some(LevelInfo {
                    sandbox_version: attr(&attrs, "SandboxVersion").unwrap_or_default().to_string(),
                    name: attr(&attrs, "Name").unwrap_or_default().to_string(),
                    heightmap_size: match attr(&attrs, "HeightmapSize") {
                        Some(v) => parse_u32(v, "HeightmapSize")?,
                        None => 0,
                    },
                    missions: Vec::new(),
                });
            }
            "Mission" => {
                if let Some(info) = info.as_mut() {
                    info.missions.push(MissionRef {
                        name: attr(&attrs, "Name").unwrap_or_default().to_string(),
                        description: attr(&attrs, "Description")
                            .unwrap_or_default()
                            .to_string(),
                    });
                }
            }
            _ => {}
        }
    }
    info.ok_or(LevelError::MissingElement("LevelInfo"))
}

pub fn parse_level_data(text: &str) -> Result<LevelDataInfo, LevelError> {
    let mut data: Option<LevelDataInfo> = None;
    let mut current_surface: Option<SurfaceType> = None;
    for (tag, attrs, closing, self_closing) in scan_tags(text) {
        match (tag.as_str(), closing) {
            ("LevelInfo", false) => {
                data = Some(LevelDataInfo {
                    creation_date: attr(&attrs, "CreationDate").unwrap_or_default().to_string(),
                    name: attr(&attrs, "Name").unwrap_or_default().to_string(),
                    heightmap_size: match attr(&attrs, "HeightmapSize") {
                        Some(v) => parse_u32(v, "HeightmapSize")?,
                        None => 0,
                    },
                    heightmap_unit_size: match attr(&attrs, "HeightmapUnitSize") {
                        Some(v) => parse_f32(v, "HeightmapUnitSize")?,
                        None => 0.0,
                    },
                    heightmap_max_height: match attr(&attrs, "HeightmapMaxHeight") {
                        Some(v) => parse_f32(v, "HeightmapMaxHeight")?,
                        None => 0.0,
                    },
                    water_level: match attr(&attrs, "WaterLevel") {
                        Some(v) => parse_f32(v, "WaterLevel")?,
                        None => 0.0,
                    },
                    terrain_sector_size_m: match attr(&attrs, "TerrainSectorSizeInMeters") {
                        Some(v) => parse_u32(v, "TerrainSectorSizeInMeters")?,
                        None => 0,
                    },
                    surface_types: Vec::new(),
                });
            }
            ("SurfaceType", false) => {
                current_surface = Some(SurfaceType {
                    name: attr(&attrs, "Name").unwrap_or_default().to_string(),
                    detail_texture: attr(&attrs, "DetailTexture").unwrap_or_default().to_string(),
                    detail_scale_x: match attr(&attrs, "DetailScaleX") {
                        Some(v) => parse_f32(v, "DetailScaleX")?,
                        None => 0.0,
                    },
                    detail_scale_y: match attr(&attrs, "DetailScaleY") {
                        Some(v) => parse_f32(v, "DetailScaleY")?,
                        None => 0.0,
                    },
                    detail_material: attr(&attrs, "DetailMaterial").unwrap_or_default().to_string(),
                    project_axis: attr(&attrs, "ProjectAxis").unwrap_or_default().to_string(),
                    vegetation_groups: Vec::new(),
                });
                if self_closing {
                    if let (Some(d), Some(s)) = (data.as_mut(), current_surface.take()) {
                        d.surface_types.push(s);
                    }
                }
            }
            ("VegetationGroup", false) => {
                if let Some(surface) = current_surface.as_mut() {
                    surface.vegetation_groups.push(VegetationGroupRef {
                        id: match attr(&attrs, "Id") {
                            Some(v) => parse_u32(v, "VegetationGroup Id")?,
                            None => 0,
                        },
                        guid: attr(&attrs, "GUID").unwrap_or_default().to_string(),
                    });
                }
            }
            ("SurfaceType", true) => {
                if let (Some(d), Some(s)) = (data.as_mut(), current_surface.take()) {
                    d.surface_types.push(s);
                }
            }
            _ => {}
        }
    }
    data.ok_or(LevelError::MissingElement("LevelInfo"))
}

pub fn parse_mission(text: &str) -> Result<MissionInfo, LevelError> {
    let mut mission: Option<MissionInfo> = None;
    let mut in_environment = false;
    for (tag, attrs, closing, _) in scan_tags(text) {
        if tag == "Environment" {
            in_environment = !closing;
            continue;
        }
        if closing {
            continue;
        }
        if tag == "Mission" && mission.is_none() {
            mission = Some(MissionInfo {
                name: attr(&attrs, "Name").unwrap_or_default().to_string(),
                description: attr(&attrs, "Description").unwrap_or_default().to_string(),
                cgf_count: match attr(&attrs, "CGFCount") {
                    Some(v) => Some(parse_u32(v, "CGFCount")?),
                    None => None,
                },
                environment: Vec::new(),
            });
        } else if in_environment {
            if let Some(m) = mission.as_mut() {
                m.environment.push(EnvironmentElement { tag, attrs });
            }
        }
    }
    mission.ok_or(LevelError::MissingElement("Mission"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pak::PakArchive;

    const LEVELINFO: &str = "<LevelInfo SandboxVersion=\"1.1.1.5740\" Name=\"Game\\Levels\\island\" HeightmapSize=\"4096\">\n <Missions>\n  <Mission Name=\"Mission0\" Description=\"\"/>\n </Missions>\n</LevelInfo>\n";

    fn assert_pos_close(actual: [f32; 3], expected: [f32; 3]) {
        for (a, e) in actual.iter().zip(expected.iter()) {
            assert!((a - e).abs() <= 1e-4, "position {actual:?} != {expected:?}");
        }
    }

    #[test]
    fn synthetic_mission_areas_with_nested_entity_refs() {
        // Regression: nested <Entity Id=..> references inside an AreaShape
        // must not terminate the shape record early.
        let text = "<Entities>\
            <Entity Name=\"Zone\" Pos=\"100,200,10\" EntityClass=\"AreaShape\" EntityId=\"7\" EntityGuid=\"ABCD\">\
             <Area Id=\"0\" Height=\"5\"><Points>\
              <Point Pos=\"0,0,0\"/><Point Pos=\"10,0,0\"/><Point Pos=\"10,10,1\"/><Point Pos=\"0,10,0\"/>\
             </Points><Entities><Entity Id=\"2762\"/><Entity Id=\"2888\"/></Entities></Area></Entity>\
            <Entity Name=\"Boxy\" Pos=\"0,0,0\" EntityClass=\"AreaBox\" EntityId=\"8\">\
             <Area Id=\"-1\" BoxMin=\"-5,-15,0\" BoxMax=\"5,15,10\"></Area></Entity>\
            <Entity Name=\"Other\" Pos=\"0,0,0\" EntityClass=\"GeomEntity\" EntityId=\"9\"/>\
            </Entities>";
        let areas = parse_mission_areas(text).unwrap();
        assert_eq!(areas.len(), 2);
        assert_eq!(areas[0].name, "Zone");
        assert_eq!(areas[0].points.len(), 4);
        assert_eq!(areas[0].height, 5.0);
        assert_eq!(areas[0].guid.as_deref(), Some("ABCD"));
        assert_eq!(areas[1].bbox, Some(([-5.0, -15.0, 0.0], [5.0, 15.0, 10.0])));
    }

    #[test]
    fn synthetic_level_info() {
        let info = parse_level_info(LEVELINFO).unwrap();
        assert_eq!(info.sandbox_version, "1.1.1.5740");
        assert_eq!(info.name, "Game\\Levels\\island");
        assert_eq!(info.heightmap_size, 4096);
        assert_eq!(info.missions.len(), 1);
        assert_eq!(info.missions[0].name, "Mission0");
        assert_eq!(parse_level_info("<Other/>"), Err(LevelError::MissingElement("LevelInfo")));
        assert!(matches!(
            parse_level_info("<LevelInfo HeightmapSize=\"abc\"/>"),
            Err(LevelError::Malformed(_))
        ));
    }

    #[test]
    fn synthetic_level_data_surfaces() {
        let text = "<LevelData><LevelInfo CreationDate=\"10/18/07\" Name=\"test\" HeightmapSize=\"1024\" HeightmapUnitSize=\"2\" HeightmapMaxHeight=\"512.5\" WaterLevel=\"42\" TerrainSectorSizeInMeters=\"64\"/><SurfaceTypes><SurfaceType Name=\"grass\" DetailTexture=\"Game/Textures/Terrain/Detail/Default.dds\" DetailScaleX=\"0.5\" DetailScaleY=\"0.25\" DetailMaterial=\"Materials/terrain/grass\" ProjectAxis=\"2\"><VegetationGroup Id=\"7\" GUID=\"{ABC}\"/><VegetationGroup Id=\"9\" GUID=\"{DEF}\"/></SurfaceType><SurfaceType Name=\"rock\"/></SurfaceTypes></LevelData>";
        let d = parse_level_data(text).unwrap();
        assert_eq!(d.name, "test");
        assert_eq!(d.heightmap_size, 1024);
        assert_eq!(d.water_level, 42.0);
        assert_eq!(d.heightmap_max_height, 512.5);
        assert_eq!(d.terrain_sector_size_m, 64);
        assert_eq!(d.surface_types.len(), 2);
        assert_eq!(d.surface_types[0].name, "grass");
        assert_eq!(d.surface_types[0].vegetation_groups.len(), 2);
        assert_eq!(d.surface_types[0].vegetation_groups[0].guid, "{ABC}");
        assert!((d.surface_types[0].detail_scale_x - 0.5).abs() < 1e-7);
        assert!(d.surface_types[1].vegetation_groups.is_empty());
        assert_eq!(parse_level_data("<LevelData/>"), Err(LevelError::MissingElement("LevelInfo")));
    }

    #[test]
    fn synthetic_mission_environment() {
        let text = "<Mission Name=\"Mission0\" Description=\"\" CGFCount=\"12\"><Environment><Fog ViewDistance=\"11000\"/><Ocean Material=\"Materials/ocean/ocean_small_waves\"/></Environment></Mission>";
        let m = parse_mission(text).unwrap();
        assert_eq!(m.name, "Mission0");
        assert_eq!(m.cgf_count, Some(12));
        assert_eq!(m.environment.len(), 2);
        assert_eq!(m.environment[0].tag, "Fog");
        assert_eq!(m.environment[0].attr("ViewDistance"), Some("11000"));
        assert_eq!(parse_mission("<Other/>"), Err(LevelError::MissingElement("Mission")));
    }

    #[test]
    fn real_island_level_xml_differential() {
        let pak_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game/Levels/island/level.pak");
        let Ok(bytes) = std::fs::read(&pak_path) else {
            eprintln!("skipping real-file differential: {} absent", pak_path.display());
            return;
        };
        let pak = PakArchive::open(bytes).unwrap();
        let info_bytes = pak.extract("levelinfo.xml").unwrap();
        let info_text = String::from_utf8_lossy(&info_bytes);
        let info = parse_level_info(&info_text).unwrap();
        assert_eq!(info.name, "Game\\Levels\\island");
        assert_eq!(info.heightmap_size, 4096);
        assert_eq!(info.missions.len(), 1);
        assert_eq!(info.missions[0].name, "Mission0");

        let data_bytes = pak.extract("leveldata.xml").unwrap();
        let data_text = String::from_utf8_lossy(&data_bytes);
        let d = parse_level_data(&data_text).unwrap();
        assert_eq!(d.name, "island");
        assert_eq!(d.heightmap_size, 4096);
        assert_eq!(d.water_level, 100.0);
        assert_eq!(d.terrain_sector_size_m, 64);
        assert_eq!(d.surface_types.len(), 15);
        assert_eq!(d.surface_types[0].name, "plains_grass_green");
        assert_eq!(d.surface_types[0].vegetation_groups[0].id, 51);
        assert_eq!(
            d.surface_types[0].vegetation_groups[0].guid,
            "{E8ADD7A8-9EDC-4222-8CC9-2E06179BCDA2}"
        );
        let total_veg: usize = d.surface_types.iter().map(|s| s.vegetation_groups.len()).sum();
        assert_eq!(total_veg, 38);

        let mission_bytes = pak.extract("mission_mission0.xml").unwrap();
        let mission_text = String::from_utf8_lossy(&mission_bytes);
        let m = parse_mission(&mission_text).unwrap();
        assert_eq!(m.name, "Mission0");
        assert_eq!(m.cgf_count, Some(697));
        let tags: Vec<&str> = m.environment.iter().map(|e| e.tag.as_str()).collect();
        assert_eq!(
            tags,
            vec!["Fog", "Terrain", "EnvState", "SkyBox", "Ocean", "OceanAnimation", "IceScattering", "Moon", "Lighting"]
        );
        let fog = m.environment.iter().find(|e| e.tag == "Fog").unwrap();
        assert_eq!(fog.attr("ViewDistance"), Some("11000"));

        // Mission entities: 4,146 <Entity> tags. 3,653 carry both an
        // EntityId and a Pos; 4 more are parented (ParentId) with no Pos
        // and now inherit their parent's world position; the remaining
        // 489 have neither Pos nor ParentId and stay skipped.
        // 1,561 carry an Archetype reference.
        let ents = parse_mission_entities(&mission_text).unwrap();
        assert_eq!(ents.len(), 3657);
        assert_eq!(4146 - ents.len(), 489);
        assert_eq!(ents.iter().filter(|e| e.archetype.is_some()).count(), 1561);
        let first = &ents[0];
        assert_eq!(first.name, "forest_leaves28");
        assert_eq!(first.pos, [1396.1875, 2677.8438, 118.78519]);
        assert_eq!(first.class, "ParticleEffect");
        assert_eq!(first.entity_id, Some(2636));
        assert_eq!(first.guid.as_deref(), Some("4AFE9016C2831C00"));
        assert_eq!(first.layer.as_deref(), Some("particles"));
        assert_eq!(first.rot, Some([0.70710683, 0.70710677, 0.0, 0.0]));
        let arch = ents.iter().find(|e| e.name == "gas_station.oil_bottle_b3").unwrap();
        assert_eq!(arch.archetype.as_deref(), Some("Props.gas_station.oil_bottle_c"));
        assert_eq!(arch.pos, [1278.9744, 3307.3982, 117.55366]);
        assert_eq!(arch.class, "DestroyableObject");
        // Entity child blocks owned by kept entities (depth-aware oracle):
        // Properties ∪ Physics = 1,673 distinct entities (the parented
        // AnimObject adds one), 155 override object_Model, 130 are
        // bPhysicalize="1".
        assert_eq!(ents.iter().filter(|e| !e.properties.is_empty()).count(), 1673);
        assert_eq!(ents.iter().filter(|e| e.model_override().is_some()).count(), 155);
        assert_eq!(ents.iter().filter(|e| e.physicalized()).count(), 130);
        let over = ents.iter().find(|e| e.model_override().is_some()).unwrap();
        assert!(over.model_override().unwrap().ends_with(".cgf"), "{:?}", over.model_override());
        assert!(over.effective_model(None).is_some());
        // Archetype entities without an override use the archetype model.
        assert!(ents
            .iter()
            .filter(|e| e.archetype.is_some())
            .any(|e| e.model_override().is_none()));
        // Every parsed entity is inside the map extent.
        assert!(ents.iter().all(|e| e.pos.iter().all(|v| v.is_finite())));

        // Exact document coverage: the scanner sees every raw Entity tag
        // and the document is complete (ends with the Mission close tag).
        assert_eq!(mission_text.matches("<Entity ").count(), 4146);
        assert_eq!(
            scan_tags(&mission_text)
                .iter()
                .filter(|(tag, _, closing, _)| tag == "Entity" && !closing)
                .count(),
            4146
        );
        assert!(mission_text.trim_end().ends_with("</Mission>"));

        // Regression: parent resolution must not move any entity that
        // already authored a Pos -- every id-bearing Pos survives verbatim.
        let by_id: HashMap<u32, &MissionEntity> =
            ents.iter().filter_map(|e| e.entity_id.map(|id| (id, e))).collect();
        let mut authored = 0usize;
        for (tag, attrs, closing, _) in scan_tags(&mission_text) {
            if tag != "Entity" || closing {
                continue;
            }
            let (Some(id), Some(pos)) = (
                attr(&attrs, "EntityId").and_then(|v| v.parse::<u32>().ok()),
                attr(&attrs, "Pos").and_then(|v| parse_f32_list(v, 3)),
            ) else {
                continue;
            };
            let e = by_id.get(&id).unwrap_or_else(|| panic!("entity {id} with Pos was dropped"));
            assert_eq!(e.pos, [pos[0], pos[1], pos[2]], "{} moved", e.name);
            authored += 1;
        }
        assert_eq!(authored, 3653);

        // The 4 previously skipped parented entities now inherit their
        // parent's world position (all four parents are roots, so this
        // equals the parent's authored Pos).
        for (name, expected) in [
            ("cine_3_aztec_head", [1547.347, 2385.876, 108.49]),
            ("cine_6_jester_grabbed_aniObj", [1329.83, 3506.26, 162.07001]),
            ("cine_3_aztec_cables", [1547.347, 2385.876, 108.49]),
            ("cine_1_player_ScoutHit_shakeCam", [1277.2441, 1856.3673, 314.38989]),
        ] {
            let e = ents.iter().find(|e| e.name == name).unwrap_or_else(|| panic!("{name} missing"));
            assert_pos_close(e.pos, expected);
        }

        // Archetype library + resolution (GameData.pak Props.xml).
        let game_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game");
        let Ok(gd) = PakArchive::open_file(&game_dir.join("GameData.pak")) else {
            eprintln!("skipping archetype differential: GameData.pak absent");
            return;
        };
        let props = gd.extract("Libs/EntityArchetypes/Props.xml").unwrap();
        let props_text = String::from_utf8_lossy(&props);
        let protos = parse_archetype_library(&props_text, "Props").unwrap();
        assert_eq!(protos.iter().filter(|p| p.model.is_some()).count(), 791);
        let resolved = resolve_archetype(&protos, "Props.domestic/kitchen/crockery.bowl_small").unwrap();
        assert_eq!(resolved.model.as_deref(), Some("objects/library/props/household/kitchen/basin_small.cgf"));
        assert_eq!(resolved.class, "BasicEntity");

        // FlowGraphs: 94 graphs, 4,382 nodes, 4,497 edges; all nodes are
        // inside graphs; first graph is 6 nodes / 5 edges in group Tutorial.
        let graphs = parse_flow_graphs(&mission_text).unwrap();
        assert_eq!(graphs.len(), 94);
        let total_nodes: usize = graphs.iter().map(|g| g.nodes.len()).sum();
        let total_edges: usize = graphs.iter().map(|g| g.edges.len()).sum();
        assert_eq!(total_nodes, 4382);
        assert_eq!(total_edges, 4497);
        assert_eq!(graphs[0].nodes.len(), 6);
        assert_eq!(graphs[0].edges.len(), 5);
        assert_eq!(graphs[0].group, "Tutorial");
        assert!(graphs[0].enabled);
        assert_eq!(graphs[0].multiplayer.as_deref(), Some("ServerOnly"));
        assert_eq!(graphs[0].nodes[0].id, 2042);
        assert_eq!(graphs[0].nodes[0].class, "Time:Delay");
        assert_eq!(graphs[0].nodes[0].pos, [-270.0, 10.0, 0.0]);
        assert_eq!(graphs[0].edges[0], FlowEdge { node_in: 2437, node_out: 2042, port_in: "Show".into(), port_out: "out".into(), enabled: true });
        assert_eq!(graphs.iter().filter(|g| g.group == "Tutorial").count(), 30);
        // Objectives: 23 MissionObjective nodes over 11 distinct GUIDs.
        let objectives: Vec<&FlowNode> = graphs.iter().flat_map(|g| g.objective_nodes()).collect();
        assert_eq!(objectives.len(), 23);
        let guids: std::collections::BTreeSet<&str> =
            objectives.iter().filter_map(|n| n.entity_guid.as_deref()).collect();
        assert_eq!(guids.len(), 11);
        // Game tokens: 66 tokens, 13 Bool.
        let tokens_bytes = pak.extract("gametokens/levelgametokens.xml").unwrap();
        let tokens = parse_game_tokens(&String::from_utf8_lossy(&tokens_bytes)).unwrap();
        assert_eq!(tokens.len(), 66);
        assert_eq!(tokens.iter().filter(|t| t.kind == "Bool").count(), 13);
        assert_eq!(tokens[0].name, "AB0.Player_InSide");
        assert_eq!(tokens[0].kind, "Bool");
        assert_eq!(tokens[0].value, "true");
    }

    #[test]
    fn synthetic_flow_graphs_and_tokens() {
        let xml = r#"<Mission>
 <FlowGraphs>
  <FlowGraph Description="" Group="G1" enabled="1" MultiPlayer="ServerOnly">
   <Nodes>
    <Node Id="10" Class="Time:Delay" pos="-1,2,3" flags="0"/>
    <Node Id="11" Class="entity:MissionObjective" pos="0,0,0" EntityGUID="{ABC}"/>
    <Node Id="12" Name="note" Class="_comment" pos="0,0,0"/>
    <Node Class="no:id"/>
   </Nodes>
   <Edges>
    <Edge nodeIn="11" nodeOut="10" portIn="Show" portOut="out" enabled="1"/>
    <Edge nodeIn="12" nodeOut="11" portIn="a" portOut="b" enabled="0"/>
    <Edge portIn="x"/>
   </Edges>
  </FlowGraph>
  <FlowGraph Group="G2" enabled="0">
   <Nodes><Node Id="1" Class="Logic:Any" pos="0,0,0"/></Nodes>
   <Edges/>
  </FlowGraph>
 </FlowGraphs>
 <GameTokens>
  <GameToken Name="A.B" Type="Bool" Value="true" Description="d"/>
  <GameToken Name="C.D" Type="Int" Value="7"/>
 </GameTokens>
</Mission>"#;
        let graphs = parse_flow_graphs(xml).unwrap();
        assert_eq!(graphs.len(), 2);
        assert_eq!(graphs[0].nodes.len(), 3, "node without Id is skipped");
        assert_eq!(graphs[0].edges.len(), 2, "edge without ids is skipped");
        assert_eq!(graphs[0].nodes[0].pos, [-1.0, 2.0, 3.0]);
        assert_eq!(graphs[0].objective_nodes().count(), 1);
        assert_eq!(graphs[0].objective_nodes().next().unwrap().entity_guid.as_deref(), Some("{ABC}"));
        assert_eq!(graphs[0].edges[1].enabled, false);
        assert!(!graphs[1].enabled);
        assert_eq!(graphs[1].group, "G2");
        let tokens = parse_game_tokens(xml).unwrap();
        assert_eq!(tokens.len(), 2);
        assert_eq!(tokens[0].description.as_deref(), Some("d"));
        assert_eq!(tokens[1].kind, "Int");
        // Empty documents parse to empty vectors.
        assert!(parse_flow_graphs("").unwrap().is_empty());
        assert!(parse_game_tokens("<X/>").unwrap().is_empty());
    }

    #[test]
    fn synthetic_mission_entities_and_archetypes() {
        let mission = r#"<Mission Name="M" CGFCount="1">
 <Entities>
  <Entity Name="a" EntityClass="BasicEntity" EntityId="7" EntityGuid="ABC" Layer="L1"
    Archetype="Props.domestic/kitchen/crockery.bowl_small"
    Pos="1,2,3" Rotate="0,0,0,1" Scale="2,2,2" />
  <Entity Name="b" EntityClass="TagPoint" Pos="4.5,-5,6.25" />
  <Entity Name="c" EntityClass="TagPoint" Pos="1,1,1">
   <Properties object_Model="objects/x.cgf" bPhysicalize="1" Mass="10"/>
  </Entity>
  <Entity Id="9" />
 </Entities>
</Mission>"#;
        let ents = parse_mission_entities(mission).unwrap();
        assert_eq!(ents.len(), 3, "entity without Pos is skipped");
        assert_eq!(ents[0].name, "a");
        assert_eq!(ents[0].entity_id, Some(7));
        assert_eq!(ents[0].pos, [1.0, 2.0, 3.0]);
        assert_eq!(ents[0].rot, Some([0.0, 0.0, 0.0, 1.0]));
        assert_eq!(ents[0].scale, Some([2.0, 2.0, 2.0]));
        assert_eq!(ents[0].class, "BasicEntity");
        assert_eq!(ents[1].pos, [4.5, -5.0, 6.25]);
        assert_eq!(ents[1].rot, None);
        assert_eq!(ents[1].archetype, None);
        assert!(ents[1].properties.is_empty(), "self-closing entity has no Properties");
        // Child <Properties> attach to their enclosing entity.
        assert_eq!(ents[2].property("Mass"), Some("10"));
        assert_eq!(ents[2].model_override(), Some("objects/x.cgf"));
        assert!(ents[2].physicalized());
        assert_eq!(ents[2].effective_model(Some("archetype.cgf")), Some("objects/x.cgf"));
        assert_eq!(ents[1].effective_model(Some("archetype.cgf")), Some("archetype.cgf"));
        assert_eq!(ents[1].effective_model(None), None);
        // Malformed Pos (wrong arity) is skipped, not an error.
        let bad = r#"<Entities><Entity Name="c" Pos="1,2"/></Entities>"#;
        assert!(parse_mission_entities(bad).unwrap().is_empty());
        // ... even when it has a resolvable parent: a malformed authored
        // Pos is never silently replaced by inheritance.
        let bad_parented =
            r#"<Entities><Entity Name="p" EntityId="1" Pos="0,0,0"/><Entity Name="c" Pos="1,2" ParentId="1"/></Entities>"#;
        let ents = parse_mission_entities(bad_parented).unwrap();
        assert_eq!(ents.len(), 1);
        assert_eq!(ents[0].name, "p");

        let lib = r#"<EntityPrototypeLibrary Name="Props">
 <EntityPrototype Name="x.y" Id="{G}" Class="BasicEntity">
  <Properties object_Model="objects/x.cgf" bPickable="1"/>
 </EntityPrototype>
 <EntityPrototype Name="z" Id="{H}" Class="TagPoint">
  <Properties/>
 </EntityPrototype>
</EntityPrototypeLibrary>"#;
        let protos = parse_archetype_library(lib, "Props").unwrap();
        assert_eq!(protos.len(), 2);
        assert_eq!(protos[0].model.as_deref(), Some("objects/x.cgf"));
        assert_eq!(protos[1].model, None);
        assert_eq!(resolve_archetype(&protos, "Props.x.y").unwrap().class, "BasicEntity");
        assert!(resolve_archetype(&protos, "Props.missing").is_none());
        assert!(resolve_archetype(&protos, "None.x.y").is_none());
        assert!(resolve_archetype(&protos, "nodot").is_none());
    }

    #[test]
    fn synthetic_parent_transform_resolution() {
        // root: 90° about Z, uniform scale 2 at (10,0,0).
        // mid: authored local (5,0,0) under root => world (10,10,0).
        // child/grandchild: no Pos => inherit mid's world (10,10,0).
        // forward_child: parent is declared later in document order.
        // orphan/rootless/cycles/unresolvable chain are skipped.
        let xml = r#"<Mission>
 <Entities>
  <Entity Name="root" EntityId="1" Pos="10,0,0" Rotate="0,0,0.70710678,0.70710678" Scale="2,2,2"/>
  <Entity Name="mid" EntityId="2" ParentId="1" Pos="5,0,0"/>
  <Entity Name="child" EntityId="3" ParentId="2"/>
  <Entity Name="grandchild" EntityId="4" ParentId="3">
   <Properties object_Model="objects/child.cgf"/>
  </Entity>
  <Entity Name="forward_child" EntityId="31" ParentId="30"/>
  <Entity Name="forward_parent" EntityId="30" Pos="1,2,3"/>
  <Entity Name="orphan" EntityId="10" ParentId="999"/>
  <Entity Name="rootless" EntityId="11"/>
  <Entity Name="cyclic_a" EntityId="20" ParentId="21"/>
  <Entity Name="cyclic_b" EntityId="21" ParentId="20"/>
  <Entity Name="self_parent" EntityId="22" ParentId="22"/>
  <Entity Name="unresolvable_child" EntityId="41" ParentId="40"/>
  <Entity Name="no_pos_parent" EntityId="40"/>
 </Entities>
</Mission>"#;
        let ents = parse_mission_entities(xml).unwrap();
        let names: Vec<&str> = ents.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(
            names,
            vec!["root", "mid", "child", "grandchild", "forward_child", "forward_parent"]
        );
        let get = |n: &str| ents.iter().find(|e| e.name == n).unwrap();
        // Authored positions are kept verbatim, never re-composed.
        assert_pos_close(get("root").pos, [10.0, 0.0, 0.0]);
        assert_pos_close(get("mid").pos, [5.0, 0.0, 0.0]);
        // Inherited positions compose the whole chain.
        assert_pos_close(get("child").pos, [10.0, 10.0, 0.0]);
        assert_pos_close(get("grandchild").pos, [10.0, 10.0, 0.0]);
        assert_pos_close(get("forward_child").pos, [1.0, 2.0, 3.0]);
        // Properties of an entity resolved through its parent still attach.
        assert_eq!(get("grandchild").property("object_Model"), Some("objects/child.cgf"));
        assert!(get("grandchild").rot.is_none());
    }
}
