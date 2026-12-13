// SPDX-License-Identifier: GPL-3.0-only
//! The window, drawing, COM and shell imports of the plugin DLLs (#1335: user32, gdi32, ole32,
//! shell32), answered as "not available": there is no window a plugin can reach (the game's
//! window belongs to the engine's own layer), no device context, no clipboard, no input queue, no
//! COM class and no shell. Each answer is the documented failure value, so a plugin that checks
//! it takes its own "could not" path; none of them stops the call. The one exception is
//! `CharUpperBuffW`, a string function, done.
//!
//! Not built, with the reason: gdiplus (29 imports, supNVSE's screenshots: an image library over
//! a device the engine does not have), wininet (9, a web request: the engine makes no network
//! connection for a plugin), msvcp140 (the C++ library: the names `msvcp.rs` does not have yet, or the user's
//! own file: ADR-0018 "The C++ runtime"), oleaut32 (6, by ordinal: `BSTR` and `VARIANT` helpers reached only
//! through a COM object, which ole32 here never makes).

use crate::crt::{rd, rt, wr};
use crate::x86::Stop;
use crate::HostFn;
use engine_core::prelude::*;

const ERROR_ACCESS_DENIED: u32 = 5;
const ERROR_NOT_SUPPORTED: u32 = 50;
const ERROR_INVALID_WINDOW_HANDLE: u32 = 1400;
/// `REGDB_E_CLASSNOTREG`.
const CLASS_NOT_REGISTERED: u32 = 0x8004_0154;
/// `CO_E_CLASSSTRING`.
const BAD_CLASS_STRING: u32 = 0x8004_01f3;
/// `E_NOTIMPL`.
const NOT_IMPLEMENTED: u32 = 0x8000_4001;
/// `STG_E_FILENOTFOUND`, `STG_E_ACCESSDENIED`.
const STG_FILE_NOT_FOUND: u32 = 0x8003_0002;
const STG_ACCESS_DENIED: u32 = 0x8003_0005;

fn zero(_: &mut Engine, _: &[u32]) -> Result<u32, Stop> {
    Ok(0)
}
fn one(_: &mut Engine, _: &[u32]) -> Result<u32, Stop> {
    Ok(1)
}
/// 0 with `ERROR_INVALID_WINDOW_HANDLE`: no window of the plugin's exists to ask about.
fn no_window(e: &mut Engine, _: &[u32]) -> Result<u32, Stop> {
    rt(e).last_error = ERROR_INVALID_WINDOW_HANDLE;
    Ok(0)
}
/// 0 (`NULL`) with `ERROR_NOT_SUPPORTED`: a window, hook, device context or bitmap is not made.
fn not_made(e: &mut Engine, _: &[u32]) -> Result<u32, Stop> {
    rt(e).last_error = ERROR_NOT_SUPPORTED;
    Ok(0)
}
/// The clipboard: `OpenClipboard` is refused (`ERROR_ACCESS_DENIED`), so the rest is not reached;
/// they answer the failure too.
fn no_clipboard(e: &mut Engine, _: &[u32]) -> Result<u32, Stop> {
    rt(e).last_error = ERROR_ACCESS_DENIED;
    Ok(0)
}
/// `CharUpperBuffW(text, count)`: each of `count` UTF-16 units upper case in place (where the
/// upper case is one unit); answers `count`.
fn char_upper_buff_w(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    let b = rd(e, a[0], a[1].saturating_mul(2))?;
    let mut out = Vec::with_capacity(b.len());
    for u in b.chunks_exact(2) {
        let c = u16::from_le_bytes([u[0], u[1]]);
        let up = char::from_u32(u32::from(c))
            .map(|ch| ch.to_uppercase().collect::<Vec<char>>())
            .and_then(|m| match m[..] {
                [x] if (x as u32) < 0x1_0000 => Some(x as u16),
                _ => None,
            })
            .unwrap_or(c);
        out.extend_from_slice(&up.to_le_bytes());
    }
    wr(e, a[0], &out)?;
    Ok(a[1])
}
/// `CoInitialize(reserved)` / `CoInitializeEx(reserved, model)`: `S_OK`, so a plugin goes on to
/// ask for its class and is told it is not registered.
fn co_initialize(_: &mut Engine, _: &[u32]) -> Result<u32, Stop> {
    Ok(0)
}
/// Clears the out pointer an interface-returning function was given, and answers `hr`.
fn null_out(e: &mut Engine, at: u32, hr: u32) -> Result<u32, Stop> {
    if at != 0 {
        wr(e, at, &0u32.to_le_bytes())?;
    }
    Ok(hr)
}
/// `CoCreateInstance(clsid, outer, context, iid, *object)`: no class is registered.
fn co_create_instance(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    null_out(e, a[4], CLASS_NOT_REGISTERED)
}
/// `CLSIDFromProgID(name, *clsid)`: no program id is known (the GUID is zeroed).
fn clsid_from_prog_id(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    if a[1] != 0 {
        wr(e, a[1], &[0u8; 16])?;
    }
    Ok(BAD_CLASS_STRING)
}
/// `CoTaskMemFree(block)`: a block the host's heap gave is freed; anything else is left.
fn co_task_mem_free(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    if a[0] != 0 && e.mem.asked_size(a[0]).is_some() {
        e.mem.free_asked(a[0]);
    }
    Ok(0)
}
/// `CreateStreamOnHGlobal(memory, delete, *stream)`: `E_NOTIMPL`, no stream.
fn create_stream(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    null_out(e, a[2], NOT_IMPLEMENTED)
}
/// `StgCreateDocfile(name, mode, reserved, *storage)`: refused (`STG_E_ACCESSDENIED`).
fn stg_create(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    null_out(e, a[3], STG_ACCESS_DENIED)
}
/// `StgOpenStorage(name, priority, mode, exclude, reserved, *storage)`: `STG_E_FILENOTFOUND`.
fn stg_open(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    null_out(e, a[5], STG_FILE_NOT_FOUND)
}
/// `ShellExecuteA(window, verb, file, parameters, folder, show)`: no program is started;
/// `SE_ERR_ACCESSDENIED` (5, a value of 32 or less is the failure).
fn shell_execute(_: &mut Engine, _: &[u32]) -> Result<u32, Stop> {
    Ok(5)
}
/// `SHCreateItemFromParsingName(path, context, iid, *item)`: `E_NOTIMPL`, no item.
fn shell_item(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    null_out(e, a[3], NOT_IMPLEMENTED)
}

/// (name, function, argument words); all stdcall.
const USER32: &[(&str, HostFn, u32)] = &[
    // AdjustWindowRectEx(rect, style, menu, ex_style): done, the rectangle as it is (no frame).
    ("AdjustWindowRectEx", one, 4),
    ("CallNextHookEx", zero, 4),
    ("CallWindowProcA", zero, 5),
    ("CharUpperBuffW", char_upper_buff_w, 2),
    ("OpenClipboard", no_clipboard, 1),
    ("CloseClipboard", no_clipboard, 0),
    ("EmptyClipboard", no_clipboard, 0),
    ("GetClipboardData", no_clipboard, 1),
    ("SetClipboardData", no_clipboard, 2),
    ("CreateWindowExW", not_made, 12),
    ("SetWindowsHookExA", not_made, 4),
    ("GetDC", not_made, 1),
    ("UnhookWindowsHookEx", zero, 1),
    ("ReleaseDC", zero, 2),
    ("GetActiveWindow", zero, 0),
    ("GetForegroundWindow", zero, 0),
    ("GetAncestor", zero, 2),
    ("GetClientRect", no_window, 2),
    ("GetWindowLongA", no_window, 2),
    ("SetWindowLongA", no_window, 3),
    ("SetWindowPos", no_window, 7),
    ("SetForegroundWindow", zero, 1),
    ("ShowWindow", zero, 2),
    // GetCursorPos(point): not available (no cursor of the plugin's).
    ("GetCursorPos", not_made, 1),
    // SendInput(count, inputs, size): no event inserted.
    ("SendInput", zero, 3),
];

const GDI32: &[(&str, HostFn, u32)] = &[
    ("CreateCompatibleDC", not_made, 1),
    ("CreateCompatibleBitmap", not_made, 3),
    ("SelectObject", not_made, 2),
    ("BitBlt", not_made, 9),
    ("DeleteObject", zero, 1),
    // EnumFontFamiliesExA(dc, font, callback, param, flags): no font enumerated.
    ("EnumFontFamiliesExA", zero, 5),
];

const OLE32: &[(&str, HostFn, u32)] = &[
    ("CoInitialize", co_initialize, 1),
    ("CoInitializeEx", co_initialize, 2),
    ("CoUninitialize", zero, 0),
    ("CoCreateInstance", co_create_instance, 5),
    ("CLSIDFromProgID", clsid_from_prog_id, 2),
    ("CoTaskMemFree", co_task_mem_free, 1),
    ("CreateStreamOnHGlobal", create_stream, 3),
    ("StgCreateDocfile", stg_create, 4),
    ("StgOpenStorage", stg_open, 6),
];

const SHELL32: &[(&str, HostFn, u32)] = &[
    ("ShellExecuteA", shell_execute, 6),
    ("SHCreateItemFromParsingName", shell_item, 4),
];

/// The shim for a user32, gdi32, ole32 or shell32 import this file answers.
pub fn lookup(dll: &str, name: &str) -> Option<(HostFn, u32)> {
    let table = match dll.to_ascii_lowercase().as_str() {
        "user32.dll" => USER32,
        "gdi32.dll" => GDI32,
        "ole32.dll" => OLE32,
        "shell32.dll" => SHELL32,
        _ => return None,
    };
    table.iter().find(|s| s.0 == name).map(|s| (s.1, s.2))
}
