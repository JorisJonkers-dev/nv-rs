// SPDX-License-Identifier: GPL-3.0-only
//! The coverage catalogue's numbers (docs/fork/CATALOGUE.md), read from the report tally writes on
//! `fork` (`docs/fork/coverage/tally-report.json`, schema `tally-report.v1`). The extender and
//! feature bars draw their tested part from it: a command or capability counts as tested when a
//! test tagged with it passed on Linux, Windows and macOS (tally's *covered*).

use crate::json::{self, Value};

/// Where the report lives, relative to the repository root.
pub const REPORT: &str = "docs/fork/coverage/tally-report.json";

/// One group of the report: its items and how many of them are built and covered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub id: String,
    pub total: usize,
    pub implemented: usize,
    pub passing: usize,
    pub covered: usize,
}

/// The tally group of an extender of `extenders::SHOWN` (`jip-ln` is `extenders.jip_ln`).
pub fn extender_group(id: &str) -> String {
    format!("extenders.{}", id.replace('-', "_"))
}

/// The tally group of the graphics plan's capabilities.
pub const FEATURES_GROUP: &str = "gfx.features";

/// Every group of a report.
pub fn read(text: &str) -> Result<Vec<Group>, String> {
    let v = json::parse(text)?;
    if v.get("schema").and_then(Value::as_str) != Some("tally-report.v1") {
        return Err(format!("{REPORT}: not a tally-report.v1"));
    }
    let mut out = Vec::new();
    for a in v.get("areas").map(Value::as_arr).unwrap_or(&[]) {
        for g in a.get("groups").map(Value::as_arr).unwrap_or(&[]) {
            let id = g
                .get("id")
                .and_then(Value::as_str)
                .ok_or_else(|| format!("{REPORT}: a group without an id"))?;
            let n = |k: &str| {
                g.get("counts")
                    .and_then(|c| c.get(k))
                    .and_then(Value::as_u64)
                    .map(|x| x as usize)
                    .ok_or_else(|| format!("{REPORT}: {id} has no count {k}"))
            };
            let group = Group {
                id: id.to_string(),
                total: n("total")?,
                implemented: n("implemented")?,
                passing: n("passing")?,
                covered: n("covered")?,
            };
            if group.covered > group.implemented || group.implemented > group.total {
                return Err(format!(
                    "{REPORT}: {id} counts more covered than built or more built than in total"
                ));
            }
            out.push(group);
        }
    }
    if out.is_empty() {
        return Err(format!("{REPORT}: no group"));
    }
    Ok(out)
}

/// The group named `id`, or an error naming the report.
pub fn group<'a>(groups: &'a [Group], id: &str) -> Result<&'a Group, String> {
    groups
        .iter()
        .find(|g| g.id == id)
        .ok_or_else(|| format!("{REPORT}: no group {id}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const REPORT_TEXT: &str = r#"{"schema": "tally-report.v1", "areas": [
      {"id": "extenders", "groups": [
        {"id": "extenders.jip_ln", "counts": {"total": 10, "implemented": 9, "passing": 7, "covered": 5}}]},
      {"id": "gfx", "groups": [
        {"id": "gfx.features", "counts": {"total": 4, "implemented": 2, "passing": 1, "covered": 0}}]}]}"#;

    #[test]
    fn reads_every_group_with_its_counts() {
        let g = read(REPORT_TEXT).unwrap();
        assert_eq!(
            group(&g, &extender_group("jip-ln")).unwrap(),
            &Group {
                id: "extenders.jip_ln".into(),
                total: 10,
                implemented: 9,
                passing: 7,
                covered: 5
            }
        );
        assert_eq!(group(&g, FEATURES_GROUP).unwrap().implemented, 2);
        assert!(group(&g, "extenders.xnvse").is_err());
    }

    #[test]
    fn refuses_another_schema_and_impossible_counts() {
        assert!(read(&REPORT_TEXT.replace("tally-report.v1", "tally-report.v2")).is_err());
        assert!(read(&REPORT_TEXT.replace("\"covered\": 5", "\"covered\": 10")).is_err());
        assert!(read(&REPORT_TEXT.replace("\"total\": 4", "\"total\": 1")).is_err());
        assert!(read(&REPORT_TEXT.replace("\"passing\": 7, ", "")).is_err());
    }
}
