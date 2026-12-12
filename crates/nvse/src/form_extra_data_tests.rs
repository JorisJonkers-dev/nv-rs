//! Tests of the form extra data store, with a plugin's data objects made in the test (a vtable
//! of small test functions); each against the xNVSE 6.4.9 source it translates.

use super::*;
use std::cell::RefCell;

const AREA: u32 = 0x0200_0000;
const VTABLE: u32 = AREA + 0x100;
const GET_NAME_FN: u32 = AREA + 0xf00;
const GET_VERSION_FN: u32 = AREA + 0xf10;
const ON_REMOVAL_FN: u32 = AREA + 0xf20;
const DELETE_THIS_FN: u32 = AREA + 0xf30;
const FORM: u32 = AREA + 0x3000;
const OTHER_FORM: u32 = AREA + 0x3100;
const TEXT: u32 = AREA + 0x2000;

thread_local! {
    static LOG: RefCell<Vec<(&'static str, Vec<u32>)>> = const { RefCell::new(Vec::new()) };
}

fn calls_made() -> Vec<(&'static str, Vec<u32>)> {
    LOG.with(|l| l.borrow_mut().drain(..).collect())
}

fn eax(v: u32) -> Ret {
    Ret {
        eax: v,
        ..Ret::default()
    }
}

/// `GetName`: the `NiFixedString` the test keeps at `+0x10`.
fn get_name(_: &mut Engine, a: &[u32]) -> Ret {
    eax(a[0] + 0x10)
}
fn get_version(e: &mut Engine, a: &[u32]) -> Ret {
    eax(e.mem.u32(a[0] + 0x14))
}
fn on_removal(_: &mut Engine, a: &[u32]) -> Ret {
    LOG.with(|l| l.borrow_mut().push(("OnRemoval", a[..3].to_vec())));
    eax(1)
}
fn delete_this(_: &mut Engine, a: &[u32]) -> Ret {
    LOG.with(|l| l.borrow_mut().push(("DeleteThis", vec![a[0]])));
    eax(0)
}

/// The plugin host's part: a `thiscall` as the engine's call with `this` first.
fn this_call(e: &mut Engine, func: u32, this: u32, args: &[u32]) -> Option<u32> {
    let mut words = vec![this];
    words.extend_from_slice(args);
    Some(e.call(func, &words).eax)
}

fn engine() -> Engine {
    LOG.with(|l| l.borrow_mut().clear());
    let mut e = Engine::new();
    e.map(AREA, 0x1_0000);
    for (f, at) in [
        (get_name as fn(&mut Engine, &[u32]) -> Ret, GET_NAME_FN),
        (get_version, GET_VERSION_FN),
        (on_removal, ON_REMOVAL_FN),
        (delete_this, DELETE_THIS_FN),
    ] {
        e.register(at, f);
    }
    for (slot, f) in [
        (DELETE_THIS, DELETE_THIS_FN),
        (GET_NAME, GET_NAME_FN),
        (GET_VERSION, GET_VERSION_FN),
        (ON_REMOVAL, ON_REMOVAL_FN),
    ] {
        e.mem.set_u32(VTABLE + slot, f);
    }
    install(&mut e);
    set_calls(&mut e, Calls { this_call });
    e
}

/// A text in guest memory (the `n`th).
fn text(e: &mut Engine, n: u32, s: &str) -> u32 {
    let at = TEXT + 0x40 * n;
    let mut b = s.as_bytes().to_vec();
    b.push(0);
    e.mem.write(at, &b);
    at
}

/// A current-kind data object (the `n`th) named by the handle `name`, of `version`.
fn data(e: &mut Engine, n: u32, name: u32, version: u32) -> u32 {
    let at = AREA + 0x1000 + 0x40 * n;
    e.mem.set_u32(at, VTABLE);
    e.mem.set_u32(at + 0x10, name);
    e.mem.set_u32(at + 0x14, version);
    at
}

fn count(e: &Engine, obj: u32) -> u32 {
    e.mem.u32(obj + REF_COUNT)
}

/// `FormExtraDataMap::AddData` and `Get`: one name per form, held once; `Get` by text compares
/// the characters (`NiFixedString == const char*`); a later version and a nameless one are
/// refused (`FormExtraDataManager::Add`).
#[test]
fn data_is_added_once_per_name_and_found_by_its_text() {
    let mut e = engine();
    let name = text(&mut e, 0, "Light");
    let same_text = text(&mut e, 1, "Light");
    let a = data(&mut e, 0, name, 1);
    let twin = data(&mut e, 1, name, 1);
    let t0 = text(&mut e, 2, "Newer");
    let newer = data(&mut e, 2, t0, 2);
    let nameless = data(&mut e, 3, 0, 1);
    assert!(add(&mut e, FORM, a, false));
    assert_eq!(count(&e, a), 1, "held by the map");
    assert!(!add(&mut e, FORM, twin, false), "the name is there");
    assert!(!add(&mut e, FORM, newer, false), "version 2");
    assert!(!add(&mut e, FORM, nameless, false));
    assert!(!add(&mut e, 0, a, false));
    assert!(add(&mut e, OTHER_FORM, twin, false), "another form");
    assert_eq!(get(&mut e, FORM, same_text, false), a);
    let t1 = text(&mut e, 3, "light");
    assert_eq!(get(&mut e, FORM, t1, false), 0, "case counts");
    assert_eq!(
        get(&mut e, FORM, name, true),
        0,
        "the legacy map is another"
    );
    assert!(calls_made().is_empty());
}

/// `GetAll`: the count with no array; with one, `NiPointer`s written (each held).
#[test]
fn get_all_counts_then_fills_held_pointers() {
    let mut e = engine();
    let t2 = text(&mut e, 0, "A");
    let a = data(&mut e, 0, t2, 1);
    let t3 = text(&mut e, 1, "B");
    let b = data(&mut e, 1, t3, 1);
    add(&mut e, FORM, a, false);
    add(&mut e, FORM, b, false);
    assert_eq!(get_all(&mut e, FORM, 0, false), 2);
    let out = AREA + 0x4000;
    assert_eq!(get_all(&mut e, FORM, out, false), 2);
    assert_eq!([e.mem.u32(out), e.mem.u32(out + 4)], [a, b]);
    assert_eq!([count(&e, a), count(&e, b)], [2, 2]);
    assert_eq!(get_all(&mut e, OTHER_FORM, out, false), 0);
}

/// `RemoveByName` and `RemoveByPtr`: the data leaves the form, is told (`kManualRequest`) and
/// released; the plugin's `DeleteThis` runs when nothing else holds it.
#[test]
fn removal_tells_the_data_and_releases_it() {
    let mut e = engine();
    let t4 = text(&mut e, 0, "A");
    let a = data(&mut e, 0, t4, 1);
    let t5 = text(&mut e, 1, "B");
    let b = data(&mut e, 1, t5, 1);
    add(&mut e, FORM, a, false);
    add(&mut e, FORM, b, false);
    let by_text = text(&mut e, 2, "A");
    assert!(remove_by_name(&mut e, FORM, by_text, false));
    assert_eq!(
        calls_made(),
        [("OnRemoval", vec![a, FORM, 0]), ("DeleteThis", vec![a])]
    );
    assert!(!remove_by_name(&mut e, FORM, by_text, false), "gone");
    // Held by the plugin too: told, released, not deleted.
    hold(&mut e, b);
    assert!(!remove_by_ptr(&mut e, OTHER_FORM, b, false));
    assert!(remove_by_ptr(&mut e, FORM, b, false));
    assert_eq!(calls_made(), [("OnRemoval", vec![b, FORM, 0])]);
    assert_eq!(count(&e, b), 1);
    assert_eq!(get_all(&mut e, FORM, 0, false), 0);
}

/// `Hooks::RemoveForm` on the two seams: a destroyed form's data told `kFormDeletion`, a trashed
/// reference's `kTrashedReference`; legacy data released without a notice.
#[test]
fn a_form_that_goes_takes_its_data_along() {
    let mut e = engine();
    // The call sites over stand-ins of the functions they wrap.
    fn nothing(_: &mut Engine, _: &[u32]) -> Ret {
        Ret::default()
    }
    e.register(0x0045_12a0, nothing);
    crate::call_sites::install(&mut e);
    let t6 = text(&mut e, 0, "A");
    let a = data(&mut e, 0, t6, 1);
    let t7 = text(&mut e, 1, "B");
    let b = data(&mut e, 1, t7, 1);
    // A legacy object: its name at `+4`.
    let old = AREA + 0x1800;
    e.mem.set_u32(old, VTABLE);
    let t8 = text(&mut e, 2, "Old");
    e.mem.set_u32(old + LEGACY_NAME, t8);
    add(&mut e, FORM, a, false);
    assert!(add(&mut e, FORM, old, true));
    add(&mut e, OTHER_FORM, b, false);
    e.site(0x0048_3669, &[FORM]);
    assert_eq!(
        calls_made(),
        [
            ("OnRemoval", vec![a, FORM, reason::FORM_DELETION]),
            ("DeleteThis", vec![a]),
            ("DeleteThis", vec![old]),
        ]
    );
    e.site(0x0086_80a4, &[OTHER_FORM]);
    assert_eq!(
        calls_made(),
        [
            ("OnRemoval", vec![b, OTHER_FORM, reason::TRASHED_REFERENCE]),
            ("DeleteThis", vec![b]),
        ]
    );
    e.site(0x0048_3669, &[FORM]);
    assert!(calls_made().is_empty(), "nothing left");
}

/// A form that goes on another thread (a stepped loading thread here): its data leave the maps
/// there, but the plugin's `OnRemoval` and `DeleteThis` run only at the main thread's safe point
/// (`handover::deliver`), in the order the forms went, once.
#[test]
fn a_form_gone_on_another_thread_is_told_on_the_main_thread() {
    let mut e = engine();
    let ta = text(&mut e, 0, "A");
    let a = data(&mut e, 0, ta, 1);
    let tb = text(&mut e, 1, "B");
    let b = data(&mut e, 1, tb, 1);
    let old = AREA + 0x1800;
    e.mem.set_u32(old, VTABLE);
    let to = text(&mut e, 2, "Old");
    e.mem.set_u32(old + LEGACY_NAME, to);
    add(&mut e, FORM, a, false);
    add(&mut e, FORM, old, true);
    add(&mut e, OTHER_FORM, b, false);

    e.kernel.threads.current = 1;
    assert!(!crate::handover::on_main_thread(&e));
    remove_for_form(&mut e, OTHER_FORM, reason::TRASHED_REFERENCE);
    remove_for_form(&mut e, FORM, reason::FORM_DELETION);
    assert!(
        calls_made().is_empty(),
        "no plugin code off the main thread"
    );
    assert_eq!(
        get_all(&mut e, FORM, 0, false),
        0,
        "gone from the maps at once"
    );
    assert_eq!(get_all(&mut e, FORM, 0, true), 0);
    assert_eq!([count(&e, a), count(&e, b), count(&e, old)], [1, 1, 1]);
    crate::handover::deliver(&mut e);
    assert!(calls_made().is_empty(), "delivered on the main thread only");

    e.kernel.threads.current = 0;
    crate::handover::deliver(&mut e);
    assert_eq!(
        calls_made(),
        [
            ("OnRemoval", vec![b, OTHER_FORM, reason::TRASHED_REFERENCE]),
            ("DeleteThis", vec![b]),
            ("OnRemoval", vec![a, FORM, reason::FORM_DELETION]),
            ("DeleteThis", vec![a]),
            ("DeleteThis", vec![old]),
        ]
    );
    crate::handover::deliver(&mut e);
    assert!(calls_made().is_empty(), "once");
}

/// The legacy kind: its name is its field, `GetAll` writes plain pointers (none held), removal
/// tells nothing (its `OnRemoval` is not virtual).
#[test]
fn legacy_data_by_its_name_field() {
    let mut e = engine();
    let old = AREA + 0x1800;
    e.mem.set_u32(old, VTABLE);
    let t9 = text(&mut e, 0, "Old");
    e.mem.set_u32(old + LEGACY_NAME, t9);
    assert!(add(&mut e, FORM, old, true));
    let t10 = text(&mut e, 1, "Old");
    assert_eq!(get(&mut e, FORM, t10, true), old);
    let out = AREA + 0x4000;
    assert_eq!(get_all(&mut e, FORM, out, true), 1);
    assert_eq!((e.mem.u32(out), count(&e, old)), (old, 1));
    let t11 = text(&mut e, 2, "Old");
    assert!(remove_by_name(&mut e, FORM, t11, true));
    assert_eq!(calls_made(), [("DeleteThis", vec![old])]);
}
