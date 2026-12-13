// SPDX-License-Identifier: GPL-3.0-only
//! The imports of #1335 (`winapi_more`, `winapi_ui`, `crt_more`): every one the seven DLLs asked
//! for is bound, the ones not built stay unbound, and each answer is the one written down.

use super::*;
use crate::crt::rt;
use crate::{bind_import, reports};

/// The imports the static walk of AnhNVSE, BetterCaravan, race_menu_presets, supNVSE,
/// ModernMinimap, CloudUpgrade and kNVSE found with no answer, now answered.
const ANSWERED: &[&str] = &[
    "api-ms-win-crt-convert-l1-1-0.dll!strtod",
    "api-ms-win-crt-locale-l1-1-0.dll!localeconv",
    "api-ms-win-crt-math-l1-1-0.dll!_dclass",
    "api-ms-win-crt-math-l1-1-0.dll!_dsign",
    "api-ms-win-crt-math-l1-1-0.dll!_fdclass",
    "api-ms-win-crt-math-l1-1-0.dll!_ldclass",
    "api-ms-win-crt-multibyte-l1-1-0.dll!_mbsicmp",
    "api-ms-win-crt-runtime-l1-1-0.dll!_invalid_parameter_noinfo_noreturn",
    "api-ms-win-crt-stdio-l1-1-0.dll!__stdio_common_vsnprintf_s",
    "gdi32.dll!BitBlt",
    "gdi32.dll!CreateCompatibleBitmap",
    "gdi32.dll!CreateCompatibleDC",
    "gdi32.dll!DeleteObject",
    "gdi32.dll!EnumFontFamiliesExA",
    "gdi32.dll!SelectObject",
    "kernel32.dll!CompareStringEx",
    "kernel32.dll!CompareStringOrdinal",
    "kernel32.dll!CompareStringW",
    "kernel32.dll!ConnectNamedPipe",
    "kernel32.dll!CopyFileW",
    "kernel32.dll!CreateFile2",
    "kernel32.dll!CreateNamedPipeA",
    "kernel32.dll!CreateProcessW",
    "kernel32.dll!CreateThread",
    "kernel32.dll!CreateToolhelp32Snapshot",
    "kernel32.dll!DeleteFileA",
    "kernel32.dll!DeleteFileW",
    "kernel32.dll!DisconnectNamedPipe",
    "kernel32.dll!EnumSystemLocalesW",
    "kernel32.dll!ExitThread",
    "kernel32.dll!FileTimeToSystemTime",
    "kernel32.dll!FindFirstFileA",
    "kernel32.dll!FindFirstFileExW",
    "kernel32.dll!FindFirstFileW",
    "kernel32.dll!FindNextFileA",
    "kernel32.dll!FindNextFileW",
    "kernel32.dll!FreeLibraryAndExitThread",
    "kernel32.dll!GetCurrentDirectoryW",
    "kernel32.dll!GetDateFormatW",
    "kernel32.dll!GetDriveTypeW",
    "kernel32.dll!GetExitCodeProcess",
    "kernel32.dll!GetExitCodeThread",
    "kernel32.dll!GetFileAttributesA",
    "kernel32.dll!GetFileAttributesExA",
    "kernel32.dll!GetFileInformationByHandle",
    "kernel32.dll!GetFileInformationByHandleEx",
    "kernel32.dll!GetFileTime",
    "kernel32.dll!GetFullPathNameA",
    "kernel32.dll!GetFullPathNameW",
    "kernel32.dll!GetLocaleInfoEx",
    "kernel32.dll!GetLocaleInfoW",
    "kernel32.dll!GetSystemInfo",
    "kernel32.dll!GetSystemTimePreciseAsFileTime",
    "kernel32.dll!GetTempPathA",
    "kernel32.dll!GetTimeFormatW",
    "kernel32.dll!GetUserDefaultLocaleName",
    "kernel32.dll!GlobalAlloc",
    "kernel32.dll!GlobalFree",
    "kernel32.dll!GlobalLock",
    "kernel32.dll!GlobalMemoryStatusEx",
    "kernel32.dll!GlobalUnlock",
    "kernel32.dll!HeapQueryInformation",
    "kernel32.dll!HeapValidate",
    "kernel32.dll!K32EnumProcessModules",
    "kernel32.dll!PeekNamedPipe",
    "kernel32.dll!Process32First",
    "kernel32.dll!Process32Next",
    "kernel32.dll!ReadConsoleW",
    "kernel32.dll!SetEnvironmentVariableW",
    "kernel32.dll!SetFileInformationByHandle",
    "kernel32.dll!SystemTimeToTzSpecificLocalTime",
    "kernel32.dll!TryAcquireSRWLockExclusive",
    "ole32.dll!CLSIDFromProgID",
    "ole32.dll!CoCreateInstance",
    "ole32.dll!CoInitialize",
    "ole32.dll!CoInitializeEx",
    "ole32.dll!CoTaskMemFree",
    "ole32.dll!CoUninitialize",
    "ole32.dll!CreateStreamOnHGlobal",
    "ole32.dll!StgCreateDocfile",
    "ole32.dll!StgOpenStorage",
    "shell32.dll!SHCreateItemFromParsingName",
    "shell32.dll!ShellExecuteA",
    "user32.dll!AdjustWindowRectEx",
    "user32.dll!CallNextHookEx",
    "user32.dll!CallWindowProcA",
    "user32.dll!CharUpperBuffW",
    "user32.dll!CloseClipboard",
    "user32.dll!CreateWindowExW",
    "user32.dll!EmptyClipboard",
    "user32.dll!GetActiveWindow",
    "user32.dll!GetAncestor",
    "user32.dll!GetClientRect",
    "user32.dll!GetClipboardData",
    "user32.dll!GetCursorPos",
    "user32.dll!GetDC",
    "user32.dll!GetForegroundWindow",
    "user32.dll!GetWindowLongA",
    "user32.dll!OpenClipboard",
    "user32.dll!ReleaseDC",
    "user32.dll!SendInput",
    "user32.dll!SetClipboardData",
    "user32.dll!SetForegroundWindow",
    "user32.dll!SetWindowLongA",
    "user32.dll!SetWindowPos",
    "user32.dll!SetWindowsHookExA",
    "user32.dll!ShowWindow",
    "user32.dll!UnhookWindowsHookEx",
    "vcruntime140.dll!memchr",
];

/// Their imports that stay unbound: gdiplus, wininet, msvcp140 (what `msvcp.rs` does not have yet; the user's own
/// file, when supplied) and oleaut32 (reached only through a COM object): `winapi_ui` says why.
const NOT_BUILT: &[&str] = &[
    "gdiplus.dll!GdipAlloc",
    "gdiplus.dll!GdipCloneBrush",
    "gdiplus.dll!GdipCloneImage",
    "gdiplus.dll!GdipCreateBitmapFromHBITMAP",
    "gdiplus.dll!GdipCreateBitmapFromScan0",
    "gdiplus.dll!GdipCreateFont",
    "gdiplus.dll!GdipCreateFontFamilyFromName",
    "gdiplus.dll!GdipCreatePen1",
    "gdiplus.dll!GdipCreateSolidFill",
    "gdiplus.dll!GdipDeleteBrush",
    "gdiplus.dll!GdipDeleteFont",
    "gdiplus.dll!GdipDeleteFontFamily",
    "gdiplus.dll!GdipDeleteGraphics",
    "gdiplus.dll!GdipDeletePen",
    "gdiplus.dll!GdipDisposeImage",
    "gdiplus.dll!GdipDrawImageI",
    "gdiplus.dll!GdipDrawImagePointRectI",
    "gdiplus.dll!GdipDrawLine",
    "gdiplus.dll!GdipDrawString",
    "gdiplus.dll!GdipFree",
    "gdiplus.dll!GdipGetGenericFontFamilySansSerif",
    "gdiplus.dll!GdipGetImageEncoders",
    "gdiplus.dll!GdipGetImageEncodersSize",
    "gdiplus.dll!GdipGetImageGraphicsContext",
    "gdiplus.dll!GdipLoadImageFromFile",
    "gdiplus.dll!GdipSaveImageToFile",
    "gdiplus.dll!GdipSaveImageToStream",
    "gdiplus.dll!GdiplusShutdown",
    "gdiplus.dll!GdiplusStartup",
    "msvcp140.dll!??0_Locinfo@std@@QAE@PBD@Z",
    "msvcp140.dll!??0facet@locale@std@@IAE@I@Z",
    "msvcp140.dll!??1_Locinfo@std@@QAE@XZ",
    "msvcp140.dll!??1facet@locale@std@@MAE@XZ",
    "msvcp140.dll!??Bid@locale@std@@QAEIXZ",
    "msvcp140.dll!?_Decref@facet@locale@std@@UAEPAV_Facet_base@3@XZ",
    "msvcp140.dll!?_Getcvt@_Locinfo@std@@QBE?AU_Cvtvec@@XZ",
    "msvcp140.dll!?_Getfalse@_Locinfo@std@@QBEPBDXZ",
    "msvcp140.dll!?_Getgloballocale@locale@std@@CAPAV_Locimp@12@XZ",
    "msvcp140.dll!?_Gettrue@_Locinfo@std@@QBEPBDXZ",
    "msvcp140.dll!?_Incref@facet@locale@std@@UAEXXZ",
    "msvcp140.dll!?_Init@locale@std@@CAPAV_Locimp@12@_N@Z",
    "msvcp140.dll!?_Raise_handler@std@@3P6AXABVexception@stdext@@@ZA",
    "msvcp140.dll!?_Xbad_alloc@std@@YAXXZ",
    "msvcp140.dll!?_Xlength_error@std@@YAXPBD@Z",
    "msvcp140.dll!?c_str@?$_Yarn@D@std@@QBEPBDXZ",
    "msvcp140.dll!?id@?$numpunct@D@std@@2V0locale@2@A",
    "oleaut32.dll!#10",
    "oleaut32.dll!#12",
    "oleaut32.dll!#2",
    "oleaut32.dll!#6",
    "oleaut32.dll!#8",
    "oleaut32.dll!#9",
    "wininet.dll!HttpAddRequestHeadersA",
    "wininet.dll!HttpOpenRequestA",
    "wininet.dll!HttpQueryInfoA",
    "wininet.dll!HttpSendRequestA",
    "wininet.dll!InternetCloseHandle",
    "wininet.dll!InternetConnectA",
    "wininet.dll!InternetOpenA",
    "wininet.dll!InternetReadFile",
    "wininet.dll!InternetSetOptionA",
];

fn k32(name: &str) -> HostFn {
    lookup("kernel32.dll", name)
        .unwrap_or_else(|| panic!("{name}"))
        .0
}
fn ui(dll: &str, name: &str) -> HostFn {
    crate::winapi_ui::lookup(dll, name)
        .unwrap_or_else(|| panic!("{dll}!{name}"))
        .0
}
fn crt(dll: &str, name: &str) -> HostFn {
    crate::crt::lookup(dll, name)
        .unwrap_or_else(|| panic!("{dll}!{name}"))
        .0
}
fn call(e: &mut Engine, f: HostFn, args: &[u32]) -> u32 {
    f(e, args).expect("answers")
}
fn last_error(e: &mut Engine) -> u32 {
    rt(e).last_error
}
fn put(e: &mut Engine, s: &[u8]) -> u32 {
    let p = e.mem.alloc(s.len() as u32 + 16);
    e.mem.write(p, s);
    e.mem.set_u8(p + s.len() as u32, 0);
    p
}
fn put_w(e: &mut Engine, s: &str) -> u32 {
    let b: Vec<u8> = s
        .encode_utf16()
        .chain(std::iter::once(0))
        .flat_map(u16::to_le_bytes)
        .collect();
    let p = e.mem.alloc(b.len() as u32 + 16);
    e.mem.write(p, &b);
    p
}
fn read_w(e: &Engine, at: u32) -> String {
    let mut u = Vec::new();
    let mut p = at;
    while e.mem.u16(p) != 0 {
        u.push(e.mem.u16(p));
        p += 2;
    }
    String::from_utf16_lossy(&u)
}
fn buf(e: &mut Engine, n: u32) -> u32 {
    let p = e.mem.alloc(n);
    e.mem.zero(p, n);
    p
}

#[test]
fn every_import_the_seven_dlls_wanted_is_bound_but_the_libraries_not_built() {
    let mut e = Engine::new();
    for key in ANSWERED {
        let (dll, name) = key.split_once('!').unwrap();
        assert!(bind_import(&mut e, dll, name).1, "{key} is not answered");
    }
    for key in NOT_BUILT {
        let (dll, name) = key.split_once('!').unwrap();
        assert!(!bind_import(&mut e, dll, name).1, "{key} is answered");
    }
}

#[test]
fn a_directory_search_finds_no_file_and_nothing_is_deleted_or_copied() {
    let mut e = Engine::new();
    let name = put(&mut e, b"Data\\*.ini");
    let data = buf(&mut e, 0x250);
    for f in ["FindFirstFileA", "FindFirstFileW"] {
        assert_eq!(call(&mut e, k32(f), &[name, data]), u32::MAX);
        assert_eq!(last_error(&mut e), 2);
    }
    assert_eq!(
        call(&mut e, k32("FindFirstFileExW"), &[name, 0, data, 0, 0, 0]),
        u32::MAX
    );
    assert_eq!(call(&mut e, k32("FindNextFileW"), &[1, data]), 0);
    assert_eq!(last_error(&mut e), 18);
    for (f, args) in [
        ("DeleteFileA", vec![name]),
        ("DeleteFileW", vec![name]),
        ("CopyFileW", vec![name, name, 0]),
        ("SetFileInformationByHandle", vec![1, 4, data, 4]),
    ] {
        assert_eq!(call(&mut e, k32(f), &args), 0, "{f}");
        assert_eq!(last_error(&mut e), 5, "{f}");
    }
}

#[test]
fn file_attributes_and_information_come_from_the_seam_and_the_open_file() {
    let mut e = Engine::new();
    let name = put(&mut e, b"no such file.txt");
    assert_eq!(call(&mut e, k32("GetFileAttributesA"), &[name]), u32::MAX);
    assert_eq!(last_error(&mut e), 2);
    let data = buf(&mut e, 64);
    assert_eq!(
        call(&mut e, k32("GetFileAttributesExA"), &[name, 0, data]),
        0
    );
    // An open file: its size, a normal file, one link.
    let h = crate::crt::open(&mut e, b"made.txt", b"w").unwrap();
    rt(&mut e).files.get_mut(&h).unwrap().data = vec![7; 300];
    assert_eq!(
        call(&mut e, k32("GetFileInformationByHandle"), &[h, data]),
        1
    );
    assert_eq!(e.mem.u32(data), 0x80);
    assert_eq!(e.mem.u32(data + 36), 300);
    assert_eq!(e.mem.u32(data + 40), 1);
    assert_eq!(
        call(
            &mut e,
            k32("GetFileInformationByHandleEx"),
            &[h, 1, data, 24]
        ),
        1
    );
    assert_eq!(e.mem.u64(data + 8), 300);
    assert_eq!(
        call(
            &mut e,
            k32("GetFileInformationByHandleEx"),
            &[h, 9, data, 64]
        ),
        0
    );
    assert_eq!(last_error(&mut e), 50);
    assert_eq!(call(&mut e, k32("GetFileTime"), &[h, data, 0, 0]), 1);
    assert_eq!(call(&mut e, k32("GetFileTime"), &[0x1234, data, 0, 0]), 0);
    assert_eq!(last_error(&mut e), 6);
}

#[test]
fn paths_are_under_the_game_folder() {
    let mut e = Engine::new();
    e.kernel.current_directory = b"C:\\Games\\FNV".to_vec();
    let name = put(&mut e, b"Data/NVSE/x.ini");
    let out = buf(&mut e, 260);
    let part = buf(&mut e, 4);
    let n = call(&mut e, k32("GetFullPathNameA"), &[name, 260, out, part]);
    assert_eq!(e.mem.cstr(out), b"C:\\Games\\FNV\\Data\\NVSE\\x.ini");
    assert_eq!(n as usize, e.mem.cstr(out).len());
    assert_eq!(e.mem.u32(part), out + 23);
    // Too small: the size it needs with its NUL, nothing written.
    assert_eq!(
        call(&mut e, k32("GetFullPathNameA"), &[name, 4, out, 0]),
        n + 1
    );
    let abs = put_w(&mut e, "D:\\x.ini");
    call(&mut e, k32("GetFullPathNameW"), &[abs, 260, out, 0]);
    assert_eq!(read_w(&e, out), "D:\\x.ini");
    call(&mut e, k32("GetCurrentDirectoryW"), &[260, out]);
    assert_eq!(read_w(&e, out), "C:\\Games\\FNV");
    call(&mut e, k32("GetTempPathA"), &[260, out]);
    assert_eq!(e.mem.cstr(out), b"C:\\Games\\FNV\\");
    assert_eq!(call(&mut e, k32("GetDriveTypeW"), &[0]), 3);
}

#[test]
fn no_suspended_thread_process_or_pipe_is_made() {
    let mut e = Engine::new();
    // A thread that starts suspended (CREATE_SUSPENDED); any other is a task for the game's
    // thread (`threads_tests`).
    assert_eq!(
        call(&mut e, k32("CreateThread"), &[0, 0, 0x1000_1234, 0, 4, 0]),
        0
    );
    assert_eq!(last_error(&mut e), 50);
    assert!(reports(&mut e)
        .iter()
        .any(|l| l.contains("CreateThread(0x10001234) refused")));
    assert!(matches!(
        k32("ExitThread")(&mut e, &[0]),
        Err(Stop::Missing(m)) if m.contains("ExitThread")
    ));
    assert_eq!(call(&mut e, k32("CreateProcessW"), &[0; 10]), 0);
    assert_eq!(call(&mut e, k32("CreateNamedPipeA"), &[0; 8]), u32::MAX);
    assert_eq!(
        call(&mut e, k32("CreateToolhelp32Snapshot"), &[2, 0]),
        u32::MAX
    );
    assert_eq!(call(&mut e, k32("Process32First"), &[1, 0]), 0);
    assert_eq!(last_error(&mut e), 18);
    assert_eq!(call(&mut e, k32("GetExitCodeThread"), &[1, 0]), 0);
    assert_eq!(last_error(&mut e), 6);
    // The process's modules: the game's first.
    let list = buf(&mut e, 16);
    let need = buf(&mut e, 4);
    assert_eq!(
        call(
            &mut e,
            k32("K32EnumProcessModules"),
            &[u32::MAX, list, 16, need]
        ),
        1
    );
    assert_eq!(e.mem.u32(list), 0x0040_0000);
    assert_eq!(e.mem.u32(need), 4);
}

#[test]
fn heap_and_memory_answers() {
    let mut e = Engine::new();
    assert_eq!(call(&mut e, k32("HeapValidate"), &[1, 0, 0]), 1);
    assert_eq!(call(&mut e, k32("TryAcquireSRWLockExclusive"), &[0]), 1);
    let info = buf(&mut e, 8);
    assert_eq!(
        call(
            &mut e,
            k32("HeapQueryInformation"),
            &[1, 0, info, 4, info + 4]
        ),
        1
    );
    assert_eq!((e.mem.u32(info), e.mem.u32(info + 4)), (2, 4));
    assert_eq!(
        call(&mut e, k32("HeapQueryInformation"), &[1, 3, info, 4, 0]),
        0
    );
    let h = call(&mut e, k32("GlobalAlloc"), &[0x42, 16]);
    assert_eq!(call(&mut e, k32("GlobalLock"), &[h]), h);
    assert_eq!(e.mem.u32(h), 0);
    assert_eq!(call(&mut e, k32("GlobalUnlock"), &[h]), 0);
    assert_eq!(call(&mut e, k32("GlobalFree"), &[h]), 0);
    let ms = buf(&mut e, 64);
    assert_eq!(call(&mut e, k32("GlobalMemoryStatusEx"), &[ms]), 1);
    assert_eq!(e.mem.u32(ms), 64);
    assert_eq!(e.mem.u64(ms + 8), 4 << 30);
    let si = buf(&mut e, 36);
    call(&mut e, k32("GetSystemInfo"), &[si]);
    assert_eq!((e.mem.u32(si + 4), e.mem.u32(si + 20)), (4096, 1));
    assert_eq!(e.mem.u16(si + 32), 6);
}

#[test]
fn times_are_converted_and_formatted_in_english() {
    let mut e = Engine::new();
    // 2000-01-01 00:00:00 UTC in 100 ns ticks since 1601.
    let ft = buf(&mut e, 8);
    e.mem.set_u64(ft, 125_911_584_000_000_000);
    let st = buf(&mut e, 16);
    assert_eq!(call(&mut e, k32("FileTimeToSystemTime"), &[ft, st]), 1);
    let f: Vec<u16> = (0..8).map(|i| e.mem.u16(st + 2 * i)).collect();
    assert_eq!(f, [2000, 1, 6, 1, 0, 0, 0, 0]);
    let local = buf(&mut e, 16);
    call(
        &mut e,
        k32("SystemTimeToTzSpecificLocalTime"),
        &[0, st, local],
    );
    assert_eq!(e.mem.u64(local), e.mem.u64(st));
    let out = buf(&mut e, 128);
    let n = call(&mut e, k32("GetDateFormatW"), &[0x409, 0, st, 0, out, 64]);
    assert_eq!(read_w(&e, out), "1/1/2000");
    assert_eq!(n, 9);
    call(&mut e, k32("GetDateFormatW"), &[0x409, 2, st, 0, out, 64]);
    assert_eq!(read_w(&e, out), "Saturday, January 1, 2000");
    let pic = put_w(&mut e, "yyyy'-'MM'-'dd HH:mm tt");
    call(&mut e, k32("GetTimeFormatW"), &[0x409, 0, st, pic, out, 64]);
    assert_eq!(read_w(&e, out), "2000-01-01 00:00 AM");
    call(&mut e, k32("GetTimeFormatW"), &[0x409, 0, st, 0, out, 64]);
    assert_eq!(read_w(&e, out), "12:00:00 AM");
    // Size 0 asks; too small is refused.
    assert_eq!(call(&mut e, k32("GetDateFormatW"), &[0, 0, st, 0, 0, 0]), 9);
    assert_eq!(
        call(&mut e, k32("GetDateFormatW"), &[0, 0, st, 0, out, 3]),
        0
    );
    assert_eq!(last_error(&mut e), 122);
}

#[test]
fn the_locale_is_english_united_states() {
    let mut e = Engine::new();
    let out = buf(&mut e, 64);
    assert_eq!(
        call(&mut e, k32("GetLocaleInfoW"), &[0x409, 0x0e, out, 32]),
        2
    );
    assert_eq!(read_w(&e, out), ".");
    let name = put_w(&mut e, "en-US");
    call(&mut e, k32("GetLocaleInfoEx"), &[name, 0x5c, out, 32]);
    assert_eq!(read_w(&e, out), "en-US");
    // LOCALE_RETURN_NUMBER | LOCALE_IDEFAULTANSICODEPAGE.
    assert_eq!(
        call(&mut e, k32("GetLocaleInfoW"), &[0x409, 0x2000_1004, out, 2]),
        2
    );
    assert_eq!(e.mem.u32(out), 1252);
    assert_eq!(
        call(&mut e, k32("GetLocaleInfoW"), &[0x409, 0x7777, out, 32]),
        0
    );
    assert_eq!(last_error(&mut e), 1004);
    call(&mut e, k32("GetUserDefaultLocaleName"), &[out, 32]);
    assert_eq!(read_w(&e, out), "en-US");
    assert_eq!(
        call(&mut e, k32("EnumSystemLocalesW"), &[0x1000_0000, 1]),
        1
    );
    let (a, b) = (put_w(&mut e, "Hello"), put_w(&mut e, "HELLO"));
    assert_eq!(
        call(
            &mut e,
            k32("CompareStringOrdinal"),
            &[a, u32::MAX, b, u32::MAX, 1]
        ),
        2
    );
    assert_eq!(
        call(
            &mut e,
            k32("CompareStringOrdinal"),
            &[a, u32::MAX, b, u32::MAX, 0]
        ),
        3
    );
    assert_eq!(
        call(&mut e, k32("CompareStringW"), &[0x409, 1, a, 5, b, 5]),
        2
    );
    assert_eq!(
        call(&mut e, k32("CompareStringEx"), &[0, 0, b, 3, a, 5, 0, 0, 0]),
        1
    );
}

#[test]
fn the_console_has_no_input_and_the_environment_takes_a_variable() {
    let mut e = Engine::new();
    let read = buf(&mut e, 4);
    e.mem.set_u32(read, 9);
    assert_eq!(call(&mut e, k32("ReadConsoleW"), &[3, 0, 10, read, 0]), 1);
    assert_eq!(e.mem.u32(read), 0);
    let (n, v) = (put_w(&mut e, "NV_X"), put_w(&mut e, "1"));
    assert_eq!(call(&mut e, k32("SetEnvironmentVariableW"), &[n, v]), 1);
    assert_eq!(rt(&mut e).env.get(&b"NV_X"[..]), Some(&b"1".to_vec()));
    call(&mut e, k32("SetEnvironmentVariableW"), &[n, 0]);
    assert!(!rt(&mut e).env.contains_key(&b"NV_X"[..]));
}

#[test]
fn windows_drawing_com_and_the_shell_are_not_available() {
    let mut e = Engine::new();
    assert_eq!(call(&mut e, ui("user32.dll", "OpenClipboard"), &[0]), 0);
    assert_eq!(last_error(&mut e), 5);
    assert_eq!(
        call(&mut e, ui("user32.dll", "CreateWindowExW"), &[0; 12]),
        0
    );
    assert_eq!(
        call(
            &mut e,
            ui("user32.dll", "SetWindowsHookExA"),
            &[13, 0, 0, 0]
        ),
        0
    );
    assert_eq!(
        call(
            &mut e,
            ui("user32.dll", "SetWindowLongA"),
            &[1, u32::MAX - 3, 5]
        ),
        0
    );
    assert_eq!(last_error(&mut e), 1400);
    assert_eq!(
        call(&mut e, ui("user32.dll", "GetForegroundWindow"), &[]),
        0
    );
    assert_eq!(call(&mut e, ui("gdi32.dll", "CreateCompatibleDC"), &[0]), 0);
    let out = buf(&mut e, 16);
    e.mem.set_u32(out, 0xdead);
    assert_eq!(
        call(
            &mut e,
            ui("ole32.dll", "CoCreateInstance"),
            &[0, 0, 1, 0, out]
        ),
        0x8004_0154
    );
    assert_eq!(e.mem.u32(out), 0);
    assert_eq!(call(&mut e, ui("ole32.dll", "CoInitializeEx"), &[0, 2]), 0);
    assert!(call(&mut e, ui("shell32.dll", "ShellExecuteA"), &[0; 6]) <= 32);
    // CharUpperBuffW is done.
    let s = put_w(&mut e, "abc\u{e9}");
    assert_eq!(call(&mut e, ui("user32.dll", "CharUpperBuffW"), &[s, 3]), 3);
    assert_eq!(read_w(&e, s), "ABC\u{e9}");
}

#[test]
fn the_c_runtime_answers_cloud_upgrade_asked_for() {
    let mut e = Engine::new();
    let s = put(&mut e, b"  -1.5e2xyz");
    let end = buf(&mut e, 4);
    call(
        &mut e,
        crt("api-ms-win-crt-convert-l1-1-0.dll", "strtod"),
        &[s, end],
    );
    assert_eq!(rt(&mut e).fpu.st(0).store64(), -150.0);
    assert_eq!(e.mem.u32(end), s + 8);
    let none = put(&mut e, b"x1");
    call(
        &mut e,
        crt("api-ms-win-crt-convert-l1-1-0.dll", "strtod"),
        &[none, end],
    );
    assert_eq!(e.mem.u32(end), none);
    assert_eq!(crate::crt_more::parse_double(b"inf"), (f64::INFINITY, 3));
    assert_eq!(crate::crt_more::parse_double(b"5."), (5.0, 2));
    assert_eq!(crate::crt_more::parse_double(b".5e"), (0.5, 2));
    let lc = call(
        &mut e,
        crt("api-ms-win-crt-locale-l1-1-0.dll", "localeconv"),
        &[],
    );
    assert_eq!(e.mem.cstr(e.mem.u32(lc)), b".");
    assert_eq!(e.mem.cstr(e.mem.u32(lc + 4)), b"");
    assert_eq!(e.mem.u8(lc + 40), 127);
    let m = "api-ms-win-crt-math-l1-1-0.dll";
    let w = |v: f64| [v.to_bits() as u32, (v.to_bits() >> 32) as u32];
    assert_eq!(call(&mut e, crt(m, "_dclass"), &w(1.0)), u32::MAX);
    assert_eq!(call(&mut e, crt(m, "_dclass"), &w(0.0)), 0);
    assert_eq!(call(&mut e, crt(m, "_ldclass"), &w(f64::NAN)), 2);
    assert_eq!(
        call(&mut e, crt(m, "_fdclass"), &[f32::INFINITY.to_bits()]),
        1
    );
    assert_eq!(call(&mut e, crt(m, "_dsign"), &w(-2.0)), 0x8000);
    assert_eq!(call(&mut e, crt(m, "_dsign"), &w(2.0)), 0);
    let (a, b) = (put(&mut e, b"Abc"), put(&mut e, b"aBC"));
    assert_eq!(
        call(
            &mut e,
            crt("api-ms-win-crt-multibyte-l1-1-0.dll", "_mbsicmp"),
            &[a, b]
        ),
        0
    );
    // vsnprintf_s: fits; cut with _TRUNCATE; refused past max_count.
    let f = "api-ms-win-crt-stdio-l1-1-0.dll";
    let fmt = put(&mut e, b"hello");
    let out = buf(&mut e, 16);
    let v = crt(f, "__stdio_common_vsnprintf_s");
    assert_eq!(call(&mut e, v, &[0, 0, out, 16, u32::MAX, fmt, 0, 0]), 5);
    assert_eq!(e.mem.cstr(out), b"hello");
    assert_eq!(
        call(&mut e, v, &[0, 0, out, 4, u32::MAX, fmt, 0, 0]),
        u32::MAX
    );
    assert_eq!(e.mem.cstr(out), b"hel");
    assert_eq!(call(&mut e, v, &[0, 0, out, 16, 2, fmt, 0, 0]), u32::MAX);
    assert_eq!(e.mem.cstr(out), b"");
    let hay = put(&mut e, b"abcdef");
    let mc = crt("vcruntime140.dll", "memchr");
    assert_eq!(call(&mut e, mc, &[hay, u32::from(b'd'), 6]), hay + 3);
    assert_eq!(call(&mut e, mc, &[hay, u32::from(b'z'), 6]), 0);
    assert_eq!(
        crt(
            "api-ms-win-crt-runtime-l1-1-0.dll",
            "_invalid_parameter_noinfo_noreturn"
        )(&mut e, &[]),
        Err(Stop::Exit)
    );
}

/// A stand-in for the platform layer's mod-files seam with one folder of the game's,
/// `Data\NVSE\Plugins\supNVSE` (names compared without case), and one file,
/// `Data\NVSE\Plugins\profile_test.ini`; no other file is found and none is written (the other
/// tests of this binary see no change: nothing they ask exists).
pub(crate) mod seam {
    use engine_core::mod_files::{Listed, ModFileCalls};
    use engine_core::prelude::*;

    const FOLDERS: &[&[u8]] = &[
        b"data",
        b"data\\nvse",
        b"data\\nvse\\plugins",
        b"data\\nvse\\plugins\\supnvse",
    ];
    fn key(name: &[u8]) -> Vec<u8> {
        let mut k: Vec<u8> = name
            .iter()
            .map(|&c| {
                if c == b'/' {
                    b'\\'
                } else {
                    c.to_ascii_lowercase()
                }
            })
            .collect();
        if k.ends_with(b"\\") {
            k.pop();
        }
        k
    }
    /// The one file there is: an INI file for the private-profile tests (`profile_tests`).
    const INI_NAME: &[u8] = b"data\\nvse\\plugins\\profile_test.ini";
    const INI: &[u8] = b"; a comment\r\n[General]\r\n sName = \"Tale of Two\" \r\niCount=42\r\n;sComment=no\r\nsEmpty=\r\nbare\r\n\r\n[ Other ]\r\nsName=second\r\niNegative=-5\r\niMixed=12abc\r\n";
    fn read(_: &Engine, name: &[u8]) -> Result<Vec<u8>, u32> {
        if key(name) == INI_NAME {
            Ok(INI.to_vec())
        } else {
            Err(2)
        }
    }
    fn exists(_: &Engine, _: &[u8]) -> bool {
        false
    }
    fn directory_exists(_: &Engine, name: &[u8]) -> bool {
        FOLDERS.contains(&key(name).as_slice())
    }
    fn create_directory(e: &mut Engine, name: &[u8]) -> Result<(), u32> {
        let k = key(name);
        if directory_exists(e, &k) {
            return Err(183); // ERROR_ALREADY_EXISTS
        }
        let parent = &k[..k.iter().rposition(|&c| c == b'\\').unwrap_or(0)];
        if FOLDERS.contains(&parent) {
            Ok(())
        } else {
            Err(3) // ERROR_PATH_NOT_FOUND
        }
    }
    fn write(_: &mut Engine, _: &[u8], _: &[u8]) -> Result<(), u32> {
        Err(5)
    }
    fn read_head(_: &Engine, _: &[u8], _: usize) -> Result<Vec<u8>, u32> {
        Err(2)
    }
    fn list(_: &Engine, _: &[u8]) -> Vec<Listed> {
        Vec::new()
    }
    fn name_key(name: &[u8]) -> Vec<u16> {
        name.iter()
            .map(|b| u16::from(b.to_ascii_uppercase()))
            .collect()
    }
    pub(crate) static CALLS: ModFileCalls = ModFileCalls {
        read,
        exists,
        directory_exists,
        create_directory,
        write,
        append: write,
        read_head,
        list,
        name_key,
    };
}

/// supNVSE's `std::filesystem` calls (#1363): `status` asks `GetFileAttributesExW` first, so an
/// existing folder answers a folder, a missing name `ERROR_FILE_NOT_FOUND` (which the library
/// takes as "not found"), never a failure with no error; `create_directories` reads
/// `CreateDirectoryW`'s error.
#[test]
fn wide_file_attributes_and_folders_come_from_the_seam() {
    engine_core::mod_files::install(&seam::CALLS);
    let mut e = Engine::new();
    let folder = put_w(&mut e, "Data\\NVSE\\Plugins\\supNVSE");
    let missing = put_w(&mut e, "Data\\NVSE\\Plugins\\supNVSE\\nothing.json");
    let data = buf(&mut e, 64);
    assert_eq!(
        call(&mut e, k32("GetFileAttributesExW"), &[folder, 0, data]),
        1
    );
    assert_eq!(e.mem.u32(data), 0x10);
    assert_eq!(call(&mut e, k32("GetFileAttributesW"), &[folder]), 0x10);
    assert_eq!(
        call(&mut e, k32("GetFileAttributesExW"), &[missing, 0, data]),
        0
    );
    assert_eq!(last_error(&mut e), 2);
    assert_eq!(
        call(&mut e, k32("GetFileAttributesW"), &[missing]),
        u32::MAX
    );
    assert_eq!(last_error(&mut e), 2);
    // create_directories: an existing folder, a new one under it, one under a missing parent.
    assert_eq!(call(&mut e, k32("CreateDirectoryW"), &[folder, 0]), 0);
    assert_eq!(last_error(&mut e), 183);
    let new = put_w(&mut e, "Data\\NVSE\\Plugins\\supNVSE\\cache");
    assert_eq!(call(&mut e, k32("CreateDirectoryW"), &[new, 0]), 1);
    let orphan = put_w(&mut e, "Data\\none\\cache");
    assert_eq!(call(&mut e, k32("CreateDirectoryW"), &[orphan, 0]), 0);
    assert_eq!(last_error(&mut e), 3);
}
