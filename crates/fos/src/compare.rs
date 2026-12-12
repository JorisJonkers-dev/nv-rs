//! Compares two saves form by form (docs/FOS_SAVES.md).
//!
//! The intended use is a save round trip: a translation-only run against a
//! migrated run. Change forms are keyed by the form id they stand for, so a
//! ref id whose array index moved still compares as the same form; global
//! data is keyed by its type. Nothing here writes a save or changes game
//! state, and the report holds only counts and booleans.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::{ChangeForm, RefId, Save};

/// What to leave out of a comparison. By default everything is compared:
/// the caller names the types it expects to differ (play time and the like).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Options {
    /// Global data types to skip, in either global data list.
    pub ignore_global_types: Vec<u32>,
    /// Save types of change forms to skip.
    pub ignore_form_types: Vec<u8>,
}

/// A change form's identity in a comparison. A ref id that resolves through
/// the save's form id array is keyed by that id; a created form or a ref id
/// that does not resolve is keyed by its raw value, tagged as unresolved.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Key {
    Resolved(u32),
    Unresolved(u32),
}

fn key(save: &Save<'_>, ref_id: RefId) -> Key {
    if ref_id.is_created() {
        return Key::Unresolved(ref_id.0);
    }
    match save.form_id(ref_id) {
        Some(id) => Key::Resolved(id),
        None => Key::Unresolved(ref_id.0),
    }
}

fn forms_by_key<'s, 'd>(
    save: &'s Save<'d>,
    options: &Options,
) -> BTreeMap<Key, Vec<&'s ChangeForm<'d>>> {
    let mut map: BTreeMap<Key, Vec<&ChangeForm<'d>>> = BTreeMap::new();
    for form in &save.change_forms {
        if options.ignore_form_types.contains(&form.save_type) {
            continue;
        }
        map.entry(key(save, form.ref_id)).or_default().push(form);
    }
    map
}

fn globals_by_kind<'s, 'd>(
    save: &'s Save<'d>,
    options: &Options,
) -> BTreeMap<u32, Vec<&'d [u8]>> {
    let mut map: BTreeMap<u32, Vec<&'d [u8]>> = BTreeMap::new();
    for entry in save.global_data_1.iter().chain(&save.global_data_2) {
        if options.ignore_global_types.contains(&entry.kind) {
            continue;
        }
        map.entry(entry.kind).or_default().push(entry.data);
    }
    map
}

fn forms_equal(a: &ChangeForm<'_>, b: &ChangeForm<'_>) -> bool {
    a.flags == b.flags
        && a.save_type == b.save_type
        && a.version == b.version
        && a.data == b.data
}

/// Counts from one comparison. Nothing here carries a form id, form data or
/// a plugin name: a caller can log the report without leaking save contents.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Report {
    /// Forms compared in the first save, after masking.
    pub forms_a: usize,
    /// Forms compared in the second save, after masking.
    pub forms_b: usize,
    /// Same key and identical flags, save type, version and data.
    pub matched: usize,
    /// Same key, but something differs.
    pub differing: usize,
    /// Forms with no counterpart in the second save.
    pub only_in_a: usize,
    /// Forms with no counterpart in the first save.
    pub only_in_b: usize,
    /// Global data types that differ, including those present in one save.
    pub globals_differing: usize,
    /// Whether the two plugin lists are identical.
    pub plugins_equal: bool,
}

impl Report {
    /// Whether nothing that was compared differs.
    pub fn ok(&self) -> bool {
        self.differing == 0
            && self.only_in_a == 0
            && self.only_in_b == 0
            && self.globals_differing == 0
            && self.plugins_equal
    }
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "forms_a={} forms_b={} matched={} differing={} only_in_a={} only_in_b={} \
             globals_differing={} plugins_equal={} ok={}",
            self.forms_a,
            self.forms_b,
            self.matched,
            self.differing,
            self.only_in_a,
            self.only_in_b,
            self.globals_differing,
            self.plugins_equal,
            self.ok()
        )
    }
}

/// Compares `a` against `b`, leaving out what `options` masks out.
pub fn compare(a: &Save<'_>, b: &Save<'_>, options: &Options) -> Report {
    let forms_a = forms_by_key(a, options);
    let forms_b = forms_by_key(b, options);
    let globals_a = globals_by_kind(a, options);
    let globals_b = globals_by_kind(b, options);

    let mut report = Report {
        forms_a: forms_a.values().map(|forms| forms.len()).sum(),
        forms_b: forms_b.values().map(|forms| forms.len()).sum(),
        matched: 0,
        differing: 0,
        only_in_a: 0,
        only_in_b: 0,
        globals_differing: 0,
        plugins_equal: a.plugins == b.plugins,
    };

    // BTreeMap and BTreeSet keep the walk in key order, never hash order.
    let keys: BTreeSet<Key> = forms_a.keys().chain(forms_b.keys()).cloned().collect();
    for key in keys {
        let a_forms = forms_a.get(&key);
        let b_forms = forms_b.get(&key);
        let count_a = a_forms.map_or(0, |forms| forms.len());
        let count_b = b_forms.map_or(0, |forms| forms.len());
        let common = count_a.min(count_b);
        if let (Some(a_forms), Some(b_forms)) = (a_forms, b_forms) {
            for (x, y) in a_forms.iter().zip(b_forms.iter()).take(common) {
                if forms_equal(x, y) {
                    report.matched += 1;
                } else {
                    report.differing += 1;
                }
            }
        }
        report.only_in_a += count_a - common;
        report.only_in_b += count_b - common;
    }

    let kinds: BTreeSet<u32> = globals_a
        .keys()
        .chain(globals_b.keys())
        .copied()
        .collect();
    for kind in kinds {
        let differs = match (globals_a.get(&kind), globals_b.get(&kind)) {
            (Some(x), Some(y)) => {
                x.len() != y.len() || x.iter().zip(y.iter()).any(|(p, q)| p != q)
            }
            (None, Some(_)) | (Some(_), None) => true,
            (None, None) => false,
        };
        if differs {
            report.globals_differing += 1;
        }
    }

    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::save_type as t;
    use crate::write::{Form, SaveWriter};

    fn writer(forms: Vec<Form>) -> SaveWriter {
        SaveWriter {
            forms,
            form_ids: vec![0x0010_0001, 0x0010_0002, 0x0100_0003],
            ..SaveWriter::default()
        }
    }

    fn compare_writers(a: &SaveWriter, b: &SaveWriter, options: &Options) -> Report {
        let (bytes_a, _) = a.build();
        let (bytes_b, _) = b.build();
        let save_a = Save::parse(&bytes_a).expect("save a");
        let save_b = Save::parse(&bytes_b).expect("save b");
        compare(&save_a, &save_b, options)
    }

    #[test]
    fn identical_saves_are_ok_and_byte_identical() {
        let a = writer(vec![
            Form::new(1, 0x1, t::INFO, vec![1, 2, 3]),
            Form::new(2, 0, t::REFR, vec![4, 5]),
        ]);
        let b = a.clone();
        assert_eq!(a.build().0, b.build().0);
        let report = compare_writers(&a, &b, &Options::default());
        assert_eq!(report.forms_a, 2);
        assert_eq!(report.forms_b, 2);
        assert_eq!(report.matched, 2);
        assert!(report.ok());
    }

    #[test]
    fn one_forms_data_differs() {
        let a = writer(vec![Form::new(1, 0, t::INFO, vec![1, 2, 3])]);
        let b = writer(vec![Form::new(1, 0, t::INFO, vec![1, 9, 3])]);
        let report = compare_writers(&a, &b, &Options::default());
        assert_eq!(report.differing, 1);
        assert_eq!(report.matched, 0);
        assert!(!report.ok());
    }

    #[test]
    fn one_forms_metadata_differs() {
        let base = Form::new(1, 0, t::INFO, vec![1]);
        let mut flags = base.clone();
        flags.flags = 0x8000_0000;
        let mut version = base.clone();
        version.version = 0x1A;
        let mut kind = base.clone();
        kind.save_type = t::QUST;
        for other in [flags, version, kind] {
            let report = compare_writers(
                &writer(vec![base.clone()]),
                &writer(vec![other]),
                &Options::default(),
            );
            assert_eq!(report.differing, 1);
            assert!(!report.ok());
        }
    }

    #[test]
    fn a_form_only_in_one_save() {
        let a = writer(vec![
            Form::new(1, 0, t::INFO, vec![1]),
            Form::new(2, 0, t::REFR, vec![2]),
        ]);
        let b = writer(vec![Form::new(1, 0, t::INFO, vec![1])]);
        let report = compare_writers(&a, &b, &Options::default());
        assert_eq!(report.only_in_a, 1);
        assert_eq!(report.only_in_b, 0);
        assert!(!report.ok());
        let report = compare_writers(&b, &a, &Options::default());
        assert_eq!(report.only_in_a, 0);
        assert_eq!(report.only_in_b, 1);
    }

    #[test]
    fn form_order_does_not_matter() {
        let make = |ids: &[u32]| {
            writer(
                ids.iter()
                    .map(|&id| Form::new(id, 0, t::REFR, vec![id as u8]))
                    .collect(),
            )
        };
        let report = compare_writers(&make(&[1, 2, 3]), &make(&[3, 1, 2]), &Options::default());
        assert_eq!(report.matched, 3);
        assert_eq!(report.differing, 0);
        assert!(report.ok());
    }

    #[test]
    fn keys_are_resolved_form_ids() {
        let a = SaveWriter {
            forms: vec![Form::new(1, 0, t::INFO, vec![7])],
            form_ids: vec![0x1000],
            ..SaveWriter::default()
        };
        let b = SaveWriter {
            forms: vec![Form::new(2, 0, t::INFO, vec![7])],
            form_ids: vec![0x9999, 0x1000],
            ..SaveWriter::default()
        };
        let report = compare_writers(&a, &b, &Options::default());
        assert_eq!(report.matched, 1);
        assert!(report.ok());
    }

    #[test]
    fn unresolved_ref_ids_use_their_raw_value() {
        let a = writer(vec![
            Form::new(0, 0, t::INFO, vec![1]),
            Form::new(99, 0, t::REFR, vec![2]),
        ]);
        let b = writer(vec![
            Form::new(0, 0, t::INFO, vec![1]),
            Form::new(99, 0, t::REFR, vec![2]),
        ]);
        let c = writer(vec![
            Form::new(0, 0, t::INFO, vec![1]),
            Form::new(98, 0, t::REFR, vec![2]),
        ]);
        let report = compare_writers(&a, &b, &Options::default());
        assert_eq!(report.matched, 2);
        assert!(report.ok());
        let report = compare_writers(&a, &c, &Options::default());
        assert_eq!(report.only_in_a, 1);
        assert_eq!(report.only_in_b, 1);
    }

    #[test]
    fn ignored_form_type_is_skipped() {
        let a = writer(vec![
            Form::new(1, 0, t::QUST, vec![1]),
            Form::new(2, 0, t::INFO, vec![9]),
        ]);
        let b = writer(vec![
            Form::new(1, 0, t::QUST, vec![2]),
            Form::new(2, 0, t::INFO, vec![9]),
        ]);
        assert_eq!(compare_writers(&a, &b, &Options::default()).differing, 1);
        let options = Options {
            ignore_form_types: vec![t::QUST],
            ..Options::default()
        };
        let report = compare_writers(&a, &b, &options);
        assert_eq!(report.forms_a, 1);
        assert_eq!(report.forms_b, 1);
        assert_eq!(report.matched, 1);
        assert!(report.ok());
    }

    #[test]
    fn ignored_global_type_is_skipped() {
        let make = |data: Vec<u8>| SaveWriter {
            global_data_1: vec![(3, data), (0, vec![7])],
            ..writer(Vec::new())
        };
        let a = make(vec![1, 2, 3]);
        let b = make(vec![9, 2, 3]);
        assert_eq!(
            compare_writers(&a, &b, &Options::default()).globals_differing,
            1
        );
        let options = Options {
            ignore_global_types: vec![3],
            ..Options::default()
        };
        let report = compare_writers(&a, &b, &options);
        assert_eq!(report.globals_differing, 0);
        assert!(report.ok());
    }

    #[test]
    fn global_type_in_only_one_save_is_counted() {
        let a = SaveWriter {
            global_data_1: vec![(4, vec![1])],
            ..writer(Vec::new())
        };
        let b = writer(Vec::new());
        let report = compare_writers(&a, &b, &Options::default());
        assert_eq!(report.globals_differing, 1);
        assert!(!report.ok());
    }

    #[test]
    fn plugins_differ() {
        let a = writer(Vec::new());
        let mut b = a.clone();
        b.plugins.push("DeadMoney.esm".into());
        let report = compare_writers(&a, &b, &Options::default());
        assert!(!report.plugins_equal);
        assert!(!report.ok());
        assert!(compare_writers(&a, &a, &Options::default()).plugins_equal);
    }

    #[test]
    fn duplicate_keys_compare_in_file_order() {
        let a = writer(vec![
            Form::new(1, 0, t::INFO, vec![1]),
            Form::new(1, 0, t::INFO, vec![2]),
        ]);
        let b = writer(vec![Form::new(1, 0, t::INFO, vec![1])]);
        let report = compare_writers(&a, &b, &Options::default());
        assert_eq!(report.forms_a, 2);
        assert_eq!(report.forms_b, 1);
        assert_eq!(report.matched, 1);
        assert_eq!(report.only_in_a, 1);
        assert!(!report.ok());

        let c = writer(vec![
            Form::new(1, 0, t::INFO, vec![2]),
            Form::new(1, 0, t::INFO, vec![1]),
        ]);
        let report = compare_writers(&a, &c, &Options::default());
        assert_eq!(report.differing, 2);
        assert_eq!(report.only_in_a, 0);
        assert_eq!(report.only_in_b, 0);
    }

    #[test]
    fn display_line_has_no_form_contents() {
        let secret = b"TOP_SECRET_FORM_PAYLOAD_4242";
        let a = writer(vec![Form::new(1, 0, t::INFO, secret.to_vec())]);
        let b = writer(vec![Form::new(1, 0, t::INFO, vec![0])]);
        let line = compare_writers(&a, &b, &Options::default()).to_string();
        assert!(!line.contains('\n'));
        assert!(!line.contains("TOP_SECRET"));
        assert!(!line.contains("FalloutNV"));
        assert!(line.contains("differing=1"), "{line}");
        for name in [
            "forms_a",
            "forms_b",
            "matched",
            "differing",
            "only_in_a",
            "only_in_b",
            "globals_differing",
            "plugins_equal",
        ] {
            assert!(line.contains(name), "{line}");
        }
    }
}
