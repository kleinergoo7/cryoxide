//! `.cal` animation-mapping text files (legacy compatibility).
//!
//! Layout derived from a census of all 130 `.cal` files in the
//! authorized extracted `Objects.pak`: plain-text (CRLF or LF)
//! line files with `$`-directives (`$facelib = <path>` on the
//! 18 facial-library one-liners; `$Include <path>`,
//! `$TracksDatabase`, `$AnimEventDatabase`, `$AutoUnload`,
//! `$DelayLoad` on the 112 mapping tables), `//` section
//! comments and commented-out clips, and clip mapping lines
//! `name = file.caf` (tabs/spaces around `=`). Parsing is
//! lossy-tolerant by design: unrecognized lines are ignored,
//! never errors (the files are data tables, not code).

/// Parsed `.cal` contents.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CalFile {
    /// `$facelib = <path>` value, when present.
    pub facelib: Option<String>,
    /// `$Include <path>` targets in file order.
    pub includes: Vec<String>,
    /// `(clip_name, file)` mapping lines in file order
    /// (commented-out clips excluded).
    pub clips: Vec<(String, String)>,
}

/// Parse a `.cal` text file. Directives are matched
/// case-insensitively; `//` full-line and trailing comments
/// are stripped; lines without `=` that are not recognized
/// directives are ignored.
pub fn parse_cal(text: &str) -> CalFile {
    let mut cal = CalFile::default();
    for raw_line in text.lines() {
        // Strip trailing // comment (paths use backslashes or
        // single slashes; a spaced // marks a comment).
        let line = match raw_line.find(" //") {
            Some(i) => &raw_line[..i],
            None => raw_line,
        };
        let line = line.trim();
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        let lower = line.to_ascii_lowercase();
        if lower.starts_with("$facelib") {
            if let Some((_, value)) = line.split_once('=') {
                cal.facelib = Some(value.trim().to_string());
            }
            continue;
        }
        if lower.starts_with("$include") {
            let rest = line["$include".len()..].trim();
            if !rest.is_empty() {
                cal.includes.push(rest.to_string());
            }
            continue;
        }
        if line.starts_with('$') || line.starts_with('#') {
            continue; // other directives (#filepath, databases): not exposed
        }
        if let Some((name, file)) = line.split_once('=') {
            let (name, file) = (name.trim(), file.trim());
            if !name.is_empty() && !file.is_empty() {
                cal.clips.push((name.to_string(), file.to_string()));
            }
        }
    }
    cal
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pak::PakArchive;

    #[test]
    fn synthetic_cal_parse() {
        let text = "$facelib = animations/human/facial/setup.fxl\r\n\
            #filepath = animations\\alien\r\n\
            $Include ondemand.cal\r\n\
            // section comment\r\n\
            idle_01\t\t=\tidle_01.caf\r\n\
            //run_01 = run_01.caf\r\n\
            walk_01 = walk_01.caf // trailing comment\r\n";
        let cal = parse_cal(text);
        assert_eq!(cal.facelib.as_deref(), Some("animations/human/facial/setup.fxl"));
        assert_eq!(cal.includes, vec!["ondemand.cal".to_string()]);
        assert_eq!(
            cal.clips,
            vec![
                ("idle_01".to_string(), "idle_01.caf".to_string()),
                ("walk_01".to_string(), "walk_01.caf".to_string()),
            ]
        );
        assert_eq!(parse_cal(""), CalFile::default());
    }

    #[test]
    fn real_cal_files_match_oracle() {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game/Objects.pak");
        let Ok(pak) = PakArchive::open_file(&base) else {
            eprintln!("skipping real-file differential: {} absent", base.display());
            return;
        };
        let data = pak.extract("Objects/Characters/Heads/Story/Harry_Cortez/Harry_Cortez.cal").unwrap();
        let text = String::from_utf8_lossy(&data);
        let cal = parse_cal(&text);
        assert_eq!(
            cal.facelib.as_deref(),
            Some("animations/human/facial/basic_mocap_setup.fxl")
        );
        assert!(cal.clips.is_empty());
        let data = pak.extract("Objects/Characters/Alien/AlienBase/alienBase.cal").unwrap();
        let text = String::from_utf8_lossy(&data);
        let cal = parse_cal(&text);
        assert_eq!(cal.facelib, None);
        assert_eq!(
            cal.clips.first(),
            Some(&("alien_idleVert_alerted_01".to_string(), "alien_idleVert_fast_01.caf".to_string()))
        );
        assert!(cal.clips.len() > 10, "clips={}", cal.clips.len());
    }
}
