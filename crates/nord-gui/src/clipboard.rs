//! Cross-platform clipboard helpers for pasting file paths when a DAW host intercepts `Ctrl+V`.

/// Reads plain text from the system clipboard.
pub fn read_text() -> Option<String> {
    let mut cb = arboard::Clipboard::new().ok()?;
    let text = cb.get_text().ok()?;
    (!text.trim().is_empty()).then_some(text)
}

/// Normalizes a pasted file path: takes the first non-empty trimmed line and strips matching
/// surrounding single or double quotes (Windows Explorer "Copy as path" wraps paths in `"`).
pub fn clean_pasted_path(raw: &str) -> String {
    let line = raw
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("");
    let stripped = if (line.starts_with('"') && line.ends_with('"') && line.len() >= 2)
        || (line.starts_with('\'') && line.ends_with('\'') && line.len() >= 2)
    {
        &line[1..line.len() - 1]
    } else {
        line
    };
    stripped.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_pasted_path_strips_quotes_whitespace_and_extra_lines() {
        assert_eq!(
            clean_pasted_path(r#"  "C:\Users\Test\Nord Stage 4.ns4b"  "#),
            r"C:\Users\Test\Nord Stage 4.ns4b"
        );
        assert_eq!(
            clean_pasted_path("'/Volumes/Audio/Update Nord Stage 4 OS v1.66.dmg'\r\nsecond line"),
            "/Volumes/Audio/Update Nord Stage 4 OS v1.66.dmg"
        );
        assert_eq!(
            clean_pasted_path("\r\n   C:\\OS\\Update.exe\r\n"),
            r"C:\OS\Update.exe"
        );
        assert_eq!(clean_pasted_path("   \r\n  "), "");
        assert_eq!(clean_pasted_path("\"\""), "");
    }
}
