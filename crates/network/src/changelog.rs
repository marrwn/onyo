//! CHANGELOG.md parsing and version comparison.

#[derive(Debug, PartialEq)]
pub struct Entry {
    pub title: String,
    pub lines: Vec<String>,
}

/// Each `## ` heading starts a version; text before the first one is ignored.
/// The changelog built into this version.
pub fn changelog() -> Vec<Entry> {
    parse_changelog(include_str!("../../../CHANGELOG.md"))
}

fn parse_changelog(text: &str) -> Vec<Entry> {
    let mut entries: Vec<Entry> = Vec::new();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if let Some(title) = line.strip_prefix("## ") {
            entries.push(Entry {
                title: title.to_string(),
                lines: Vec::new(),
            });
        } else if let Some(entry) = entries.last_mut() {
            entry.lines.push(line.to_string());
        }
    }
    entries
}

fn parts(v: &str) -> Option<[u64; 3]> {
    let mut it = v.trim().trim_start_matches('v').split('.');
    let out = [
        it.next()?.parse().ok()?,
        it.next()?.parse().ok()?,
        it.next()?.parse().ok()?,
    ];
    it.next().is_none().then_some(out)
}

/// True if `candidate` is a later X.Y.Z than `current`. Anything else is false.
pub fn is_newer(candidate: &str, current: &str) -> bool {
    matches!((parts(candidate), parts(current)), (Some(a), Some(b)) if a > b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_as_numbers() {
        assert!(is_newer("v0.10.0", "0.9.9"));
        assert!(!is_newer("1.0.0", "1.0.0"));
        assert!(!is_newer("nightly", "1.0.0"));
    }

    #[test]
    fn splits_by_version_heading() {
        let e = parse_changelog("# Log\n\n## 0.2.0\n- b\n## 0.1.0\n- a\n");
        assert_eq!(e.len(), 2);
        assert_eq!(e[0].title, "0.2.0");
        assert_eq!(e[1].lines, ["- a"]);
    }
}
