//! The merge of an upstream-owned table with the fork's rows (docs/fork/DIVERGENCE.md, "Fork rows of
//! upstream tables"). Also compiled into the build script (`#[path]`), so the program and the tools
//! read one rule.
//!
//! A table is lines; a row is a line that is not empty and does not start with `#`, its key the
//! field after the first tab (the second column). A fragment holds the fork's rows of one topic:
//!
//! * a row whose key the table already has replaces that row where it is;
//! * any other row is new: it goes after the row named by the last `#after<TAB>KEY` line above it,
//!   or, with a new row before it since that line, after that row. A new row with no `#after` line
//!   above it is an error;
//! * other `#` lines and empty lines are notes.
//!
//! "After KEY" means after KEY and after the rows fragments already put directly behind it, so two
//! fragments that name the same row keep their files' order. Fragments are read in the order given
//! (sorted file names); a group whose `#after` row is not there yet (it comes from a later fragment)
//! waits until it is, and a row nothing provides is an error. Line ends come out as `\n`.

/// One group of a fragment: the rows after one `#after` line (or the replacing rows before any).
struct Group<'a> {
    source: &'a str,
    after: Option<&'a str>,
    rows: Vec<&'a str>,
}

fn key(line: &str) -> Option<&str> {
    if line.trim().is_empty() || line.starts_with('#') {
        return None;
    }
    line.split('\t').nth(1)
}

/// `base` with the rows of `fragments` (name, text) merged in, in order.
pub fn merge(base: &str, fragments: &[(&str, &str)]) -> Result<String, String> {
    // Each line of the result, and whether a fragment inserted it (a replaced row keeps its place's mark).
    let mut lines: Vec<(String, bool)> = base
        .lines()
        .map(|l| (l.trim_end_matches('\r').to_string(), false))
        .collect();
    let mut groups = Vec::new();
    for (source, text) in fragments {
        let mut group = Group {
            source,
            after: None,
            rows: Vec::new(),
        };
        for line in text.lines().map(|l| l.trim_end_matches('\r')) {
            if let Some(after) = line.strip_prefix("#after\t") {
                groups.push(group);
                group = Group {
                    source,
                    after: Some(after.trim()),
                    rows: Vec::new(),
                };
            } else if key(line).is_some() {
                group.rows.push(line);
            } else if !line.starts_with('#') && !line.trim().is_empty() {
                return Err(format!("{source}: `{line}` has no key (no tab)"));
            }
        }
        groups.push(group);
    }
    let find =
        |lines: &[(String, bool)], k: &str| lines.iter().position(|(l, _)| key(l) == Some(k));
    let mut waiting: Vec<Group> = groups.into_iter().filter(|g| !g.rows.is_empty()).collect();
    while !waiting.is_empty() {
        let before = waiting.len();
        let mut still = Vec::new();
        for group in waiting {
            if let Some(after) = group.after {
                if find(&lines, after).is_none() {
                    still.push(group);
                    continue;
                }
            }
            let mut at = None;
            if let Some(after) = group.after {
                let mut i = find(&lines, after).unwrap() + 1;
                while i < lines.len() && lines[i].1 {
                    i += 1;
                }
                at = Some(i);
            }
            for row in &group.rows {
                let k = key(row).unwrap();
                if let Some(i) = find(&lines, k) {
                    lines[i].0 = row.to_string();
                } else if let Some(i) = at {
                    lines.insert(i, (row.to_string(), true));
                    at = Some(i + 1);
                } else {
                    return Err(format!(
                        "{}: the new row {k} has no `#after<TAB>KEY` line above it",
                        group.source
                    ));
                }
            }
        }
        if still.len() == before {
            let names: Vec<String> = still
                .iter()
                .map(|g| format!("{} (after {})", g.source, g.after.unwrap_or("")))
                .collect();
            return Err(format!("no row to put these after: {}", names.join(", ")));
        }
        waiting = still;
    }
    let mut out = String::new();
    for (line, _) in &lines {
        out.push_str(line);
        out.push('\n');
    }
    Ok(out)
}

/// The rows (key, label, text) of the launcher's plain-text fragments: one row per line, three fields by tabs;
/// `#` lines and empty lines are notes.
pub fn plain_rows(fragments: &[(&str, &str)]) -> Result<Vec<[String; 3]>, String> {
    let mut rows = Vec::new();
    for (source, text) in fragments {
        for line in text.lines().map(|l| l.trim_end_matches('\r')) {
            if line.trim().is_empty() || line.starts_with('#') {
                continue;
            }
            let f: Vec<&str> = line.split('\t').collect();
            let [k, l, t] = f[..] else {
                return Err(format!("{source}: `{line}` is not key, label and text"));
            };
            rows.push([k.to_string(), l.to_string(), t.to_string()]);
        }
    }
    Ok(rows)
}
