//! Console variables (CVars), recovered from decompilation of the
//! reference `CrySystem.dll` (Ghidra pseudo-C + disassembly in
//! `analysis/decompilation/CrySystem-cvar-*`):
//!
//! - `FUN_36565c50` renders flag names in a fixed append order —
//!   bit 9 `SAVEGAME`, bit 11 `READONLY`, bit 8 `DUMPTODISK`,
//!   bit 12 `REQUIRE_LEVEL_RELOAD`, bit 13 `REQUIRE_APP_RESTART`,
//!   bit 19 `RESTRICTEDMODE` — each followed by `", "`, with the
//!   trailing separator stripped (asm: `BT ECX,0x9` / `0xb` / `0x8` /
//!   `0xc` … in exactly that order).
//! - `FUN_36578020` verifies/applies a CVar group against registered
//!   variables by type tag (1 = int, 2 = float, 3 = string),
//!   comparing the *current* value against the *default* (exact
//!   equality, including float `==`), reporting cheat-protected
//!   variables (flags bit 1), and applying expected values in
//!   non-strict modes.
//! - `FUN_36575aa0` parses group assignments: group names are either
//!   `default` (case-insensitive) or a numeric id (`sscanf %d`);
//!   duplicate keys and keys missing from the default group are
//!   errors (original message spellings preserved below).

use std::collections::BTreeMap;
use std::fmt;

/// `VF_CHEAT`: cheat-protected variables (flags bit 1, tested by the
/// group verifier in the reference code).
pub const VF_CHEAT: u32 = 1 << 1;
pub const FLAG_SAVEGAME: u32 = 1 << 9;
pub const FLAG_READONLY: u32 = 1 << 11;
pub const FLAG_DUMPTODISK: u32 = 1 << 8;
pub const FLAG_REQUIRE_LEVEL_RELOAD: u32 = 1 << 12;
pub const FLAG_REQUIRE_APP_RESTART: u32 = 1 << 13;
pub const FLAG_RESTRICTEDMODE: u32 = 1 << 19;

/// Render a flags word as comma-separated names, in the reference
/// append order, with no trailing separator (empty string for no
/// recognised bits).
pub fn flag_names(flags: u32) -> String {
    let mut out = String::new();
    let mut append = |name: &str| {
        out.push_str(name);
        out.push_str(", ");
    };
    if flags & FLAG_SAVEGAME != 0 {
        append("SAVEGAME");
    }
    if flags & FLAG_READONLY != 0 {
        append("READONLY");
    }
    if flags & FLAG_DUMPTODISK != 0 {
        append("DUMPTODISK");
    }
    if flags & FLAG_REQUIRE_LEVEL_RELOAD != 0 {
        append("REQUIRE_LEVEL_RELOAD");
    }
    if flags & FLAG_REQUIRE_APP_RESTART != 0 {
        append("REQUIRE_APP_RESTART");
    }
    if flags & FLAG_RESTRICTEDMODE != 0 {
        append("RESTRICTEDMODE");
    }
    if out.ends_with(", ") {
        out.truncate(out.len() - 2);
    }
    out
}

#[derive(Debug, Clone, PartialEq)]
pub enum CVarValue {
    Int(i32),
    Float(f32),
    Str(String),
}

impl CVarValue {
    /// Reference type tags: 1 = int, 2 = float, 3 = string.
    pub fn type_tag(&self) -> u8 {
        match self {
            Self::Int(_) => 1,
            Self::Float(_) => 2,
            Self::Str(_) => 3,
        }
    }

    /// String rendering used in group diff output.
    pub fn to_display(&self) -> String {
        match self {
            Self::Int(v) => v.to_string(),
            Self::Float(v) => format!("{v}"),
            Self::Str(s) => s.clone(),
        }
    }

    /// Parse `text` as this value's type with C `sscanf` prefix
    /// semantics (`%d` / `%f`): leading whitespace and a valid
    /// numeric prefix suffice; trailing junk is ignored. Strings
    /// take the whole input. Returns `None` on no conversion.
    pub fn parse_like(&self, text: &str) -> Option<CVarValue> {
        match self {
            Self::Int(_) => scan_i32(text).map(CVarValue::Int),
            Self::Float(_) => scan_f32(text).map(CVarValue::Float),
            Self::Str(_) => Some(CVarValue::Str(text.to_string())),
        }
    }
}

fn scan_i32(text: &str) -> Option<i32> {
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    let start = i;
    if i < bytes.len() && (bytes[i] == b'+' || bytes[i] == b'-') {
        i += 1;
    }
    let digits_start = i;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i == digits_start {
        return None;
    }
    text[start..i].parse::<i32>().ok()
}

fn scan_f32(text: &str) -> Option<f32> {
    let trimmed = text.trim_start();
    // Longest prefix that parses as a float and is not just +/-/dot.
    let mut end = trimmed.len();
    while end > 0 {
        let candidate = &trimmed[..end];
        if let Ok(v) = candidate.parse::<f32>() {
            if v.is_finite() || candidate.contains("inf") || candidate.contains("NaN") {
                return Some(v);
            }
        }
        end -= 1;
        // Avoid scanning backwards over exponent middles indefinitely:
        // only a few backtracks are needed for suffix junk.
        if trimmed.len() - end > 8 {
            break;
        }
    }
    None
}

#[derive(Debug, Clone, PartialEq)]
pub struct CVar {
    pub name: String,
    pub value: CVarValue,
    pub default: CVarValue,
    pub flags: u32,
}

impl CVar {
    pub fn new(name: &str, value: CVarValue, flags: u32) -> Self {
        Self {
            name: name.to_string(),
            default: value.clone(),
            value,
            flags,
        }
    }

    pub fn is_cheat_protected(&self) -> bool {
        self.flags & VF_CHEAT != 0
    }

    /// Current value equals the default (exact equality incl. float,
    /// matching the reference comparisons).
    pub fn matches_default(&self) -> bool {
        self.value == self.default
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CVarError {
    Duplicate(String),
    NotRegistered(String),
    Parse { name: String, text: String },
}

impl fmt::Display for CVarError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Duplicate(name) => write!(f, "duplicate console variable {name:?}"),
            Self::NotRegistered(name) => write!(f, "console variable {name:?} is not registered"),
            Self::Parse { name, text } => write!(f, "cannot parse {text:?} as value of {name:?}"),
        }
    }
}

impl std::error::Error for CVarError {}

#[derive(Debug, Default)]
pub struct CVarRegistry {
    vars: BTreeMap<String, CVar>,
}

impl CVarRegistry {
    pub fn register(&mut self, cvar: CVar) -> Result<(), CVarError> {
        if self.vars.contains_key(&cvar.name) {
            return Err(CVarError::Duplicate(cvar.name.clone()));
        }
        self.vars.insert(cvar.name.clone(), cvar);
        Ok(())
    }

    pub fn get(&self, name: &str) -> Option<&CVar> {
        self.vars.get(name)
    }

    pub fn get_mut(&mut self, name: &str) -> Option<&mut CVar> {
        self.vars.get_mut(name)
    }

    pub fn len(&self) -> usize {
        self.vars.len()
    }

    pub fn is_empty(&self) -> bool {
        self.vars.is_empty()
    }

    /// Set a variable from its string form (sscanf-style parsing by
    /// the variable's type). Returns whether the value changed.
    pub fn set_from_str(&mut self, name: &str, text: &str) -> Result<bool, CVarError> {
        let cvar = self
            .vars
            .get_mut(name)
            .ok_or_else(|| CVarError::NotRegistered(name.to_string()))?;
        let parsed = cvar
            .value
            .parse_like(text)
            .ok_or_else(|| CVarError::Parse { name: name.to_string(), text: text.to_string() })?;
        let changed = parsed != cvar.value;
        cvar.value = parsed;
        Ok(changed)
    }
}

/// Group identity recovered from the reference parser: the literal
/// name `default` (case-insensitive) or a numeric id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GroupId {
    Default,
    Numeric(i32),
}

pub fn parse_group_name(name: &str) -> Result<GroupId, String> {
    if name.eq_ignore_ascii_case("default") {
        return Ok(GroupId::Default);
    }
    match scan_i32(name) {
        Some(v) => Ok(GroupId::Numeric(v)),
        None => Err(format!(
            "Error: ConsoleVariableGroup [{name}] is no valid group"
        )),
    }
}

/// A named set of expected CVar string values (a "console variable
/// group" in reference terms).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CVarGroup {
    pub name: String,
    pub entries: BTreeMap<String, String>,
}

/// Parse `key = value` lines into a group. Duplicate keys are an
/// error carrying the reference message (including its original
/// misspelling “mutliple”), returned (not silently overwritten).
pub fn parse_group_text(group_name: &str, text: &str) -> Result<CVarGroup, String> {
    let mut group = CVarGroup { name: group_name.to_string(), entries: BTreeMap::new() };
    for (idx, raw) in text.lines().enumerate() {
        let line = match raw.find('#') {
            Some(p) => raw[..p].trim(),
            None => raw.trim(),
        };
        if line.is_empty() {
            continue;
        }
        let (key, value) = line
            .split_once('=')
            .ok_or_else(|| format!("line {}: expected 'key = value'", idx + 1))?;
        let key = key.trim();
        let value = value.trim();
        if key.is_empty() {
            return Err(format!("line {}: empty key", idx + 1));
        }
        if group.entries.contains_key(key) {
            return Err(format!(
                "Error: ConsoleVariableGroup '{group_name}' key '{key}' specified mutliple times"
            ));
        }
        group.entries.insert(key.to_string(), value.to_string());
    }
    Ok(group)
}

/// Verification modes recovered from the reference group applier's
/// `param_3`: 0 = strict (stop at first mismatch), 1 = log diffs
/// (highlighted format), 2/3 = log diffs (plain format). Non-strict
/// modes apply expected values to the registry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerifyMode {
    Strict = 0,
    LogHighlighted = 1,
    Log = 2,
    Custom = 3,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GroupReport {
    /// True when every registered entry already matched its default
    /// (unregistered entries do not affect this flag, matching the
    /// reference flow where that error path continues).
    pub matches_defaults: bool,
    pub errors: Vec<String>,
    pub diffs: Vec<String>,
}

/// Verify a group against a registry, recovered semantics:
/// - Unregistered keys produce the “no registered console variable”
///   error and are skipped.
/// - A key whose current value equals its default is checked for
///   cheat protection (flags bit 1): protected → “is cheat protected”
///   error.
/// - A differing value is a mismatch: strict mode returns at once;
///   other modes record a diff line and apply the expected value.
pub fn verify_group(
    group: &CVarGroup,
    registry: &mut CVarRegistry,
    mode: VerifyMode,
) -> GroupReport {
    let mut report = GroupReport { matches_defaults: true, errors: Vec::new(), diffs: Vec::new() };

    for (key, expected_text) in &group.entries {
        let Some(cvar) = registry.get(key) else {
            report.errors.push(format!(
                "Error: ConsoleVariableGroup '{}' key '{}' is no registered console variable",
                group.name, key
            ));
            continue;
        };
        let cheat = cvar.is_cheat_protected();
        let matched_default = cvar.matches_default();
        if matched_default {
            if cheat {
                report.errors.push(format!(
                    "Error: ConsoleVariableGroup '{}' key '{}' is cheat protected",
                    group.name, key
                ));
            }
            continue;
        }
        // Differs from default: mismatch.
        report.matches_defaults = false;
        if mode == VerifyMode::Strict {
            return report;
        }
        let current = cvar.value.to_display();
        let diff_line = match mode {
            VerifyMode::LogHighlighted => {
                format!("     $3{key} = $6{current} $4expected:{expected_text}")
            }
            _ => format!("     {key} = {current} expected:{expected_text}"),
        };
        report.diffs.push(diff_line);
        let _ = registry.set_from_str(key, expected_text);
    }
    report
}

/// Non-default groups may only override keys present in the default
/// group (recovered error: “is not missing in default” when absent).
pub fn check_keys_in_default(
    group: &CVarGroup,
    default_group: &CVarGroup,
) -> Vec<String> {
    let mut errors = Vec::new();
    for key in group.entries.keys() {
        if !default_group.entries.contains_key(key) {
            errors.push(format!(
                "Error: ConsoleVariableGroup '{}' key '{}' is not missing in default",
                group.name, key
            ));
        }
    }
    errors
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flag_names_order_and_stripping() {
        assert_eq!(flag_names(0), "");
        assert_eq!(flag_names(VF_CHEAT), "");
        assert_eq!(flag_names(FLAG_SAVEGAME), "SAVEGAME");
        assert_eq!(
            flag_names(FLAG_SAVEGAME | FLAG_READONLY | FLAG_DUMPTODISK),
            "SAVEGAME, READONLY, DUMPTODISK"
        );
        // Code order, not numeric bit order: SAVEGAME(9) before DUMPTODISK(8).
        assert_eq!(flag_names(FLAG_DUMPTODISK | FLAG_SAVEGAME), "SAVEGAME, DUMPTODISK");
        assert_eq!(
            flag_names(
                FLAG_SAVEGAME
                    | FLAG_READONLY
                    | FLAG_DUMPTODISK
                    | FLAG_REQUIRE_LEVEL_RELOAD
                    | FLAG_REQUIRE_APP_RESTART
                    | FLAG_RESTRICTEDMODE
            ),
            "SAVEGAME, READONLY, DUMPTODISK, REQUIRE_LEVEL_RELOAD, REQUIRE_APP_RESTART, RESTRICTEDMODE"
        );
        // Unknown bits are ignored.
        assert_eq!(flag_names(1 << 30), "");
    }

    #[test]
    fn registry_set_parse_semantics() {
        let mut reg = CVarRegistry::default();
        reg.register(CVar::new("cl_fov", CVarValue::Int(60), 0)).unwrap();
        reg.register(CVar::new("r_texturesize", CVarValue::Int(1024), FLAG_DUMPTODISK)).unwrap();
        reg.register(CVar::new("hud_scale", CVarValue::Float(1.0), 0)).unwrap();
        reg.register(CVar::new("g_name", CVarValue::Str("player".to_string()), 0)).unwrap();
        assert!(reg.register(CVar::new("cl_fov", CVarValue::Int(1), 0)).is_err());

        // sscanf-style prefix parsing.
        assert!(reg.set_from_str("cl_fov", " 90 trailing").unwrap());
        assert_eq!(reg.get("cl_fov").unwrap().value, CVarValue::Int(90));
        assert!(reg.set_from_str("hud_scale", "1.5x").unwrap());
        assert_eq!(reg.get("hud_scale").unwrap().value, CVarValue::Float(1.5));
        assert!(reg.set_from_str("g_name", "anything goes").unwrap());
        assert_eq!(reg.get("g_name").unwrap().value, CVarValue::Str("anything goes".to_string()));

        assert!(matches!(
            reg.set_from_str("cl_fov", "abc"),
            Err(CVarError::Parse { .. })
        ));
        assert!(matches!(
            reg.set_from_str("nope", "1"),
            Err(CVarError::NotRegistered(_))
        ));
        // Unchanged value reports false.
        assert!(!reg.set_from_str("cl_fov", "90").unwrap());
    }

    #[test]
    fn group_name_parsing() {
        assert_eq!(parse_group_name("default").unwrap(), GroupId::Default);
        assert_eq!(parse_group_name("DEFAULT").unwrap(), GroupId::Default);
        assert_eq!(parse_group_name("3").unwrap(), GroupId::Numeric(3));
        assert_eq!(
            parse_group_name("high"),
            Err("Error: ConsoleVariableGroup [high] is no valid group".to_string())
        );
    }

    #[test]
    fn group_text_duplicate_error_spelling_preserved() {
        let err = parse_group_text("default", "cl_fov = 60\ncl_fov = 90\n").unwrap_err();
        assert_eq!(
            err,
            "Error: ConsoleVariableGroup 'default' key 'cl_fov' specified mutliple times"
        );
        let ok = parse_group_text("g1", "# c\ncl_fov = 60 # trailing\n\nr_Width = 1920\n").unwrap();
        assert_eq!(ok.entries.len(), 2);
        assert_eq!(ok.entries["cl_fov"], "60");
    }

    fn registry() -> CVarRegistry {
        let mut reg = CVarRegistry::default();
        reg.register(CVar::new("cl_fov", CVarValue::Int(60), 0)).unwrap();
        reg.register(CVar::new("g_cheatvar", CVarValue::Int(1), VF_CHEAT)).unwrap();
        reg.register(CVar::new("hud_scale", CVarValue::Float(1.0), 0)).unwrap();
        reg
    }

    #[test]
    fn verify_group_strict_matches_and_cheat_and_unknown() {
        let mut reg = registry();
        let group = parse_group_text("default", "cl_fov = 99\ng_cheatvar = 1\nmissing_var = 1\n").unwrap();
        let report = verify_group(&group, &mut reg, VerifyMode::Strict);
        // cl_fov (60) differs from default? No: current==default (60),
        // expected text is irrelevant to the match check; cheat entry
        // at default still flagged; unknown key reported & skipped.
        assert!(report.matches_defaults);
        assert_eq!(report.errors.len(), 2);
        assert!(report.errors[0].contains("cheat protected"));
        assert!(report.errors[1].contains("no registered console variable"));
        // Strict mode did not apply anything (no mismatch occurred).
        assert_eq!(reg.get("cl_fov").unwrap().value, CVarValue::Int(60));
    }

    #[test]
    fn verify_group_non_strict_applies_and_logs() {
        let mut reg = registry();
        reg.set_from_str("cl_fov", "90").unwrap(); // now differs from default 60
        reg.set_from_str("hud_scale", "2.5").unwrap();
        let group = parse_group_text("g2", "cl_fov = 60\nhud_scale = 1.0\n").unwrap();
        let report = verify_group(&group, &mut reg, VerifyMode::LogHighlighted);
        assert!(!report.matches_defaults);
        assert_eq!(report.diffs.len(), 2);
        assert!(report.diffs[0].contains("$3cl_fov = $690 $4expected:60"), "{}", report.diffs[0]);
        // Applied expected values.
        assert_eq!(reg.get("cl_fov").unwrap().value, CVarValue::Int(60));
        assert_eq!(reg.get("hud_scale").unwrap().value, CVarValue::Float(1.0));
        // Plain log mode format.
        reg.set_from_str("cl_fov", "80").unwrap();
        let report2 = verify_group(&group, &mut reg, VerifyMode::Log);
        assert_eq!(report2.diffs[0], "     cl_fov = 80 expected:60");
    }

    #[test]
    fn verify_group_strict_returns_on_first_mismatch() {
        let mut reg = registry();
        reg.set_from_str("cl_fov", "90").unwrap();
        reg.set_from_str("hud_scale", "2.5").unwrap();
        let group = parse_group_text("g2", "cl_fov = 60\nhud_scale = 1.0\n").unwrap();
        let report = verify_group(&group, &mut reg, VerifyMode::Strict);
        assert!(!report.matches_defaults);
        // Strict: nothing applied.
        assert_eq!(reg.get("cl_fov").unwrap().value, CVarValue::Int(90));
        assert_eq!(reg.get("hud_scale").unwrap().value, CVarValue::Float(2.5));
    }

    #[test]
    fn check_keys_against_default_group() {
        let default = parse_group_text("default", "cl_fov = 60\nhud_scale = 1.0\n").unwrap();
        let g = parse_group_text("g2", "cl_fov = 90\nunknown_key = 1\n").unwrap();
        let errs = check_keys_in_default(&g, &default);
        assert_eq!(errs.len(), 1);
        assert!(errs[0].contains("is not missing in default"), "{}", errs[0]);
        let ok = parse_group_text("g3", "cl_fov = 90\n").unwrap();
        assert!(check_keys_in_default(&ok, &default).is_empty());
    }

    #[test]
    fn type_tags_and_cheat_flag() {
        assert_eq!(CVarValue::Int(0).type_tag(), 1);
        assert_eq!(CVarValue::Float(0.0).type_tag(), 2);
        assert_eq!(CVarValue::Str(String::new()).type_tag(), 3);
        let c = CVar::new("g_cheatvar", CVarValue::Int(1), VF_CHEAT);
        assert!(c.is_cheat_protected());
        assert_eq!(VF_CHEAT, 0x2);
    }
}
