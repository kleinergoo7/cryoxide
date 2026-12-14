//! Machine-readable analysis evidence records (mini-goal 3).
//!
//! Implements the per-function reconstruction record shape described in
//! the reverse-engineering testing guide (§24): static/dynamic evidence,
//! testing counts, coverage/verification placeholders, source path, and
//! unresolved items — stored as queryable JSON via `EvidenceDb`.
//! Serialization is deterministic (sorted map keys, fixed field order).

use crate::telemetry::json_escape;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EvidenceKind {
    Static,
    Decompiled,
    Dynamic,
    Differential,
    Boundary,
    Property,
    Stateful,
    Coverage,
    Fuzz,
    Mutation,
    Formal,
    Performance,
}

impl EvidenceKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Static => "static",
            Self::Decompiled => "decompiled",
            Self::Dynamic => "dynamic",
            Self::Differential => "differential",
            Self::Boundary => "boundary",
            Self::Property => "property",
            Self::Stateful => "stateful",
            Self::Coverage => "coverage",
            Self::Fuzz => "fuzz",
            Self::Mutation => "mutation",
            Self::Formal => "formal",
            Self::Performance => "performance",
        }
    }
}

pub const FUNCTION_STATUSES: &[&str] = &[
    "discovered",
    "static_analysis",
    "dynamic_observation",
    "compilable",
    "differential_passed",
    "coverage_validated",
    "unresolved",
];

#[derive(Debug, Clone, PartialEq)]
pub struct FunctionRecord {
    pub function_id: String,
    pub reconstructed_name: String,
    pub status: String,
    pub original_address: Option<String>,
    pub source_path: Option<String>,
    pub evidence: Vec<EvidenceKind>,
    pub unresolved: Vec<String>,
}

impl FunctionRecord {
    pub fn validate(&self) -> Result<(), String> {
        if self.function_id.trim().is_empty() {
            return Err("function_id must not be empty".to_string());
        }
        if !FUNCTION_STATUSES.contains(&self.status.as_str()) {
            return Err(format!(
                "invalid status {:?} (expected one of {FUNCTION_STATUSES:?})",
                self.status
            ));
        }
        Ok(())
    }

    pub fn to_json(&self) -> String {
        let opt = |o: &Option<String>| match o {
            Some(s) => json_escape(s),
            None => "null".to_string(),
        };
        let evidence: Vec<String> = self.evidence.iter().map(|e| json_escape(e.as_str())).collect();
        let unresolved: Vec<String> = self.unresolved.iter().map(|s| json_escape(s)).collect();
        format!(
            "{{\"function_id\":{},\"reconstructed_name\":{},\"status\":{},\"original_address\":{},\"source_path\":{},\"evidence\":[{}],\"unresolved\":[{}]}}",
            json_escape(&self.function_id),
            json_escape(&self.reconstructed_name),
            json_escape(&self.status),
            opt(&self.original_address),
            opt(&self.source_path),
            evidence.join(","),
            unresolved.join(","),
        )
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TraceEvent {
    pub tick: u64,
    pub function_id: String,
    pub event: String,
    pub details: BTreeMap<String, String>,
}

impl TraceEvent {
    pub fn new(tick: u64, function_id: &str, event: &str) -> Self {
        Self {
            tick,
            function_id: function_id.to_string(),
            event: event.to_string(),
            details: BTreeMap::new(),
        }
    }

    pub fn with_detail(mut self, key: &str, value: &str) -> Self {
        self.details.insert(key.to_string(), value.to_string());
        self
    }

    pub fn to_json_line(&self) -> String {
        let details: Vec<String> = self
            .details
            .iter()
            .map(|(k, v)| format!("{}:{}", json_escape(k), json_escape(v)))
            .collect();
        format!(
            "{{\"tick\":{},\"function_id\":{},\"event\":{},\"details\":{{{}}}}}\n",
            self.tick,
            json_escape(&self.function_id),
            json_escape(&self.event),
            details.join(",")
        )
    }
}

/// Queryable in-memory evidence database (serializes to one JSON object).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EvidenceDb {
    pub functions: Vec<FunctionRecord>,
    pub traces: Vec<TraceEvent>,
}

impl EvidenceDb {
    pub fn add_function(&mut self, record: FunctionRecord) -> Result<(), String> {
        record.validate()?;
        if self.functions.iter().any(|f| f.function_id == record.function_id) {
            return Err(format!("duplicate function_id {:?}", record.function_id));
        }
        self.functions.push(record);
        Ok(())
    }

    pub fn add_trace(&mut self, trace: TraceEvent) {
        self.traces.push(trace);
    }

    pub fn functions_by_status(&self, status: &str) -> Vec<&FunctionRecord> {
        self.functions.iter().filter(|f| f.status == status).collect()
    }

    pub fn unresolved_items(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for f in &self.functions {
            for u in &f.unresolved {
                out.push(format!("{}: {u}", f.function_id));
            }
        }
        out
    }

    pub fn to_json(&self) -> String {
        let functions: Vec<String> = self.functions.iter().map(|f| f.to_json()).collect();
        let traces: Vec<String> = self
            .traces
            .iter()
            .map(|t| t.to_json_line().trim_end().to_string())
            .collect();
        format!(
            "{{\"functions\":[{}],\"traces\":[{}]}}\n",
            functions.join(","),
            traces.join(",")
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_record() -> FunctionRecord {
        FunctionRecord {
            function_id: "func_sim_step".to_string(),
            reconstructed_name: "Simulation::step".to_string(),
            status: "differential_passed".to_string(),
            original_address: None,
            source_path: Some("crates/cryoxide_core/src/sim.rs".to_string()),
            evidence: vec![EvidenceKind::Differential, EvidenceKind::Boundary],
            unresolved: vec!["Original shutdown thread ordering unknown".to_string()],
        }
    }

    #[test]
    fn record_validation() {
        assert!(sample_record().validate().is_ok());
        let mut bad = sample_record();
        bad.function_id = "  ".to_string();
        assert!(bad.validate().is_err());
        let mut bad2 = sample_record();
        bad2.status = "done-ish".to_string();
        assert!(bad2.validate().is_err());
    }

    #[test]
    fn record_json_contains_fields() {
        let json = sample_record().to_json();
        assert!(json.contains("\"function_id\":\"func_sim_step\""));
        assert!(json.contains("\"status\":\"differential_passed\""));
        assert!(json.contains("\"differential\""));
        assert!(json.contains("\"original_address\":null"));
    }

    #[test]
    fn db_rejects_duplicates_and_reports_unresolved() {
        let mut db = EvidenceDb::default();
        db.add_function(sample_record()).unwrap();
        assert!(db.add_function(sample_record()).is_err());
        assert_eq!(db.functions_by_status("differential_passed").len(), 1);
        assert_eq!(db.unresolved_items().len(), 1);
        let json = db.to_json();
        assert!(json.starts_with("{\"functions\":["));
        assert!(json.contains("func_sim_step"));
    }

    #[test]
    fn trace_json_sorted_details_and_escaping() {
        let t = TraceEvent::new(12, "func_sim_step", "exit")
            .with_detail("zeta", "last")
            .with_detail("alpha", "a\"b");
        let line = t.to_json_line();
        assert!(line.starts_with("{\"tick\":12,"));
        // BTreeMap ordering: alpha before zeta.
        assert!(line.find("alpha").unwrap() < line.find("zeta").unwrap());
        assert!(line.contains("a\\\"b"));
        assert!(line.ends_with("}\n"));
    }
}
