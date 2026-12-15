//! Deterministic FlowGraph executor for a documented node subset.
//!
//! Supported classes (the mission's scripting primitives used by
//! objectives): `Time:Delay`/`Time:RandomDelay` (schedules its output `delay` ticks
//! later), `Logic:Any` (fires on any input), `Logic:Once` (fires once),
//! `Logic:All` (fires when every declared input port was received), `Mission:SetGameToken`
//! (`gametoken_Token` := `Value`) and `Mission:CheckGameToken`
//! (emits `True`/`False` by comparing the token to `CheckValue`).
//! Every other class is a no-op sink (documented; the graph still
//! parses). Execution is a deterministic event queue ordered by
//! `(due_tick, sequence)` with a bounded number of events per step.
//!
//! Entity references: `Entity:EntityId` / `Entity:EntityPos` resolve
//! their string input against an optional [`EntityWorld`] built from the
//! mission entity list (numeric id first, then exact name); unresolved
//! references pass through unchanged. Positions stay in source
//! (CryEngine Z-up) space. `entity:AreaTrigger` nodes resolve to
//! mission entities by `EntityGUID_64`; where a same-named
//! `AreaShape`/`AreaBox` entity exists (76 of 175 island triggers), a
//! spatial tracker drives Enter/Leave from the player position with
//! the parsed polygon/box geometry. Triggers without a same-named
//! shape remain behavioral (entry inputs) — their geometry is not in
//! the mission XML.

use crate::level::{FlowGraph, MissionArea};
use crate::math::Vec3;
use std::collections::BTreeMap;

/// Rotate `v` by quaternion `(x, y, z, w)` (CryEngine space).
fn quat_rotate(q: [f32; 4], v: Vec3) -> Vec3 {
    let (x, y, z, w) = (q[0], q[1], q[2], q[3]);
    let uv = Vec3::new(x, y, z);
    let uuv = uv.cross(v);
    let uvu = uv.cross(uuv);
    v + uuv * (2.0 * w) + uvu * 2.0
}

/// Spatial containment for one mission area (CE coordinates):
/// the query point is rotated into the area's local frame, then tested
/// against the ground polygon (ray casting on x/y) and the height band
/// `[min_z, min_z + height]` (or the point-z range when height is 0).
/// `AreaBox` entities test their local box instead. Provisional height
/// semantics are documented; ground outlines are exact from the XML.
pub fn area_contains(area: &MissionArea, point_ce: Vec3) -> bool {
    let q = area.rot.unwrap_or([0.0, 0.0, 0.0, 1.0]);
    let inv = [-q[0], -q[1], -q[2], q[3]];
    let rel = point_ce - Vec3::new(area.pos[0], area.pos[1], area.pos[2]);
    let local = quat_rotate(inv, rel);
    if let Some((mn, mx)) = area.bbox {
        return local.x >= mn[0] && local.x <= mx[0]
            && local.y >= mn[1] && local.y <= mx[1]
            && local.z >= mn[2] && local.z <= mx[2];
    }
    if area.points.len() < 3 {
        return false;
    }
    let (mut inside, mut j) = (false, area.points.len() - 1);
    for i in 0..area.points.len() {
        let (xi, yi) = (area.points[i][0], area.points[i][1]);
        let (xj, yj) = (area.points[j][0], area.points[j][1]);
        if (yi > local.y) != (yj > local.y)
            && local.x < (xj - xi) * (local.y - yi) / (yj - yi) + xi
        {
            inside = !inside;
        }
        j = i;
    }
    if !inside {
        return false;
    }
    let min_z = area.points.iter().map(|p| p[2]).fold(f32::INFINITY, f32::min);
    let max_z = if area.height > 0.0 {
        min_z + area.height
    } else {
        area.points.iter().map(|p| p[2]).fold(f32::NEG_INFINITY, f32::max)
    };
    local.z >= min_z && local.z <= max_z
}

/// One scriptable entity from the mission, as referenced by FlowGraph
/// entity nodes (mission `<Entity Name=... EntityId=... Pos=...>`).
#[derive(Debug, Clone, PartialEq)]
pub struct FlowEntity {
    pub id: u64,
    pub name: String,
    /// World position in the source (CryEngine Z-up) space, unscaled.
    pub position: Vec3,
    /// 64-bit entity GUID as stored on the mission entity
    /// (`EntityGuid`, undashed uppercase hex), if present.
    pub guid: Option<String>,
}

/// Convert a dashed `EntityGUID="{........-....-....-....-............}"`
/// node attribute to the 64-bit form stored on mission entities
/// (`EntityGuid` / node `EntityGUID_64`): hex fields 3+2+1 concatenated.
/// Verified on real island nodes, e.g.
/// `{8B4ECFDC-8714-46E7-...}` → `46E787148B4ECFDC`.
pub fn guid64_from_dashed(dashed: &str) -> String {
    let hex: String = dashed.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    let upper = hex.to_ascii_uppercase();
    if upper.len() >= 16 {
        let (f1, rest) = upper.split_at(8);
        let (f2, f3) = rest.split_at(4);
        let (f3, _) = f3.split_at(4);
        format!("{f3}{f2}{f1}")
    } else {
        upper
    }
}

/// Resolves FlowGraph entity references to mission entities.
///
/// A reference is looked up by numeric id first, then by exact entity
/// name. Graph values are strings, so this is the bridge between
/// `Entity:EntityId`/`Entity:EntityPos` and the live mission entity
/// list. Unresolved references fall back to the raw value (the old
/// behavior), never to a guess.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EntityWorld {
    entities: Vec<FlowEntity>,
}

impl EntityWorld {
    pub fn new(entities: Vec<FlowEntity>) -> Self {
        Self { entities }
    }

    pub fn entities(&self) -> &[FlowEntity] {
        &self.entities
    }

    pub fn is_empty(&self) -> bool {
        self.entities.is_empty()
    }

    /// Resolve `reference` (numeric id or exact name).
    pub fn resolve(&self, reference: &str) -> Option<&FlowEntity> {
        if reference.is_empty() {
            return None;
        }
        if let Ok(id) = reference.parse::<u64>() {
            if let Some(e) = self.entities.iter().find(|e| e.id == id) {
                return Some(e);
            }
        }
        self.entities.iter().find(|e| e.name == reference)
    }

    /// Resolve a dashed node `EntityGUID` (or an undashed guid) to the
    /// mission entity carrying that GUID.
    pub fn resolve_guid(&self, dashed_or_guid: &str) -> Option<&FlowEntity> {
        let want = guid64_from_dashed(dashed_or_guid);
        self.entities
            .iter()
            .find(|e| e.guid.as_deref() == Some(want.as_str()))
    }

    /// Resolve a graph node's `EntityGUID` to its mission entity (the
    /// linkage `entity:AreaTrigger` and `entity:MissionObjective` use).
    pub fn resolve_node(&self, node: &crate::level::FlowNode) -> Option<&FlowEntity> {
        node.entity_guid.as_deref().and_then(|g| self.resolve_guid(g))
    }
}

/// One executed signal (for tests/telemetry/HUD).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlowEvent {
    pub tick: u64,
    pub node: u32,
    pub port: String,
    /// Data carried by value-producing nodes (`Entity:EntityId` -> Id,
    /// `Entity:EntityPos` -> pos); `None` for pure control signals.
    pub value: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Pending {
    due_tick: u64,
    seq: u64,
    node: u32,
    port: String,
    /// false = activate the node's input; true = emit the node's
    /// output port (delayed Time:Delay output).
    is_emit: bool,
    /// Data carried with the signal (value-producing nodes).
    value: Option<String>,
}

/// Deterministic runtime state: game tokens + the scheduled event
/// queue. Serializable by construction (plain values).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FlowGraphRuntime {
    tokens: BTreeMap<String, String>,
    pending: Vec<Pending>,
    seq: u64,
    tick: u64,
    /// Per-AreaTrigger enabled flag (default enabled).
    area_enabled: BTreeMap<u32, bool>,
    /// Values delivered by edges, keyed by (node, input port); read by
    /// value nodes (Math A/B, Entity inputs) before static Inputs.
    inbox: BTreeMap<(u32, String), String>,
    /// Caller-seeded values readable by value nodes
    /// (`(node, port) -> value`), e.g. entity positions for
    /// `Entity:EntityPos`. Values do not propagate along edges
    /// (edges carry signals only) — documented limitation.
    port_values: BTreeMap<(u32, String), String>,
    /// Events emitted during the last `step` (bounded by MAX_EVENTS).
    events: Vec<FlowEvent>,
    /// Mission entities referenced by entity nodes (empty = raw values).
    entity_world: EntityWorld,
    /// Spatial areas (AreaShape/Box entities) by trigger-shared name.
    areas: Vec<MissionArea>,
    /// Last-known inside state per area name (spatial triggers).
    area_inside: BTreeMap<String, bool>,
    /// Logic:Once nodes that already fired.
    once_fired: std::collections::BTreeSet<u32>,
    /// Logic:All nodes and the input ports received so far.
    all_seen: BTreeMap<u32, std::collections::BTreeSet<String>>,
    /// Logic:Gate closed state (initial value from Inputs Closed).
    gate_closed: BTreeMap<u32, bool>,
    /// Math:SetNumber stored values.
    numbers: BTreeMap<u32, f32>,
    /// Deterministic SplitMix64 state for Time:RandomDelay (fixed
    /// seed: identical activation sequences produce identical delays).
    rng_state: u64,
    /// Logic:AND/OR/XOR last emitted result (absent = unknown,
    /// SDK m_bResult initial 2 forces the first output).
    logic_result: BTreeMap<u32, bool>,
    /// Logic:OnChange previous input value (default false).
    onchange_prev: BTreeMap<u32, bool>,
    /// Math:Counter internal counters.
    counters: BTreeMap<u32, i64>,
    /// Logic:RandomTrigger already-triggered output ports per node.
    random_triggered: BTreeMap<u32, std::collections::BTreeSet<String>>,
}

/// Hard bound on events processed per `step` (loop protection).
pub const MAX_EVENTS_PER_STEP: usize = 10_000;

impl FlowGraphRuntime {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn tick(&self) -> u64 {
        self.tick
    }

    pub fn tokens(&self) -> &BTreeMap<String, String> {
        &self.tokens
    }

    /// Stored `Math:SetNumber` value for a node.
    pub fn number(&self, node: u32) -> Option<f32> {
        self.numbers.get(&node).copied()
    }

    pub fn token(&self, name: &str) -> Option<&str> {
        self.tokens.get(name).map(|s| s.as_str())
    }

    pub fn set_token(&mut self, name: &str, value: &str) {
        self.tokens.insert(name.to_string(), value.to_string());
    }

    /// Seed initial tokens (later seeds overwrite earlier ones).
    pub fn seed_tokens<'a>(&mut self, tokens: impl IntoIterator<Item = (&'a str, &'a str)>) {
        for (k, v) in tokens {
            self.tokens.insert(k.to_string(), v.to_string());
        }
    }

    /// Events emitted by the most recent `step`.
    pub fn events(&self) -> &[FlowEvent] {
        &self.events
    }

    /// Number of scheduled (not yet due) events.
    pub fn pending_len(&self) -> usize {
        self.pending.len()
    }

    /// Seed a value readable by a value node's port
    /// (e.g. `(pos_node, "pos", "100,200,300")`).
    pub fn set_port_value(&mut self, node: u32, port: &str, value: &str) {
        self.port_values.insert((node, port.to_string()), value.to_string());
    }

    pub fn port_value(&self, node: u32, port: &str) -> Option<&str> {
        self.port_values.get(&(node, port.to_string())).map(|s| s.as_str())
    }

    /// Next deterministic SplitMix64 draw (shared stream for the
    /// random nodes; fixed seed 0 so replays are identical).
    fn next_random(&mut self) -> u64 {
        self.rng_state = self.rng_state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.rng_state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Float port read (SDK GetPortFloat): edge-delivered value,
    /// then caller-seeded port value, then static Inputs, else 0.
    fn read_float(&self, n: &crate::level::FlowNode, node: u32, port: &str) -> f32 {
        self.inbox
            .get(&(node, port.to_string()))
            .map(|s| s.as_str())
            .or_else(|| self.port_values.get(&(node, port.to_string())).map(|s| s.as_str()))
            .or_else(|| n.input(port))
            .and_then(|v| v.parse::<f32>().ok())
            .unwrap_or(0.0)
    }

    /// Bool port read (SDK GetPortBool): "1"/"true" are true.
    fn read_bool(&self, n: &crate::level::FlowNode, node: u32, port: &str) -> bool {
        let raw = self
            .inbox
            .get(&(node, port.to_string()))
            .map(|s| s.as_str())
            .or_else(|| self.port_values.get(&(node, port.to_string())).map(|s| s.as_str()))
            .or_else(|| n.input(port));
        matches!(raw, Some("1") | Some("true") | Some("True") | Some("TRUE"))
    }

    /// Install the mission entity world used by entity value nodes.
    pub fn set_entity_world(&mut self, world: EntityWorld) {
        self.entity_world = world;
    }

    pub fn entity_world(&self) -> &EntityWorld {
        &self.entity_world
    }

    /// Install spatial areas (mission AreaShape/AreaBox entities).
    pub fn set_areas(&mut self, areas: Vec<MissionArea>) {
        self.areas = areas;
        self.area_inside.clear();
    }

    pub fn areas(&self) -> &[MissionArea] {
        &self.areas
    }

    /// Spatial area triggers: compare the player's CE-space position
    /// against every installed area; on transitions, trigger the
    /// `entity:AreaTrigger` nodes of `graph` whose resolved entity name
    /// equals the area name ("Trigger" on enter, "Leave" on leave).
    /// Triggers without a same-named area stay behavioral.
    pub fn update_spatial_areas(&mut self, graph: &FlowGraph, player_ce: Vec3) {
        if self.areas.is_empty() {
            return;
        }
        let mut transitions: Vec<(String, bool)> = Vec::new();
        for area in &self.areas {
            let inside = area_contains(area, player_ce);
            let prev = self.area_inside.get(&area.name).copied().unwrap_or(false);
            if inside != prev {
                self.area_inside.insert(area.name.clone(), inside);
                transitions.push((area.name.clone(), inside));
            }
        }
        for (name, entered) in transitions {
            let port = if entered { "Trigger" } else { "Leave" };
            let node_ids: Vec<u32> = graph
                .nodes
                .iter()
                .filter(|n| n.class == "entity:AreaTrigger")
                .filter(|n| self.entity_world.resolve_node(n).is_some_and(|e| e.name == name))
                .map(|n| n.id)
                .collect();
            for id in node_ids {
                self.trigger(id, port);
            }
        }
    }

    /// Activate a node's input port now (tick 0 of the queue).
    pub fn trigger(&mut self, node: u32, port: &str) {
        self.pending.push(Pending {
            due_tick: self.tick,
            seq: self.seq,
            node,
            port: port.to_string(),
            is_emit: false,
            value: None,
        });
        self.seq += 1;
    }

    /// Advance one tick: process all events due now in
    /// `(due_tick, seq)` order, applying node behavior and
    /// propagating along edges. Returns the emitted events.
    pub fn step(&mut self, graph: &FlowGraph) -> Vec<FlowEvent> {
        self.events.clear();
        let mut processed = 0usize;
        loop {
            // Earliest due event (stable: seq breaks ties).
            let next = self
                .pending
                .iter()
                .enumerate()
                .filter(|(_, p)| p.due_tick <= self.tick)
                .min_by_key(|(_, p)| (p.due_tick, p.seq))
                .map(|(i, _)| i);
            let Some(i) = next else { break };
            if processed >= MAX_EVENTS_PER_STEP {
                break;
            }
            processed += 1;
            let ev = self.pending.remove(i);
            if ev.is_emit {
                self.emit_value(graph, ev.node, &ev.port, ev.value);
            } else {
                self.dispatch_value(graph, ev.node, &ev.port, ev.value);
            }
        }
        self.tick += 1;
        self.events.clone()
    }

    fn emit(&mut self, graph: &FlowGraph, node: u32, port: &str) {
        self.emit_value(graph, node, port, None);
    }

    fn emit_value(&mut self, graph: &FlowGraph, node: u32, port: &str, value: Option<String>) {
        self.events.push(FlowEvent {
            tick: self.tick,
            node,
            port: port.to_string(),
            value: value.clone(),
        });
        // Propagate along matching edges (exact port match).
        for e in graph.edges.iter().filter(|e| e.node_out == node && e.enabled && e.port_out == port) {
            self.pending.push(Pending {
                due_tick: self.tick,
                seq: self.seq,
                node: e.node_in,
                port: e.port_in.clone(),
                is_emit: false,
                value: value.clone(),
            });
            self.seq += 1;
        }
    }

    /// Dispatch an activation, storing any delivered value in the
    /// per-port inbox first (value nodes read it from there).
    fn dispatch_value(&mut self, graph: &FlowGraph, node: u32, in_port: &str, value: Option<String>) {
        if let Some(v) = value {
            self.inbox.insert((node, in_port.to_string()), v);
        }
        let Some(n) = graph.nodes.iter().find(|n| n.id == node) else { return };
        match n.class.as_str() {
            "Logic:Any" => self.emit(graph, node, "out"),
            // Fires "out" only on the first activation.
            "Logic:Once" => {
                if self.once_fired.insert(node) {
                    self.emit(graph, node, "out");
                }
            }
            // Fires "out" once every declared input port has been
            // received at least once, then resets for the next cycle.
            // Declared ports = static Inputs keys plus edge targets.
            "Logic:All" => {
                let mut expected: std::collections::BTreeSet<String> =
                    n.inputs.iter().map(|(k, _)| k.clone()).collect();
                for e in &graph.edges {
                    if e.node_in == node {
                        expected.insert(e.port_in.clone());
                    }
                }
                let seen = self.all_seen.entry(node).or_default();
                if in_port != "out" {
                    seen.insert(in_port.to_string());
                }
                if !expected.is_empty() && expected.is_subset(seen) {
                    seen.clear();
                    self.emit(graph, node, "out");
                }
            }
            "Time:Delay" => {
                let delay: u64 = n.input("delay").and_then(|v| v.parse().ok()).unwrap_or(0);
                let due = self.tick + delay;
                // Schedule the node's output emission `delay` ticks
                // later (an emit event, not a re-activation).
                self.pending.push(Pending {
                    due_tick: due,
                    seq: self.seq,
                    node,
                    port: "out".to_string(),
                    is_emit: true,
                    value: None,
                });
                self.seq += 1;
            }
            // Random delay: schedule "Out" after a delay drawn uniformly
            // from [MinDelay, MaxDelay] ticks with a deterministic
            // SplitMix64 stream (seeded fixed), so replays stay identical.
            "Time:RandomDelay" => {
                let min: u64 = n.input("MinDelay").and_then(|v| v.parse().ok()).unwrap_or(0);
                let max: u64 = n.input("MaxDelay").and_then(|v| v.parse().ok()).unwrap_or(min);
                let (lo, hi) = (min.min(max), min.max(max));
                let z = self.next_random();
                let delay = lo + z % (hi - lo + 1);
                self.pending.push(Pending {
                    due_tick: self.tick + delay,
                    seq: self.seq,
                    node,
                    port: "Out".to_string(),
                    is_emit: true,
                    value: None,
                });
                self.seq += 1;
            }
            "Mission:SetGameToken" => {
                if let (Some(name), Some(value)) = (n.input("gametoken_Token"), n.input("Value")) {
                    self.tokens.insert(name.to_string(), value.to_string());
                }
                self.emit(graph, node, "out");
            }
            "Mission:CheckGameToken" => {
                let matched = match (n.input("gametoken_Token"), n.input("CheckValue")) {
                    (Some(name), Some(expect)) => {
                        self.tokens.get(name).map(|v| v == expect).unwrap_or(false)
                    }
                    _ => false,
                };
                self.emit(graph, node, if matched { "True" } else { "False" });
            }
            // Spatial area trigger: modeled behaviorally, not
            // spatially (area geometry + player position are not
            // wired). Entry inputs emit "Enter"; "Disable" emits
            // "Leave" and gates entry until "Enable". Observed ports
            // from the island mission: entry inputs Trigger/in/in1/
            // in2/A, outputs Enter (276 edges) / Leave (43).
            "entity:AreaTrigger" => match in_port {
                "Enable" => {
                    self.area_enabled.insert(node, true);
                }
                "Disable" => {
                    self.area_enabled.insert(node, false);
                    self.emit(graph, node, "Leave");
                }
                "Trigger" | "in" | "in1" | "in2" | "A" => {
                    if self.area_enabled.get(&node).copied().unwrap_or(true) {
                        self.emit(graph, node, "Enter");
                    }
                }
                // Spatial exit (update_spatial_areas): emit Leave.
                "Leave" => {
                    self.emit(graph, node, "Leave");
                }
                _ => {}
            },
            // Numeric comparison over the node's static A/B inputs
            // (edges into A/B are signals, not values — documented
            // limitation). Emits lowercase "true"/"false" (the port
            // names on the real Math:Less -> SetGameToken edge).
            // Gate: Open/Close set the state (initial from Inputs
            // Closed, default open); any other input passes to "Out"
            // while open. Ports measured on the island mission:
            // In/Open/Close -> Out (31/31/31 -> 32 edges).
            "Logic:Gate" => {
                let closed = *self.gate_closed.entry(node).or_insert_with(|| {
                    n.input("Closed").map(|v| v != "0").unwrap_or(false)
                });
                match in_port {
                    "Open" => {
                        self.gate_closed.insert(node, false);
                    }
                    "Close" => {
                        self.gate_closed.insert(node, true);
                    }
                    _ => {
                        if !closed {
                            self.emit(graph, node, "Out");
                        }
                    }
                }
            }
            // SetNumber: store the numeric value from the "in" port
            // (edge value, seeded value, or static Inputs) and emit it
            // on "out". Values do not propagate along edges
            // (documented limitation), but the stored number is
            // readable via `number()`.
            "Math:SetNumber" => {
                let v = self
                    .inbox
                    .get(&(node, "in".to_string()))
                    .map(|s| s.as_str())
                    .or_else(|| self.port_values.get(&(node, "in".to_string())).map(|s| s.as_str()))
                    .or_else(|| n.input("in"))
                    .and_then(|s| s.parse::<f32>().ok())
                    .unwrap_or(0.0);
                self.numbers.insert(node, v);
                self.emit_value(graph, node, "out", Some(format!("{v}")));
            }
            "Math:Less" | "Math:Greater" | "Math:Equal" => {
                let read = |rt: &Self, k: &str| -> f32 {
                    rt.inbox
                        .get(&(node, k.to_string()))
                        .map(|s| s.as_str())
                        .or_else(|| rt.port_values.get(&(node, k.to_string())).map(|s| s.as_str()))
                        .or_else(|| n.input(k))
                        .and_then(|v| v.parse::<f32>().ok())
                        .unwrap_or(0.0)
                };
                let a = read(self, "A");
                let b = read(self, "B");
                // SDK: Equal is fabs(a-b) < 0.00001f; all three emit
                // the true/false edge port first, then the bool
                // "out" value port (1/0).
                let r = match n.class.as_str() {
                    "Math:Less" => a < b,
                    "Math:Greater" => a > b,
                    _ => (a - b).abs() < 0.00001f32,
                };
                self.emit(graph, node, if r { "true" } else { "false" });
                self.emit_value(graph, node, "out", Some(if r { "1".into() } else { "0".into() }));
            }
            // Entity value nodes: resolve the reference against the
            // mission entity world when one is installed, else emit the
            // caller-seeded value at the node's own port, else the
            // static Inputs value.
            "Entity:EntityId" => {
                let raw = self.inbox.get(&(node, "entityId".to_string())).cloned()
                    .or_else(|| self.port_values.get(&(node, "entityId".to_string())).cloned())
                    .or_else(|| n.input("entityId").map(|s| s.to_string()))
                    .unwrap_or_default();
                let v = match self.entity_world.resolve(&raw) {
                    Some(e) => e.id.to_string(),
                    None => raw,
                };
                self.emit_value(graph, node, "Id", Some(v));
            }
            "Entity:EntityPos" => {
                let raw = self.inbox.get(&(node, "pos".to_string())).cloned()
                    .or_else(|| self.port_values.get(&(node, "pos".to_string())).cloned())
                    .or_else(|| n.input("pos").map(|s| s.to_string()))
                    .unwrap_or_default();
                let v = match self.entity_world.resolve(&raw) {
                    Some(e) => format!("{},{},{}", e.position.x, e.position.y, e.position.z),
                    None => raw,
                };
                self.emit_value(graph, node, "pos", Some(v));
            }
            // SDK FlowLogicNodes CLogicNode: on activation compute
            // A op B; emit "out" value + true/false edge only when
            // the result changed (m_bResult init 2 forces first).
            "Logic:AND" | "Logic:OR" | "Logic:XOR" => {
                let a = self.read_bool(n, node, "A");
                let b = self.read_bool(n, node, "B");
                let r = match n.class.as_str() {
                    "Logic:AND" => a && b,
                    "Logic:OR" => a || b,
                    _ => a ^ b,
                };
                if self.logic_result.get(&node).copied() != Some(r) {
                    self.logic_result.insert(node, r);
                    self.emit_value(graph, node, "out", Some(if r { "1".into() } else { "0".into() }));
                    self.emit(graph, node, if r { "true" } else { "false" });
                }
            }
            "Logic:NOT" => {
                let r = !self.read_bool(n, node, "in");
                self.emit_value(graph, node, "out", Some(if r { "1".into() } else { "0".into() }));
            }
            "Logic:OnChange" => {
                let a = self.read_bool(n, node, "in");
                let prev = self.onchange_prev.get(&node).copied().unwrap_or(false);
                if a != prev {
                    self.onchange_prev.insert(node, a);
                    self.emit_value(graph, node, "out", Some(if a { "1".into() } else { "0".into() }));
                }
            }
            // SDK CFlowNode_Blocker: passes [In] to [Out] unless
            // [Block] is true.
            "Logic:Blocker" => {
                if in_port == "In" && !self.read_bool(n, node, "Block") {
                    let v = self.inbox.get(&(node, "In".to_string())).cloned();
                    self.emit_value(graph, node, "Out", v);
                }
            }
            // SDK FlowMathNodes binary ops on A/B float ports.
            "Math:Add" | "Math:Sub" | "Math:Mul" | "Math:Div" | "Math:Remainder" => {
                let a = self.read_float(n, node, "A");
                let b = self.read_float(n, node, "B");
                let out = match n.class.as_str() {
                    "Math:Add" => format!("{}", a + b),
                    "Math:Sub" => format!("{}", a - b),
                    "Math:Mul" => format!("{}", a * b),
                    // SDK Div: iszero(b) (exact 0.0) -> 0.
                    "Math:Div" => format!("{}", if b == 0.0 { 0.0 } else { a / b }),
                    _ => {
                        // Remainder: int(a) % int(b), ib==0 -> 0.
                        let (ia, ib) = (a as i64, b as i64);
                        format!("{}", if ib == 0 { 0 } else { ia % ib })
                    }
                };
                self.emit_value(graph, node, "out", Some(out));
            }
            "Math:Reciprocal" => {
                let a = self.read_float(n, node, "A");
                let out = if a.abs() > 0.0001f32 { 1.0 / a } else { 0.0 };
                self.emit_value(graph, node, "out", Some(format!("{out}")));
            }
            "Math:Sqrt" => {
                let a = self.read_float(n, node, "A");
                self.emit_value(graph, node, "out", Some(format!("{}", a.sqrt())));
            }
            "Math:Abs" => {
                let a = self.read_float(n, node, "A");
                self.emit_value(graph, node, "out", Some(format!("{}", a.abs())));
            }
            "Math:Power" => {
                let a = self.read_float(n, node, "base");
                let b = self.read_float(n, node, "power");
                self.emit_value(graph, node, "out", Some(format!("{}", a.powf(b))));
            }
            "Math:Clamp" => {
                let v = self.read_float(n, node, "in");
                let lo = self.read_float(n, node, "min");
                let hi = self.read_float(n, node, "max");
                let out = if v < lo { lo } else if v > hi { hi } else { v };
                self.emit_value(graph, node, "out", Some(format!("{out}")));
            }
            "Math:Select2" => {
                let idx = self.read_float(n, node, "in") as i64;
                self.emit(graph, node, if idx % 2 == 0 { "one" } else { "two" });
            }
            "Math:ToBoolean" => match in_port {
                "true" => self.emit_value(graph, node, "out", Some("1".into())),
                "false" => self.emit_value(graph, node, "out", Some("0".into())),
                _ => {}
            },
            "Math:FromBoolean" => {
                let b = self.read_bool(n, node, "Value");
                self.emit(graph, node, if b { "True" } else { "False" });
            }
            // SDK CFlowNode_Counter: in++, reset->0, wrap at max;
            // emit count only when it changed.
            "Math:Counter" => {
                let max = self.read_float(n, node, "max") as i64;
                let prev = self.counters.get(&node).copied().unwrap_or(0);
                let mut cur = prev;
                if in_port == "in" {
                    cur += 1;
                }
                if in_port == "reset" {
                    cur = 0;
                }
                if max > 0 && cur >= max {
                    cur = 0;
                }
                if cur != prev {
                    self.counters.insert(node, cur);
                    self.emit_value(graph, node, "count", Some(format!("{cur}")));
                }
            }
            // SDK CFlowNode_RandomSelect: clamp outMin/outMax to
            // 0..6 (swap if inverted), pick n in range, shuffle the
            // connected outputs and emit the first n. Our RNG is
            // the deterministic SplitMix stream (SDK uses the
            // unseeded global RNG — sequence differs by design for
            // replay determinism).
            "Logic:RandomSelect" => {
                if in_port == "In" {
                    let mut lo = self.read_float(n, node, "outMin") as i64;
                    let mut hi = self.read_float(n, node, "outMax") as i64;
                    lo = lo.clamp(0, 6);
                    hi = hi.clamp(0, 6);
                    if hi < lo {
                        std::mem::swap(&mut lo, &mut hi);
                    }
                    let mut outs: Vec<String> = (1..=6)
                        .map(|i| format!("Out{i}"))
                        .filter(|p| graph.edges.iter().any(|e| e.node_out == node && &e.port_out == p && e.enabled))
                        .collect();
                    let range = (hi - lo + 1) as u64;
                    let mut count = lo as usize + (self.next_random() % range.max(1)) as usize;
                    count = count.min(outs.len());
                    for i in 0..count {
                        let j = (self.next_random() % outs.len() as u64) as usize;
                        outs.swap(i, j);
                    }
                    let v = self.inbox.get(&(node, "In".to_string())).cloned();
                    for p in outs.iter().take(count) {
                        self.emit_value(graph, node, p, v.clone());
                    }
                }
            }
            // SDK CFlowNode_RandomTrigger: each In picks one random
            // not-yet-triggered connected output; Done when all fired.
            "Logic:RandomTrigger" => {
                if in_port == "Reset" {
                    self.random_triggered.remove(&node);
                }
                if in_port == "In" {
                    let connected: Vec<String> = (1..=8)
                        .map(|i| format!("Out{i}"))
                        .filter(|p| graph.edges.iter().any(|e| e.node_out == node && &e.port_out == p && e.enabled))
                        .collect();
                    let already: std::collections::BTreeSet<String> = self
                        .random_triggered
                        .get(&node)
                        .cloned()
                        .unwrap_or_default();
                    let candidates: Vec<String> =
                        connected.iter().filter(|p| !already.contains(*p)).cloned().collect();
                    let mut pick: Option<String> = None;
                    let mut all_done = false;
                    if !candidates.is_empty() {
                        let idx = (self.next_random() % candidates.len() as u64) as usize;
                        pick = Some(candidates[idx].clone());
                        let done = self.random_triggered.entry(node).or_default();
                        done.insert(candidates[idx].clone());
                        all_done = connected.iter().all(|p| done.contains(p));
                    }
                    if let Some(pick) = pick {
                        let v = self.inbox.get(&(node, "In".to_string())).cloned();
                        self.emit_value(graph, node, &pick, v);
                        if all_done {
                            self.emit(graph, node, "Done");
                        }
                    }
                }
            }
            _ => {} // unsupported class: no-op sink (documented)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::parse_flow_graphs;

    const CHAIN: &str = r#"<FlowGraph Group="T" enabled="1">
 <Nodes>
  <Node Id="1" Class="Time:Delay" pos="0,0,0"><Inputs delay="3"/></Node>
  <Node Id="2" Class="Mission:SetGameToken" pos="0,0,0"><Inputs gametoken_Token="L.T" Value="1"/></Node>
  <Node Id="3" Class="Mission:CheckGameToken" pos="0,0,0"><Inputs gametoken_Token="L.T" CheckValue="1"/></Node>
  <Node Id="4" Class="Logic:Any" pos="0,0,0"><Inputs/></Node>
  <Node Id="5" Class="Mission:SetGameToken" pos="0,0,0"><Inputs gametoken_Token="L.T" Value="2"/></Node>
 </Nodes>
 <Edges>
  <Edge nodeIn="2" nodeOut="1" portIn="Trigger" portOut="out" enabled="1"/>
  <Edge nodeIn="3" nodeOut="2" portIn="Trigger" portOut="out" enabled="1"/>
  <Edge nodeIn="4" nodeOut="3" portIn="in1" portOut="True" enabled="1"/>
  <Edge nodeIn="5" nodeOut="3" portIn="in1" portOut="False" enabled="1"/>
 </Edges>
</FlowGraph>"#;

    #[test]
    fn delay_then_set_then_check_true_path() {
        let graphs = parse_flow_graphs(CHAIN).unwrap();
        let g = &graphs[0];
        let mut rt = FlowGraphRuntime::new();
        rt.set_token("L.T", "0");
        rt.trigger(1, "Trigger");
        // t=0: trigger consumed, delay(3) scheduled at t=3.
        let ev = rt.step(g);
        assert!(ev.is_empty(), "{ev:?}");
        assert_eq!(rt.pending_len(), 1);
        rt.step(g);
        rt.step(g);
        assert_eq!(rt.token("L.T"), Some("0"), "not yet");
        // t=3: delay fires -> SetGameToken -> CheckGameToken (True) -> Logic:Any.
        let ev = rt.step(g);
        assert_eq!(rt.token("L.T"), Some("1"));
        let ports: Vec<(u32, &str)> = ev.iter().map(|e| (e.node, e.port.as_str())).collect();
        assert_eq!(ports, vec![(1, "out"), (2, "out"), (3, "True"), (4, "out")]);
        assert!(rt.pending_len() == 0);
    }

    #[test]
    fn check_false_path_sets_token() {
        let graphs = parse_flow_graphs(CHAIN).unwrap();
        let g = &graphs[0];
        let mut rt = FlowGraphRuntime::new();
        rt.set_token("L.T", "9"); // mismatch -> False path -> node5 sets 2
        rt.trigger(3, "Trigger");
        let ev = rt.step(g);
        let ports: Vec<(u32, &str)> = ev.iter().map(|e| (e.node, e.port.as_str())).collect();
        assert_eq!(ports, vec![(3, "False"), (5, "out")]);
        assert_eq!(rt.token("L.T"), Some("2"));
    }

    #[test]
    fn area_trigger_model_enter_leave_gating() {
        let graphs = parse_flow_graphs(r#"<FlowGraph Group="A" enabled="1">
 <Nodes>
  <Node Id="1" Class="entity:AreaTrigger" pos="0,0,0"/>
  <Node Id="2" Class="Logic:Any" pos="0,0,0"/>
  <Node Id="3" Class="Logic:Any" pos="0,0,0"/>
 </Nodes>
 <Edges>
  <Edge nodeIn="2" nodeOut="1" portIn="in1" portOut="Enter" enabled="1"/>
  <Edge nodeIn="3" nodeOut="1" portIn="in1" portOut="Leave" enabled="1"/>
 </Edges>
</FlowGraph>"#).unwrap();
        let g = &graphs[0];
        let mut rt = FlowGraphRuntime::new();
        rt.trigger(1, "Trigger");
        let ev = rt.step(g);
        let ports: Vec<(u32, &str)> = ev.iter().map(|e| (e.node, e.port.as_str())).collect();
        assert_eq!(ports, vec![(1, "Enter"), (2, "out")]);
        // Disable: emits Leave and gates further entries.
        rt.trigger(1, "Disable");
        let ev = rt.step(g);
        let ports: Vec<(u32, &str)> = ev.iter().map(|e| (e.node, e.port.as_str())).collect();
        assert_eq!(ports, vec![(1, "Leave"), (3, "out")]);
        rt.trigger(1, "in1");
        assert!(rt.step(g).is_empty(), "gated while disabled");
        // Enable restores entry.
        rt.trigger(1, "Enable");
        rt.step(g);
        rt.trigger(1, "in2");
        let ev = rt.step(g);
        assert_eq!(ev.first().map(|e| (e.node, e.port.as_str())), Some((1, "Enter")));
    }

    #[test]
    fn real_mission_edges_execute() {
        use crate::pak::PakArchive;
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game");
        let Ok(pak) = PakArchive::open_file(&base.join("Levels/island/level.pak")) else {
            eprintln!("skipping: island level.pak absent");
            return;
        };
        let mission = pak.extract("mission_mission0.xml").unwrap();
        let graphs = parse_flow_graphs(&String::from_utf8_lossy(&mission)).unwrap();
        // Execute real edges of supported classes feeding a SetGameToken
        // node: AreaTrigger Enter/Leave and Time:Delay out. Each case:
        // trigger the source, step, assert the token was written.
        let mut enter = 0usize;
        let mut leave = 0usize;
        let mut delay = 0usize;
        let mut math = 0usize;
        for g in &graphs {
            for edge in &g.edges {
                let Some(dst) = g.nodes.iter().find(|n| n.id == edge.node_in) else { continue };
                if dst.class != "Mission:SetGameToken" {
                    continue;
                }
                let (Some(tok), Some(value)) = (dst.input("gametoken_Token"), dst.input("Value")) else {
                    continue;
                };
                let Some(src) = g.nodes.iter().find(|n| n.id == edge.node_out) else { continue };
                let mut strict_token = true;
                let mut math_emitted: Option<&str> = None;
                let (trigger_port, steps, fires) = match (src.class.as_str(), edge.port_out.as_str()) {
                    ("entity:AreaTrigger", "Enter") => ("Trigger", 1u64, true),
                    ("entity:AreaTrigger", "Leave") => ("Disable", 1, true),
                    ("Time:Delay", "out") => {
                        ("Trigger", src.input("delay").and_then(|v| v.parse().ok()).unwrap_or(0) + 2, true)
                    }
                    (c @ ("Math:Less" | "Math:Greater" | "Math:Equal"), "true" | "false") => {
                        // A/B are connected at runtime; inject deterministic
                        // values (0, 1) through the seeded port-value table
                        // and derive the expected branch from them.
                        let (a, b) = (0.0f32, 1.0f32);
                        let r = match c {
                            "Math:Less" => a < b,
                            "Math:Greater" => a > b,
                            _ => (a - b).abs() < f32::EPSILON,
                        };
                        let emitted = if r { "true" } else { "false" };
                        let fires = edge.port_out == emitted;
                        // Other edges from the same Math node may also reach the
                        // Set node; assert the node's own emitted branch instead.
                        strict_token = false;
                        math_emitted = Some(emitted);
                        ("in1", 1, fires)
                    }
                    _ => continue,
                };
                let mut rt = FlowGraphRuntime::new();
                if src.class.starts_with("Math:") {
                    rt.set_port_value(src.id, "A", "0");
                    rt.set_port_value(src.id, "B", "1");
                }
                rt.trigger(src.id, trigger_port);
                for _ in 0..steps {
                    rt.step(g);
                }
                if strict_token {
                    assert_eq!(
                        rt.token(tok),
                        Some(value),
                        "{} edge {:?}/{:?} into set {}",
                        src.class, edge.port_out, edge.port_in, dst.id
                    );
                } else {
                    let want = math_emitted.expect("math emitted port");
                    let other = if want == "true" { "false" } else { "true" };
                    let own: Vec<&str> = rt
                        .events()
                        .iter()
                        .filter(|e| e.node == src.id)
                        .map(|e| e.port.as_str())
                        .collect();
                    assert!(own.contains(&want), "{} expected {want}, got {own:?}", src.class);
                    assert!(!own.contains(&other), "{} emitted {other} too: {own:?}", src.class);
                    if fires {
                        assert_eq!(rt.token(tok), Some(value), "{} fired edge but token not set", src.class);
                    }
                }
                match src.class.as_str() {
                    "entity:AreaTrigger" if edge.port_out == "Enter" => enter += 1,
                    "entity:AreaTrigger" => leave += 1,
                    "Time:Delay" => delay += 1,
                    _ => math += 1,
                }
            }
        }
        assert!(enter >= 5, "AreaTrigger Enter->Set edges executed: {enter}");
        assert!(leave >= 5, "AreaTrigger Leave->Set edges executed: {leave}");
        assert!(delay >= 1, "Time:Delay out->Set edges executed: {delay}");
        assert!(math >= 2, "Math true/false->Set edges executed: {math}");
    }

    #[test]
    fn value_nodes_math_and_entity() {
        let graphs = parse_flow_graphs(r#"<FlowGraph Group="V" enabled="1">
 <Nodes>
  <Node Id="1" Class="Math:Less" pos="0,0,0"><Inputs A="2" B="1"/></Node>
  <Node Id="2" Class="Math:Less" pos="0,0,0"><Inputs A="1" B="2"/></Node>
  <Node Id="3" Class="Math:Equal" pos="0,0,0"><Inputs A="0.5" B="0.5"/></Node>
  <Node Id="4" Class="Math:Greater" pos="0,0,0"><Inputs A="3" B="4"/></Node>
  <Node Id="5" Class="Entity:EntityId" pos="0,0,0"><Inputs entityId="42"/></Node>
  <Node Id="6" Class="Entity:EntityPos" pos="0,0,0"><Inputs pos="1,2,3"/></Node>
  <Node Id="7" Class="Mission:SetGameToken" pos="0,0,0"><Inputs gametoken_Token="T" Value="hit"/></Node>
 </Nodes>
 <Edges>
  <Edge nodeIn="7" nodeOut="1" portIn="Trigger" portOut="false" enabled="1"/>
 </Edges>
</FlowGraph>"#).unwrap();
        let g = &graphs[0];
        let run = |rt: &mut FlowGraphRuntime, id: u32| {
            rt.trigger(id, "in1");
            rt.step(g)
        };
        let mut rt = FlowGraphRuntime::new();
        // 2 < 1 -> false -> the false edge fires the Set node.
        let ev = run(&mut rt, 1);
        // SDK order: true/false edge first, then the bool "out" value.
        assert_eq!(ev.iter().map(|e| (e.node, e.port.as_str())).collect::<Vec<_>>(), vec![(1, "false"), (1, "out"), (7, "out")]);
        assert_eq!(rt.token("T"), Some("hit"));
        // 1 < 2 -> true (no edge on true).
        let ev = run(&mut rt, 2);
        assert_eq!(ev.iter().map(|e| (e.node, e.port.as_str())).collect::<Vec<_>>(), vec![(2, "true"), (2, "out")]);
        // Equal -> true; Greater(3 > 4) -> false.
        assert_eq!(run(&mut rt, 3)[0].port, "true");
        assert_eq!(run(&mut rt, 4)[0].port, "false");
        // Entity value nodes carry values (static inputs and seeded).
        let ev = run(&mut rt, 5);
        assert_eq!((ev[0].port.as_str(), ev[0].value.as_deref()), ("Id", Some("42")));
        rt.set_port_value(6, "pos", "9,8,7");
        let ev = run(&mut rt, 6);
        assert_eq!((ev[0].port.as_str(), ev[0].value.as_deref()), ("pos", Some("9,8,7")));
        assert_eq!(rt.port_value(6, "pos"), Some("9,8,7"));
        assert_eq!(rt.port_value(6, "nope"), None);
    }

    #[test]
    /// SDK FlowLogicNodes/FlowMathNodes semantics (file:line
    /// citations in each arm): change-only logic outputs, math
    /// zero-guards, counter wrap, blocker/onchange state.
    #[test]
    fn sdk_logic_and_math_nodes() {
        let graphs = parse_flow_graphs(r#"<FlowGraph Group="S" enabled="1">
 <Nodes>
  <Node Id="1" Class="Logic:AND" pos="0,0,0"><Inputs A="1" B="0"/></Node>
  <Node Id="2" Class="Logic:NOT" pos="0,0,0"><Inputs in="0"/></Node>
  <Node Id="3" Class="Logic:OnChange" pos="0,0,0"><Inputs in="0"/></Node>
  <Node Id="4" Class="Math:Add" pos="0,0,0"><Inputs A="2" B="3"/></Node>
  <Node Id="5" Class="Math:Div" pos="0,0,0"><Inputs A="1" B="0"/></Node>
  <Node Id="6" Class="Math:Remainder" pos="0,0,0"><Inputs A="17" B="5"/></Node>
  <Node Id="7" Class="Math:Clamp" pos="0,0,0"><Inputs in="15" min="0" max="10"/></Node>
  <Node Id="8" Class="Math:Select2" pos="0,0,0"><Inputs in="3"/></Node>
  <Node Id="9" Class="Math:Counter" pos="0,0,0"><Inputs max="2"/></Node>
  <Node Id="10" Class="Math:Reciprocal" pos="0,0,0"><Inputs A="0.00005"/></Node>
  <Node Id="11" Class="Logic:Blocker" pos="0,0,0"><Inputs Block="1" In="x"/></Node>
 </Nodes>
 <Edges></Edges>
</FlowGraph>"#).unwrap();
        let g = &graphs[0];
        let mut rt = FlowGraphRuntime::new();
        let run = |rt: &mut FlowGraphRuntime, id: u32, port: &str| {
            rt.trigger(id, port);
            rt.step(g)
        };
        // AND(1,0)=false: first activation emits (m_bResult init 2),
        // second identical activation emits nothing (change-only).
        let ev = run(&mut rt, 1, "A");
        assert!(ev.iter().any(|e| e.port == "out" && e.value.as_deref() == Some("0")));
        assert!(ev.iter().any(|e| e.port == "false"));
        assert!(run(&mut rt, 1, "A").is_empty());
        // NOT(0)=1 every activation.
        let ev = run(&mut rt, 2, "in");
        assert_eq!(ev[0].value.as_deref(), Some("1"));
        // OnChange(0): initial prev false -> no emit.
        assert!(run(&mut rt, 3, "in").is_empty());
        // Math basics + zero guards (SDK formulas).
        assert_eq!(run(&mut rt, 4, "A")[0].value.as_deref(), Some("5"));
        assert_eq!(run(&mut rt, 5, "A")[0].value.as_deref(), Some("0"));
        assert_eq!(run(&mut rt, 6, "A")[0].value.as_deref(), Some("2"));
        assert_eq!(run(&mut rt, 7, "in")[0].value.as_deref(), Some("10"));
        assert_eq!(run(&mut rt, 8, "in")[0].port, "two");
        assert_eq!(run(&mut rt, 10, "A")[0].value.as_deref(), Some("0"));
        // Counter: 1, then wrap to 0 at max=2 (emit on change only).
        assert_eq!(run(&mut rt, 9, "in")[0].value.as_deref(), Some("1"));
        assert_eq!(run(&mut rt, 9, "in")[0].value.as_deref(), Some("0"));
        // Blocker with Block=1 swallows In.
        assert!(run(&mut rt, 11, "In").is_empty());
    }

    fn entity_world_resolves_references_and_positions() {
        let graphs = parse_flow_graphs(r#"<FlowGraph Group="E" enabled="1">
 <Nodes>
  <Node Id="1" Class="Entity:EntityId" pos="0,0,0"><Inputs entityId="guard_01"/></Node>
  <Node Id="2" Class="Entity:EntityPos" pos="0,0,0"><Inputs pos="guard_01"/></Node>
  <Node Id="3" Class="Entity:EntityPos" pos="0,0,0"><Inputs pos="10,20,30"/></Node>
  <Node Id="4" Class="Entity:EntityId" pos="0,0,0"><Inputs entityId="99"/></Node>
 </Nodes>
 <Edges/>
</FlowGraph>"#).unwrap();
        let g = &graphs[0];
        let mut rt = FlowGraphRuntime::new();
        // Empty world: raw values pass through (old behavior).
        rt.trigger(1, "in1");
        assert_eq!(rt.step(g)[0].value.as_deref(), Some("guard_01"));
        rt.set_entity_world(EntityWorld::new(vec![FlowEntity {
            id: 99,
            name: "guard_01".to_string(),
            position: Vec3::new(1.5, -2.0, 3.0),
            guid: Some("46E787148B4ECFDC".to_string()),
        }]));
        let run = |rt: &mut FlowGraphRuntime, id: u32| {
            rt.trigger(id, "in1");
            rt.step(g)
        };
        assert_eq!(run(&mut rt, 1)[0].value.as_deref(), Some("99"), "name -> id");
        assert_eq!(run(&mut rt, 2)[0].value.as_deref(), Some("1.5,-2,3"), "name -> position");
        assert_eq!(run(&mut rt, 3)[0].value.as_deref(), Some("10,20,30"), "raw fallback");
        assert_eq!(run(&mut rt, 4)[0].value.as_deref(), Some("99"), "numeric id");
        assert_eq!(rt.entity_world().entities().len(), 1);
    }

    #[test]
    fn guid64_matches_real_node_attributes() {
        // Two real island AreaTrigger nodes (dashed GUID + GUID_64 pair).
        assert_eq!(
            guid64_from_dashed("{8B4ECFDC-8714-46E7-A95D-DCE1B11C7D11}"),
            "46E787148B4ECFDC"
        );
        assert_eq!(
            guid64_from_dashed("{C1F34F7B-8759-4A7A-87C6-B917ADBCF468}"),
            "4A7A8759C1F34F7B"
        );
        // Resolution through the world by dashed GUID and by node.
        let world = EntityWorld::new(vec![FlowEntity {
            id: 2528,
            name: "Save05".to_string(),
            position: Vec3::new(1566.1899, 2793.8401, 144.84399),
            guid: Some("46E787148B4ECFDC".to_string()),
        }]);
        let e = world.resolve_guid("{8B4ECFDC-8714-46E7-A95D-DCE1B11C7D11}").expect("resolves");
        assert_eq!(e.name, "Save05");
        assert_eq!(e.id, 2528);
        let node = crate::level::FlowNode {
            id: 10,
            class: "entity:AreaTrigger".to_string(),
            name: None,
            pos: [0.0, 0.0, 0.0],
            entity_guid: Some("{8B4ECFDC-8714-46E7-A95D-DCE1B11C7D11}".to_string()),
            inputs: Vec::new(),
        };
        assert_eq!(world.resolve_node(&node).map(|e| e.id), Some(2528));
        assert!(world.resolve_guid("{00000000-0000-0000-0000-000000000000}").is_none());
    }

    #[test]
    fn spatial_area_contains_and_trigger_transitions() {
        // Axis-aligned rectangle 10x10, height band [0, 5].
        let rect = MissionArea {
            name: "Zone".to_string(),
            guid: None,
            pos: [100.0, 200.0, 10.0],
            rot: None,
            points: vec![[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [10.0, 10.0, 0.0], [0.0, 10.0, 0.0]],
            height: 5.0,
            bbox: None,
        };
        assert!(area_contains(&rect, Vec3::new(105.0, 205.0, 12.0)), "inside");
        assert!(!area_contains(&rect, Vec3::new(115.0, 205.0, 12.0)), "outside x");
        assert!(!area_contains(&rect, Vec3::new(105.0, 205.0, 16.0)), "above height band");
        assert!(!area_contains(&rect, Vec3::new(105.0, 205.0, 9.0)), "below floor");
        // Rotated 90 degrees about CE Z: local (5,0) -> world (0,5).
        let rot = MissionArea {
            rot: Some([0.0, 0.0, std::f32::consts::FRAC_PI_4.sin(), std::f32::consts::FRAC_PI_4.cos()]),
            ..rect.clone()
        };
        assert!(area_contains(&rot, Vec3::new(100.0, 205.0, 12.0)), "rotated inside");
        assert!(!area_contains(&rot, Vec3::new(105.0, 200.0, 12.0)), "rotated outside");

        // Tracker: enter -> Enter event, leave -> Leave event.
        let graphs = parse_flow_graphs(r#"<FlowGraph Group="S" enabled="1">
 <Nodes>
  <Node Id="1" Class="entity:AreaTrigger" pos="0,0,0" EntityGUID="{8B4ECFDC-8714-46E7-A95D-DCE1B11C7D11}"><Inputs entityId="0"/></Node>
 </Nodes>
 <Edges/>
</FlowGraph>"#).unwrap();
        let g = &graphs[0];
        let mut rt = FlowGraphRuntime::new();
        rt.set_entity_world(EntityWorld::new(vec![FlowEntity {
            id: 2528,
            name: "Zone".to_string(),
            position: Vec3::new(100.0, 200.0, 10.0),
            guid: Some("46E787148B4ECFDC".to_string()),
        }]));
        rt.set_areas(vec![rect]);
        rt.update_spatial_areas(g, Vec3::new(105.0, 205.0, 12.0));
        let ev = rt.step(g);
        assert!(ev.iter().any(|e| e.node == 1 && e.port == "Enter"), "enter: {ev:?}");
        rt.update_spatial_areas(g, Vec3::new(500.0, 205.0, 12.0));
        let ev = rt.step(g);
        assert!(ev.iter().any(|e| e.node == 1 && e.port == "Leave"), "leave: {ev:?}");
        // No transition while staying outside.
        rt.update_spatial_areas(g, Vec3::new(500.0, 205.0, 12.0));
        assert!(rt.step(g).is_empty());
    }

    #[test]
    fn determinism_and_bounds() {
        let graphs = parse_flow_graphs(CHAIN).unwrap();
        let g = &graphs[0];
        let run = || {
            let mut rt = FlowGraphRuntime::new();
            rt.trigger(1, "Trigger");
            (0..6).flat_map(|_| rt.step(g)).collect::<Vec<_>>()
        };
        assert_eq!(run(), run());
        // Self-loop graph terminates at the event bound.
        let loop_graph = parse_flow_graphs(r#"<FlowGraph Group="L" enabled="1">
 <Nodes><Node Id="7" Class="Logic:Any" pos="0,0,0"/></Nodes>
 <Edges><Edge nodeIn="7" nodeOut="7" portIn="in1" portOut="out" enabled="1"/></Edges>
</FlowGraph>"#).unwrap();
        let mut rt = FlowGraphRuntime::new();
        rt.trigger(7, "in1");
        let ev = rt.step(&loop_graph[0]);
        assert_eq!(ev.len(), MAX_EVENTS_PER_STEP);
        // Disabled edges do not propagate.
        let dis = parse_flow_graphs(r#"<FlowGraph Group="D" enabled="1">
 <Nodes><Node Id="1" Class="Logic:Any" pos="0,0,0"/><Node Id="2" Class="Logic:Any" pos="0,0,0"/></Nodes>
 <Edges><Edge nodeIn="2" nodeOut="1" portIn="in1" portOut="out" enabled="0"/></Edges>
</FlowGraph>"#).unwrap();
        let mut rt = FlowGraphRuntime::new();
        rt.trigger(1, "in1");
        let ev = rt.step(&dis[0]);
        assert_eq!(ev.len(), 1);
        assert_eq!(ev[0].node, 1);
    }

    #[test]
    fn logic_once_suppresses_and_logic_all_waits_for_every_port() {
        const G: &str = r#"<FlowGraph Group="T" enabled="1">
 <Nodes>
  <Node Id="1" Class="Logic:Once" pos="0,0,0"><Inputs/></Node>
  <Node Id="2" Class="Logic:All" pos="0,0,0"><Inputs/></Node>
  <Node Id="3" Class="Logic:Any" pos="0,0,0"><Inputs/></Node>
 </Nodes>
 <Edges>
  <Edge nodeIn="2" nodeOut="1" portIn="a" portOut="out" enabled="1"/>
  <Edge nodeIn="2" nodeOut="3" portIn="b" portOut="out" enabled="1"/>
 </Edges>
</FlowGraph>"#;
        let graphs = parse_flow_graphs(G).unwrap();
        let g = &graphs[0];
        let mut rt = FlowGraphRuntime::new();
        rt.trigger(1, "in");
        let ev = rt.step(g);
        let ports: Vec<(u32, &str)> = ev.iter().map(|e| (e.node, e.port.as_str())).collect();
        assert_eq!(ports, vec![(1, "out")], "All still waits for port b");
        rt.trigger(1, "in");
        assert!(rt.step(g).is_empty(), "Logic:Once fires once");
        rt.trigger(3, "in");
        let ev = rt.step(g);
        let ports: Vec<(u32, &str)> = ev.iter().map(|e| (e.node, e.port.as_str())).collect();
        assert_eq!(ports, vec![(3, "out"), (2, "out")]);
    }

    #[test]
    fn gate_passes_only_when_open_and_setnumber_stores() {
        const G: &str = r#"<FlowGraph Group="T" enabled="1">
 <Nodes>
  <Node Id="1" Class="Logic:Gate" pos="0,0,0"><Inputs Closed="0"/></Node>
  <Node Id="2" Class="Math:SetNumber" pos="0,0,0"><Inputs in="2.5"/></Node>
 </Nodes>
 <Edges/>
</FlowGraph>"#;
        let graphs = parse_flow_graphs(G).unwrap();
        let g = &graphs[0];
        let mut rt = FlowGraphRuntime::new();
        let ports = |ev: &[FlowEvent]| -> Vec<(u32, String)> {
            ev.iter().map(|e| (e.node, e.port.clone())).collect()
        };
        // Closed="0" -> open: In passes.
        rt.trigger(1, "In");
        assert_eq!(ports(&rt.step(g)), vec![(1, "Out".to_string())]);
        rt.trigger(1, "Close");
        rt.step(g);
        rt.trigger(1, "In");
        assert!(rt.step(g).is_empty(), "closed gate blocks");
        rt.trigger(1, "Open");
        rt.step(g);
        rt.trigger(1, "In");
        assert_eq!(ports(&rt.step(g)), vec![(1, "Out".to_string())], "reopened gate passes");
        // SetNumber stores the static value and emits it.
        rt.trigger(2, "set");
        let ev = rt.step(g);
        assert_eq!(rt.number(2), Some(2.5));
        assert_eq!(ports(&ev), vec![(2, "out".to_string())]);
    }

    #[test]
    fn random_delay_is_bounded_and_deterministic() {
        const G: &str = r#"<FlowGraph Group="T" enabled="1">
 <Nodes>
  <Node Id="1" Class="Time:RandomDelay" pos="0,0,0"><Inputs MinDelay="3" MaxDelay="3"/></Node>
  <Node Id="2" Class="Time:RandomDelay" pos="0,0,0"><Inputs MinDelay="1" MaxDelay="5"/></Node>
 </Nodes>
 <Edges/>
</FlowGraph>"#;
        let graphs = parse_flow_graphs(G).unwrap();
        let g = &graphs[0];
        let run = || {
            let mut rt = FlowGraphRuntime::new();
            rt.trigger(1, "In");
            rt.step(g);
            rt.trigger(2, "In");
            rt.step(g);
            let mut fired = Vec::new();
            for _ in 0..8 {
                for e in rt.step(g) {
                    fired.push((e.node, e.port.clone()));
                }
            }
            fired
        };
        let a = run();
        assert_eq!(a, run(), "same activation sequence, same delays");
        assert!(a.iter().filter(|(n, _)| *n == 1).count() == 1, "fires once: {a:?}");
        assert!(a.iter().filter(|(n, _)| *n == 2).count() == 1, "fires once: {a:?}");
        assert!(a.iter().all(|(_, p)| p == "Out"), "Out port: {a:?}");
    }
}
