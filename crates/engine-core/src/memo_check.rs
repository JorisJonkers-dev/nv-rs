//! Fork-owned (docs/fork/MEMO-CHECK.md): `NV_MEMO_CHECK`, diagnostic only, not exe behaviour.
//!
//! A memo keeps an answer and gives it again while its key is the same. When the key leaves out
//! something the answer depends on, the memo gives an old answer: the world-view product's key
//! left out the world origin, and parts of objects stayed at their old place on the screen while
//! the camera moved. With the check on, each memo that takes part makes the answer again whenever
//! it would give a kept one. An answer that differs is an error in the log. The kept answer is
//! still the one used, so the run shows what it shows without the check.
//!
//! Off until [`install`] turns it on: a test or a tool that installs nothing runs as before. The
//! host installs it, on in a debug build and with `NV_MEMO_CHECK=1`, off with `NV_MEMO_CHECK=0`.

use crate::Engine;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Mutex, PoisonError};

/// 0 when nothing checks: the one load a draw makes then. Bit 0 is [`install`]'s answer; above it
/// is the number of [`capture`]s that run.
static STATE: AtomicU32 = AtomicU32::new(0);
const INSTALLED: u32 = 1;
const ONE_CAPTURE: u32 = 2;

/// Where an error goes: the host's is the log, at the error level. A line printed any other way is
/// not counted by a soak or a sweep, and the run would pass.
static REPORT: Mutex<Option<fn(&str)>> = Mutex::new(None);

/// How many old answers each memo gave.
static STALE: Mutex<BTreeMap<&'static str, u64>> = Mutex::new(BTreeMap::new());

thread_local! {
    /// The errors of this thread's [`capture`], while one runs.
    static CAPTURED: RefCell<Option<Vec<String>>> = const { RefCell::new(None) };
}

/// Whether the check is on, from `NV_MEMO_CHECK`'s value and whether this is a debug build.
///
/// # Errors
/// A value that is not `0` or `1`.
pub fn wanted(value: Option<&str>, debug_build: bool) -> Result<bool, String> {
    match value.map(str::trim) {
        None | Some("") => Ok(debug_build),
        Some("1") => Ok(true),
        Some("0") => Ok(false),
        Some(other) => Err(format!("NV_MEMO_CHECK={other}: use 0 or 1")),
    }
}

/// Turns the check on or off for this process and says where its errors go.
pub fn install(on: bool, report: fn(&str)) {
    *REPORT.lock().unwrap_or_else(PoisonError::into_inner) = Some(report);
    if on {
        STATE.fetch_or(INSTALLED, Relaxed);
    } else {
        STATE.fetch_and(!INSTALLED, Relaxed);
    }
}

/// Whether a memo that is about to give a kept answer makes it again to compare.
#[inline(always)]
pub fn enabled() -> bool {
    let state = STATE.load(Relaxed);
    state != 0 && (state & INSTALLED != 0 || capturing())
}

#[cold]
fn capturing() -> bool {
    CAPTURED.with(|c| c.borrow().is_some())
}

/// Reports `memo` when the words it kept are not the ones made again. `object` says what they were
/// for and is only asked then.
pub fn compare(memo: &'static str, kept: &[u32], fresh: &[u32], object: impl FnOnce() -> String) {
    if kept == fresh {
        return;
    }
    let count = {
        let mut stale = STALE.lock().unwrap_or_else(PoisonError::into_inner);
        let count = stale.entry(memo).or_default();
        *count += 1;
        *count
    };
    let captured = capturing();
    // A stale memo can answer for every draw of every frame.
    if !captured && !(count <= 5 || count.is_power_of_two()) {
        return;
    }
    let differ = kept.iter().zip(fresh).filter(|(a, b)| a != b).count();
    let line = format!(
        "memo check: the {memo} gave an old answer for {} ({differ} of {} words differ, by up to \
         {}; {count} so far). Its key leaves out something the answer depends on, so meshes can be \
         drawn wrong (docs/fork/MEMO-CHECK.md)",
        object(),
        fresh.len(),
        largest_difference(kept, fresh),
    );
    if captured {
        CAPTURED.with(|c| {
            if let Some(lines) = c.borrow_mut().as_mut() {
                lines.push(line);
            }
        });
        return;
    }
    let report = *REPORT.lock().unwrap_or_else(PoisonError::into_inner);
    match report {
        Some(report) => report(&line),
        None => eprintln!("error: {line}"),
    }
}

/// The largest difference of the words as floats, for a person to judge its size.
fn largest_difference(kept: &[u32], fresh: &[u32]) -> f32 {
    kept.iter()
        .zip(fresh)
        .map(|(a, b)| (f32::from_bits(*a) - f32::from_bits(*b)).abs())
        .fold(0.0, f32::max)
}

/// For tests: runs `f` with the check on for this thread, and answers its errors. Nothing of it is
/// logged, and other threads are not checked.
pub fn capture(f: impl FnOnce()) -> Vec<String> {
    /// Ends the capture also when `f` panics.
    struct End;
    impl Drop for End {
        fn drop(&mut self) {
            STATE.fetch_sub(ONE_CAPTURE, Relaxed);
            CAPTURED.with(|c| *c.borrow_mut() = None);
        }
    }
    CAPTURED.with(|c| {
        let before = c.borrow_mut().replace(Vec::new());
        assert!(before.is_none(), "a capture inside a capture");
    });
    STATE.fetch_add(ONE_CAPTURE, Relaxed);
    let _end = End;
    f();
    CAPTURED.with(|c| c.borrow_mut().take().unwrap_or_default())
}

/// The name of the object whose world transform is at `transform`, for an error. An `NiAVObject`
/// holds its world transform at +0x68 and the pointer to its name at +8. The transform can also be
/// a copy somewhere else, so every read may fail and a name has to look like one.
pub fn object_name(e: &Engine, transform: u32) -> String {
    let unnamed = || format!("the transform at {transform:08x}");
    let word = |at: u32| {
        let mut bytes = [0u8; 4];
        e.mem.try_read(at, &mut bytes).ok()?;
        Some(u32::from_le_bytes(bytes))
    };
    let Some(mut at) = word(transform.wrapping_sub(0x68).wrapping_add(8)).filter(|p| *p != 0)
    else {
        return unnamed();
    };
    let mut name = String::new();
    while name.len() < 64 {
        let mut byte = [0u8];
        if e.mem.try_read(at, &mut byte).is_err() || !(byte[0] == 0 || is_name_byte(byte[0])) {
            return unnamed();
        }
        if byte[0] == 0 {
            break;
        }
        name.push(char::from(byte[0]));
        at = at.wrapping_add(1);
    }
    if name.is_empty() {
        return unnamed();
    }
    format!("mesh part \"{name}\" (transform {transform:08x})")
}

fn is_name_byte(byte: u8) -> bool {
    byte == b' ' || byte.is_ascii_graphic()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_debug_build_checks_and_the_switch_wins_over_it() {
        assert_eq!(wanted(None, true), Ok(true));
        assert_eq!(wanted(None, false), Ok(false));
        assert_eq!(wanted(Some("0"), true), Ok(false));
        assert_eq!(wanted(Some("1"), false), Ok(true));
    }

    #[test]
    fn a_switch_value_that_is_not_0_or_1_is_refused() {
        assert!(wanted(Some("yes"), true).is_err());
    }

    #[test]
    fn the_same_answer_is_no_error() {
        let errors = capture(|| compare("test same", &[1, 2], &[1, 2], || unreachable!()));
        assert_eq!(errors, Vec::<String>::new());
    }

    #[test]
    fn an_old_answer_is_an_error_that_names_the_memo_and_the_object() {
        let (kept, fresh) = ([1.0f32.to_bits(), 7], [3.5f32.to_bits(), 7]);
        let errors = capture(|| compare("test memo", &kept, &fresh, || "a lamp".into()));
        assert_eq!(errors.len(), 1);
        assert!(errors[0].contains("the test memo gave an old answer for a lamp"));
        assert!(errors[0].contains("1 of 2 words differ, by up to 2.5"));
    }

    #[test]
    fn only_the_thread_that_captures_is_checked() {
        let errors = capture(|| {
            assert!(enabled());
            let elsewhere = std::thread::spawn(capturing).join();
            assert!(!elsewhere.unwrap());
        });
        assert_eq!(errors, Vec::<String>::new());
        assert!(!capturing());
    }

    #[test]
    fn a_capture_that_panics_ends() {
        assert!(std::panic::catch_unwind(|| capture(|| panic!("inside"))).is_err());
        assert!(!capturing());
    }

    #[test]
    fn an_object_is_named_by_its_transform() {
        let mut e = Engine::new();
        let (object, name) = (e.mem.alloc(0x100), e.mem.alloc(0x10));
        for (i, byte) in (0u32..).zip(*b"Lamp:0\0") {
            e.mem.set_u8(name + i, byte);
        }
        e.mem.set_u32(object + 8, name);
        assert!(object_name(&e, object + 0x68).contains("\"Lamp:0\""));
    }

    #[test]
    fn a_transform_that_is_not_in_an_object_is_given_by_its_address() {
        let e = Engine::new();
        assert_eq!(object_name(&e, 0x10), "the transform at 00000010");
    }
}
