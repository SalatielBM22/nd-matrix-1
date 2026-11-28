//! Note lists: time segments of the reference timeline that are scored one by one.
//!
//! JSON: an array (or an object with a `notes` array) of `{"label": "C4 v64", "start_s": 0.5,
//! "end_s": 1.5}`. `label` is optional. Times are seconds on the reference's own time axis
//! (before any lag trim). The tool does not interpret labels: they only name the rows.

use serde_json::Value;

/// One segment to score.
#[derive(Debug, Clone, PartialEq)]
pub struct Note {
    /// Row name.
    pub label: String,
    /// Start in seconds (inclusive).
    pub start_s: f64,
    /// End in seconds (exclusive).
    pub end_s: f64,
}

/// Parses a note list from decoded JSON.
pub fn parse_notes(v: &Value) -> Result<Vec<Note>, String> {
    let arr = match v {
        Value::Array(a) => a,
        Value::Object(o) => o
            .get("notes")
            .and_then(Value::as_array)
            .ok_or("note list object needs a \"notes\" array")?,
        _ => return Err("note list must be an array".into()),
    };
    arr.iter()
        .enumerate()
        .map(|(i, n)| {
            let num = |k: &str| {
                n.get(k)
                    .and_then(Value::as_f64)
                    .filter(|x| x.is_finite())
                    .ok_or(format!("note {i}: \"{k}\" must be a finite number"))
            };
            let (start_s, end_s) = (num("start_s")?, num("end_s")?);
            if start_s < 0.0 || end_s <= start_s {
                return Err(format!("note {i}: need 0 <= start_s < end_s"));
            }
            let label = n
                .get("label")
                .and_then(Value::as_str)
                .map_or_else(|| format!("note{i}"), String::from);
            Ok(Note {
                label,
                start_s,
                end_s,
            })
        })
        .collect()
}

/// Frame range `[a, b)` of a note inside a compared range that starts at reference frame
/// `start_ref` and holds `frames` frames; empty (`a == b`) when the note lies outside.
pub fn frame_range(n: &Note, rate: u32, start_ref: usize, frames: usize) -> (usize, usize) {
    let f = |s: f64| {
        ((s * f64::from(rate)).round() as i64 - start_ref as i64).clamp(0, frames as i64) as usize
    };
    let (a, b) = (f(n.start_s), f(n.end_s));
    (a, b.max(a))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(s: &str) -> Result<Vec<Note>, String> {
        parse_notes(&serde_json::from_str(s).unwrap())
    }

    #[test]
    fn array_and_object_forms_parse_with_default_labels() {
        let a =
            parse(r#"[{"label":"C4","start_s":0.5,"end_s":1.5},{"start_s":2,"end_s":3}]"#).unwrap();
        assert_eq!(a[0].label, "C4");
        assert_eq!(a[1].label, "note1");
        assert_eq!((a[1].start_s, a[1].end_s), (2.0, 3.0));
        let o = parse(r#"{"notes":[{"start_s":0,"end_s":1}]}"#).unwrap();
        assert_eq!(o.len(), 1);
        assert_eq!(parse("[]").unwrap(), vec![]);
    }

    #[test]
    fn malformed_lists_are_rejected_with_the_index() {
        assert!(parse(r#"[{"start_s":1,"end_s":1}]"#)
            .unwrap_err()
            .contains("note 0"));
        assert!(parse(r#"[{"start_s":-1,"end_s":1}]"#).is_err());
        assert!(parse(r#"[{"start_s":0}]"#).unwrap_err().contains("end_s"));
        assert!(parse(r#"{"x":1}"#).is_err());
        assert!(parse("3").is_err());
    }

    #[test]
    fn frame_range_is_relative_to_the_compared_range_and_clamped() {
        let n = Note {
            label: "n".into(),
            start_s: 1.0,
            end_s: 2.0,
        };
        assert_eq!(frame_range(&n, 100, 0, 1_000), (100, 200));
        assert_eq!(frame_range(&n, 100, 50, 1_000), (50, 150));
        assert_eq!(frame_range(&n, 100, 0, 150), (100, 150));
        assert_eq!(frame_range(&n, 100, 500, 1_000), (0, 0));
        assert_eq!(frame_range(&n, 100, 0, 50), (50, 50));
    }
}
