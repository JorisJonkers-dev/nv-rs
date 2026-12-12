// SPDX-License-Identifier: GPL-3.0-only
//! The override folder's read over a stand-in game: folders, files, archives, mods and forms.

use super::*;
use std::collections::BTreeMap;

#[derive(Default)]
struct Fake {
    /// Every file and folder by its path (folders end in `\`), with a file's bytes.
    tree: BTreeMap<Vec<u8>, Vec<u8>>,
    archives: BTreeMap<Vec<u8>, Vec<Vec<u8>>>,
    mods: Vec<(&'static str, u32)>,
    forms: Vec<u32>,
    lists: BTreeMap<u32, Vec<u32>>,
}

impl Fake {
    fn file(&mut self, path: &str, bytes: &str) {
        let path = path.as_bytes().to_vec();
        let mut at = 0;
        while let Some(i) = path[at..].iter().position(|&b| b == b'\\') {
            at += i + 1;
            self.tree.insert(path[..at].to_vec(), Vec::new());
        }
        self.tree.insert(path, bytes.as_bytes().to_vec());
    }
}

impl Host for Fake {
    fn entries(&mut self, dir: &[u8]) -> Vec<Entry> {
        let mut prefix = dir.to_vec();
        prefix.push(b'\\');
        let mut out: Vec<Entry> = Vec::new();
        for path in self.tree.keys() {
            let Some(rest) = path.strip_prefix(&prefix[..]) else {
                continue;
            };
            let (name, is_dir) = match rest.iter().position(|&b| b == b'\\') {
                Some(i) if i + 1 == rest.len() => (&rest[..i], true),
                Some(_) => continue,
                None => (rest, false),
            };
            if !name.is_empty() {
                out.push(Entry {
                    name: name.to_vec(),
                    is_dir,
                });
            }
        }
        // Not sorted: the read sorts.
        out.reverse();
        out
    }

    fn read(&mut self, path: &[u8]) -> Option<Vec<u8>> {
        self.tree.get(path).cloned()
    }

    fn archive_kfs(&mut self, folder: &[u8]) -> Vec<Vec<u8>> {
        self.archives.get(folder).cloned().unwrap_or_default()
    }

    fn mod_index(&mut self, name: &[u8]) -> Option<u32> {
        self.mods
            .iter()
            .find(|(n, _)| n.as_bytes().eq_ignore_ascii_case(name))
            .map(|&(_, i)| i)
    }

    fn form_exists(&mut self, id: u32) -> bool {
        self.forms.contains(&id) || self.lists.contains_key(&id)
    }

    fn list_members(&mut self, id: u32) -> Option<Vec<u32>> {
        self.lists.get(&id).cloned()
    }
}

fn batches(scan: &Scan) -> Vec<(Ident, Vec<String>)> {
    scan.batches
        .iter()
        .map(|(s, f)| {
            (
                s.ident(),
                f.iter()
                    .map(|f| {
                        format!(
                            "{}{}",
                            if f.first_person { "1st:" } else { "" },
                            String::from_utf8_lossy(&f.path)
                        )
                    })
                    .collect(),
            )
        })
        .collect()
}

const R: &str = "Data\\Meshes\\AnimGroupOverride";

/// A loaded mod's folder: its `_male` and `_1stperson` files for the mod's actors (files directly
/// in a folder before those below it), then each form folder's for the form, its mod index
/// replaced by the load order's; a form list for each of its forms. A mod that is not loaded and
/// a folder that names no form are left out (the second reported).
#[test]
fn mod_folders_register_for_the_mod_and_its_forms() {
    let mut f = Fake {
        mods: vec![("Weapons.esp", 5)],
        forms: vec![0x0500_0abc, 0x0500_0001, 0x0500_0002],
        ..Fake::default()
    };
    f.lists
        .insert(0x0500_0def, vec![0x0500_0001, 0, 0x0500_0002]);
    f.file(&format!("{R}\\Weapons.esp\\_male\\mod1\\idle.kf"), "");
    f.file(&format!("{R}\\Weapons.esp\\_male\\Idle.kf"), "");
    f.file(&format!("{R}\\Weapons.esp\\_1stperson\\aim.kf"), "");
    f.file(&format!("{R}\\Weapons.esp\\_other\\x.kf"), "");
    f.file(&format!("{R}\\Weapons.esp\\FF000ABC\\_male\\w.kf"), "");
    f.file(&format!("{R}\\Weapons.esp\\00000DEF\\_male\\l.kf"), "");
    f.file(&format!("{R}\\Weapons.esp\\nothex\\_male\\n.kf"), "");
    f.file(&format!("{R}\\Missing.esp\\_male\\m.kf"), "");
    let scan = scan(&mut f);
    let w = "AnimGroupOverride\\Weapons.esp";
    assert_eq!(
        batches(&scan),
        [
            (
                Ident::module(5),
                vec![
                    format!("1st:{w}\\_1stperson\\aim.kf"),
                    format!("{w}\\_male\\Idle.kf"),
                    format!("{w}\\_male\\mod1\\idle.kf"),
                ]
            ),
            (
                Ident::form(0x0500_0001),
                vec![format!("{w}\\00000DEF\\_male\\l.kf")]
            ),
            (
                Ident::form(0x0500_0002),
                vec![format!("{w}\\00000DEF\\_male\\l.kf")]
            ),
            (
                Ident::form(0x0500_0abc),
                vec![format!("{w}\\FF000ABC\\_male\\w.kf")]
            ),
        ]
    );
    assert_eq!(scan.problems.len(), 1);
    let (_, origin) = (
        &scan.batches[3].0,
        scan.batches[3].0.origin.clone().unwrap(),
    );
    assert_eq!(origin.name, b"Weapons.esp\\FF000ABC");
    assert!(scan.batches[0].0.keep_condition);
}

/// JSON entries in priority order (stable): a mod's forms, or every actor; the condition, poll
/// and match flags go with them; the archived files come before the loose ones. An entry of a mod
/// that is not loaded or with a bad form id is skipped; a type error stops the rest of its file.
#[test]
fn json_files_name_folders_for_forms_or_everyone() {
    let mut f = Fake {
        mods: vec![("Mod.esp", 3)],
        forms: vec![0x0300_0010],
        ..Fake::default()
    };
    f.file(
        &format!("{R}\\a.json"),
        r#"[
            {"mod": "Mod.esp", "form": ["10"], "folder": "/Gun", "priority": 2},
            {"folder": "Every", "condition": "IsFemale", "pollCondition": true, "matchBaseAnimGroup": true, "priority": 1},
            {"mod": "Gone.esp", "folder": "x"},
            {"mod": "Mod.esp", "form": "zz", "folder": "x"},
            {"folder": "Late", "priority": "high"},
            {"folder": "Never"}
        ]"#,
    );
    f.file(&format!("{R}\\b.json"), "{\"not\": \"an array\"}");
    f.file(&format!("{R}\\Gun\\_male\\idle.kf"), "");
    f.file(&format!("{R}\\Every\\_male\\idle.kf"), "");
    f.archives.insert(
        b"animgroupoverride\\gun\\_male".to_vec(),
        vec![b"animgroupoverride\\gun\\_male\\aim.kf".to_vec()],
    );
    let scan = scan(&mut f);
    assert_eq!(
        batches(&scan),
        [
            (
                Ident::EVERYONE,
                vec!["AnimGroupOverride\\Every\\_male\\idle.kf".to_string()]
            ),
            (
                Ident::form(0x0300_0010),
                vec!["animgroupoverride\\gun\\_male\\aim.kf".to_string()]
            ),
            (
                Ident::form(0x0300_0010),
                vec!["AnimGroupOverride\\Gun\\_male\\idle.kf".to_string()]
            ),
        ]
    );
    let every = &scan.batches[0].0;
    assert_eq!(every.condition_text, b"IsFemale");
    assert!(every.poll && every.match_base && every.keep_condition);
    let origin = every.origin.clone().unwrap();
    assert_eq!(
        (origin.json_file, origin.json_priority),
        (b"a.json".to_vec(), 1)
    );
    assert_eq!(scan.problems.len(), 2, "the type error and the object");
}

/// No folder, nothing; an archive in the folder is reported, not read.
#[test]
fn an_empty_or_missing_folder_registers_nothing() {
    let mut f = Fake::default();
    assert!(scan(&mut f).batches.is_empty());
    f.file(&format!("{R}\\anims.bsa"), "");
    let s = scan(&mut f);
    assert!(s.batches.is_empty());
    assert_eq!(s.problems.len(), 1);
}
