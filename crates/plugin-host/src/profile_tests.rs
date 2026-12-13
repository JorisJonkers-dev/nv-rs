// SPDX-License-Identifier: GPL-3.0-only
//! The private-profile functions against an INI file the file layer's stand-in serves
//! (`imports_tests::seam`): a missing file, a missing key, the default, a short buffer, and the
//! two list forms (null key, null section).

use super::*;
use crate::winapi::lookup;
use crate::HostFn;

/// The file the stand-in serves, and one it does not.
const INI: &str = "Data\\NVSE\\Plugins\\profile_test.ini";
const MISSING: &str = "Data\\NVSE\\Plugins\\no_such.ini";

fn k32(name: &str) -> HostFn {
    lookup("kernel32.dll", name)
        .unwrap_or_else(|| panic!("{name}"))
        .0
}

fn engine() -> Engine {
    engine_core::mod_files::install(&crate::winapi_more::tests::seam::CALLS);
    Engine::new()
}

/// A NUL-ended string in guest memory; 0 for `None`.
fn put(e: &mut Engine, s: Option<&str>) -> u32 {
    let Some(s) = s else { return 0 };
    let p = e.mem.alloc(s.len() as u32 + 16);
    e.mem.write(p, s.as_bytes());
    e.mem.set_u8(p + s.len() as u32, 0);
    p
}

fn put_w(e: &mut Engine, s: Option<&str>) -> u32 {
    let Some(s) = s else { return 0 };
    let b: Vec<u8> = s
        .encode_utf16()
        .chain(std::iter::once(0))
        .flat_map(u16::to_le_bytes)
        .collect();
    let p = e.mem.alloc(b.len() as u32 + 16);
    e.mem.write(p, &b);
    p
}

/// `GetPrivateProfileStringA` into a buffer of `size` filled with `#`: the answer and the
/// buffer's bytes.
fn get(
    e: &mut Engine,
    section: Option<&str>,
    key: Option<&str>,
    default: Option<&str>,
    size: u32,
    file: &str,
) -> (u32, Vec<u8>) {
    let out = e.mem.alloc(size.max(1) + 16);
    e.mem.write(out, &vec![b'#'; size as usize + 16]);
    let args = [
        put(e, section),
        put(e, key),
        put(e, default),
        out,
        size,
        put(e, Some(file)),
    ];
    let n = k32("GetPrivateProfileStringA")(e, &args).expect("answers");
    (n, e.mem.bytes(out, size + 1))
}

/// The buffer's start as text up to `n` characters, and that a NUL follows.
fn text(got: &(u32, Vec<u8>)) -> String {
    assert_eq!(got.1[got.0 as usize], 0, "NUL after the text: {got:?}");
    String::from_utf8_lossy(&got.1[..got.0 as usize]).into_owned()
}

#[test]
fn a_key_is_read_from_its_section_without_case_blanks_or_quotes() {
    let mut e = engine();
    let got = get(&mut e, Some("General"), Some("sName"), Some("x"), 64, INI);
    assert_eq!((got.0, text(&got).as_str()), (11, "Tale of Two"));
    // Names compare without case; blanks around the name and the value are dropped.
    let got = get(&mut e, Some("general"), Some("ICOUNT"), None, 64, INI);
    assert_eq!(text(&got), "42");
    // The same key in a later section is that section's.
    let got = get(&mut e, Some("Other"), Some("sName"), None, 64, INI);
    assert_eq!(text(&got), "second");
    // A comment line is no key, and a key with nothing after `=` is the empty string, not the
    // default.
    let got = get(
        &mut e,
        Some("General"),
        Some("sEmpty"),
        Some("dflt"),
        64,
        INI,
    );
    assert_eq!((got.0, text(&got).as_str()), (0, ""));
    let got = get(
        &mut e,
        Some("General"),
        Some("sComment"),
        Some("dflt"),
        64,
        INI,
    );
    assert_eq!(text(&got), "dflt");
    // The byte after the NUL is not touched.
    assert_eq!(got.1[5], b'#');
}

#[test]
fn a_missing_file_section_or_key_gives_the_default() {
    let mut e = engine();
    crate::crt::rt(&mut e).last_error = 0;
    let got = get(
        &mut e,
        Some("General"),
        Some("sName"),
        Some("fallback"),
        64,
        MISSING,
    );
    assert_eq!((got.0, text(&got).as_str()), (8, "fallback"));
    assert_eq!(crate::crt::rt(&mut e).last_error, ERROR_FILE_NOT_FOUND);
    // A name with no path is looked for in the Windows directory: not there.
    let got = get(
        &mut e,
        Some("General"),
        Some("sName"),
        Some("w"),
        64,
        "profile_test.ini",
    );
    assert_eq!(text(&got), "w");
    let got = get(
        &mut e,
        Some("Nowhere"),
        Some("sName"),
        Some("no section"),
        64,
        INI,
    );
    assert_eq!(text(&got), "no section");
    let got = get(
        &mut e,
        Some("General"),
        Some("sNone"),
        Some("no key"),
        64,
        INI,
    );
    assert_eq!(text(&got), "no key");
    // A null default is the empty string; a default's trailing blanks are dropped.
    let got = get(&mut e, Some("General"), Some("sNone"), None, 64, INI);
    assert_eq!((got.0, text(&got).as_str()), (0, ""));
    let got = get(
        &mut e,
        Some("General"),
        Some("sNone"),
        Some("pad  "),
        64,
        INI,
    );
    assert_eq!((got.0, text(&got).as_str()), (3, "pad"));
}

#[test]
fn a_short_buffer_gets_what_fits_and_a_nul() {
    let mut e = engine();
    // "Tale of Two" is 11 characters: a buffer of 12 holds it, one of 11 does not.
    let got = get(&mut e, Some("General"), Some("sName"), None, 12, INI);
    assert_eq!((got.0, text(&got).as_str()), (11, "Tale of Two"));
    let got = get(&mut e, Some("General"), Some("sName"), None, 11, INI);
    assert_eq!((got.0, text(&got).as_str()), (10, "Tale of Tw"));
    assert_eq!(got.1[11], b'#', "nothing past the buffer");
    let got = get(&mut e, Some("General"), Some("sName"), None, 1, INI);
    assert_eq!((got.0, got.1[0], got.1[1]), (0, 0, b'#'));
    // The default is cut the same way; no buffer, no answer.
    let got = get(
        &mut e,
        Some("General"),
        Some("sNone"),
        Some("abcdef"),
        4,
        INI,
    );
    assert_eq!((got.0, text(&got).as_str()), (3, "abc"));
    let file = put(&mut e, Some(INI));
    let section = put(&mut e, Some("General"));
    let key = put(&mut e, Some("sName"));
    let f = k32("GetPrivateProfileStringA");
    assert_eq!(f(&mut e, &[section, key, 0, 0, 64, file]), Ok(0));
    assert_eq!(f(&mut e, &[section, key, 0, 0x0300_0000, 0, file]), Ok(0));
}

#[test]
fn a_null_key_lists_the_sections_keys_and_a_null_section_the_files_sections() {
    let mut e = engine();
    let keys = b"sName\0iCount\0sEmpty\0bare\0";
    let got = get(&mut e, Some("General"), None, Some("d"), 64, INI);
    assert_eq!(got.0 as usize, keys.len());
    assert_eq!(&got.1[..keys.len() + 1], &[&keys[..], &[0]].concat()[..]);
    assert_eq!(got.1[keys.len() + 1], b'#');
    let sections = b"General\0Other\0";
    let got = get(&mut e, None, None, Some("d"), 64, INI);
    assert_eq!(got.0 as usize, sections.len());
    assert_eq!(
        &got.1[..sections.len() + 1],
        &[&sections[..], &[0]].concat()[..]
    );
    // A null section lists the sections whatever the key.
    assert_eq!(get(&mut e, None, Some("sName"), None, 64, INI).0, 14);
    // Too small: what fits in `size - 2`, two NULs, and the answer is `size - 2`.
    let got = get(&mut e, Some("General"), None, None, 10, INI);
    assert_eq!(got.0, 8);
    assert_eq!(&got.1[..11], b"sName\0iC\0\0#");
    let got = get(&mut e, None, None, None, 2, INI);
    assert_eq!((got.0, &got.1[..3]), (0, &[0, 0, b'#'][..]));
    // The keys of a section that is not there, and the sections of a missing file: the default.
    let got = get(&mut e, Some("Nowhere"), None, Some("d"), 64, INI);
    assert_eq!(text(&got), "d");
    let got = get(&mut e, None, None, Some("d"), 64, MISSING);
    assert_eq!(text(&got), "d");
}

#[test]
fn the_wide_form_answers_in_utf_16() {
    let mut e = engine();
    let out = e.mem.alloc(64);
    e.mem.write(out, &[0xaa; 64]);
    let args = [
        put_w(&mut e, Some("General")),
        put_w(&mut e, Some("sName")),
        0,
        out,
        8,
        put_w(&mut e, Some(INI)),
    ];
    assert_eq!(k32("GetPrivateProfileStringW")(&mut e, &args), Ok(7));
    let units: Vec<u16> = (0..9).map(|i| e.mem.u16(out + 2 * i)).collect();
    let want: Vec<u16> = "Tale of".encode_utf16().chain([0, 0xaaaa]).collect();
    assert_eq!(units, want, "seven characters, a NUL, and no more");
    let args = [
        put_w(&mut e, Some("General")),
        put_w(&mut e, Some("iCount")),
        7,
        put_w(&mut e, Some(INI)),
    ];
    assert_eq!(k32("GetPrivateProfileIntW")(&mut e, &args), Ok(42));
}

#[test]
fn the_integer_form_reads_leading_digits_and_falls_back_to_the_default() {
    let mut e = engine();
    let int = |e: &mut Engine, section: Option<&str>, key: Option<&str>, file: Option<&str>| {
        let args = [put(e, section), put(e, key), 7, put(e, file)];
        k32("GetPrivateProfileIntA")(e, &args).expect("answers")
    };
    assert_eq!(int(&mut e, Some("General"), Some("iCount"), Some(INI)), 42);
    assert_eq!(
        int(&mut e, Some("Other"), Some("iNegative"), Some(INI)),
        (-5i32) as u32
    );
    assert_eq!(int(&mut e, Some("Other"), Some("iMixed"), Some(INI)), 12);
    // No digits: 0. No value, no key, no file, no names: the default.
    assert_eq!(int(&mut e, Some("General"), Some("sName"), Some(INI)), 0);
    assert_eq!(int(&mut e, Some("General"), Some("sEmpty"), Some(INI)), 7);
    assert_eq!(int(&mut e, Some("General"), Some("iNone"), Some(INI)), 7);
    assert_eq!(
        int(&mut e, Some("General"), Some("iCount"), Some(MISSING)),
        7
    );
    assert_eq!(int(&mut e, None, None, None), 7);
}

#[test]
fn a_utf_16_file_and_a_utf_8_mark_are_read() {
    let wide: Vec<u8> = [0xff, 0xfe]
        .into_iter()
        .chain(
            "[A]\r\nk=v\u{e9}\r\n"
                .encode_utf16()
                .flat_map(u16::to_le_bytes),
        )
        .collect();
    assert_eq!(
        find(&wide, Some(b"a"), Some(b"K")),
        Found::Value(b"v?".to_vec())
    );
    let marked = b"\xef\xbb\xbf[A]\nk='q'\n";
    assert_eq!(
        find(marked, Some(b"A"), Some(b"k")),
        Found::Value(b"q".to_vec())
    );
    // A key before any section belongs to none.
    assert_eq!(find(b"k=1\n[A]\n", Some(b"A"), Some(b"k")), Found::Nothing);
}
