// SPDX-License-Identifier: GPL-3.0-only
//! Which capabilities of the graphics plan each built-in setting implements: the plan's ids are the
//! rows of `docs/fork/graphics-features.tsv`. The engine-features progress bar
//! (`scripts/fork/progress`, docs/fork/PROGRESS.md) counts a capability as done when a setting
//! here declares it and a test names that setting. A new setting that implements a capability adds
//! its row to the `ATLAS` of its module's file in the same pull request; the tests below refuse a key that is no setting and an id
//! the plan does not list.

/// (`module.setting`, the plan's capability ids it implements), gathered from the modules' files
/// (`builtin/<module>.rs`, `builtin/post/<setting>.rs`, each a `pub const ATLAS`).
pub fn rows() -> Vec<(&'static str, &'static [&'static str])> {
    crate::builtin::atlas()
}

#[cfg(test)]
mod tests {
    use super::rows;
    use std::collections::BTreeSet;

    const PLAN: &str = include_str!("../../../docs/fork/graphics-features.tsv");

    #[test]
    fn every_declared_key_is_a_built_in_setting() {
        let keys: BTreeSet<String> = crate::builtin::specs()
            .iter()
            .flat_map(|m| {
                m.settings
                    .iter()
                    .map(move |s| format!("{}.{}", m.id, s.key))
            })
            .collect();
        for (key, _) in rows() {
            assert!(keys.contains(key), "{key} is no built-in setting");
        }
    }

    #[test]
    fn every_declared_id_is_in_the_plan_once() {
        let ids: BTreeSet<&str> = PLAN
            .lines()
            .filter(|l| !l.starts_with('#') && !l.starts_with("id\t") && !l.is_empty())
            .map(|l| l.split('\t').next().unwrap_or(""))
            .collect();
        assert!(ids.len() > 50, "the plan reads as {} rows", ids.len());
        let mut keys = BTreeSet::new();
        for (key, declared) in rows() {
            assert!(keys.insert(key), "{key} is declared twice");
            assert!(!declared.is_empty(), "{key} declares nothing");
            for id in declared {
                assert!(
                    ids.contains(id),
                    "{key} declares {id}, which the plan does not list"
                );
            }
        }
    }

    /// The coverage catalogue's graphics items (`.fork/catalogue/gfx/features.toml`) are made from the
    /// atlas: every capability a setting declares is an item `implemented` (`partial` when a module lists it
    /// in its `PARTIAL`), titled as in the
    /// catalogue's reference list, in that list's order; nothing else is an item (the rest stay
    /// `missing`, the group's default). `NV_BLESS=1 cargo test -p fork-gfx the_catalogue_s_graphics`
    /// writes the items.
    #[test]
    fn the_catalogue_s_graphics_items_are_the_atlas_s() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let reference =
            std::fs::read_to_string(root.join(".fork/catalogue/ref/graphics_features.tsv"))
                .unwrap();
        let declared: BTreeSet<String> = rows()
            .iter()
            .flat_map(|(_, ids)| ids.iter().map(|id| id.replace('-', "_")))
            .collect();
        let partial: BTreeSet<String> = crate::builtin::partial()
            .iter()
            .map(|id| id.replace('-', "_"))
            .collect();
        assert!(
            partial.is_subset(&declared),
            "a partial capability is declared"
        );
        let mut items = String::new();
        let mut listed = BTreeSet::new();
        for line in reference.lines().skip(1) {
            let mut f = line.split('\t');
            let (Some(id), Some(title)) = (f.next(), f.next()) else {
                continue;
            };
            if declared.contains(id) {
                listed.insert(id.to_string());
                let status = if partial.contains(id) {
                    "partial"
                } else {
                    "implemented"
                };
                items.push_str(&format!(
                    "\n[[item]]\nid = \"{id}\"\ntitle = \"{title}\"\nstatus = \"{status}\"\n"
                ));
            }
        }
        assert_eq!(
            listed, declared,
            "every declared capability is in the catalogue's reference list"
        );
        let path = root.join(".fork/catalogue/gfx/features.toml");
        let file = std::fs::read_to_string(&path).unwrap();
        let head = &file[..file.find("\n[[item]]").unwrap_or(file.len())];
        let want = format!("{head}{items}");
        if file != want {
            if std::env::var_os("NV_BLESS").is_some() {
                std::fs::write(&path, want).unwrap();
            } else {
                panic!("the catalogue's graphics items are not the atlas's: NV_BLESS=1 cargo test -p fork-gfx the_catalogue_s_graphics");
            }
        }
    }
}
