// SPDX-License-Identifier: GPL-3.0-only
//! The kernel32 imports seven plugin DLLs still asked for (#1335: AnhNVSE, BetterCaravan,
//! Character Preset Menu, supNVSE, Modern Minimap, Cloud Upgrade, kNVSE), most of them from the
//! C runtime each links in. Each answer is chosen and written down here, from the function's
//! documented behaviour: what the host can do over its own model (files through the mod-files
//! seam, the clock, the heap), and a documented failure where the thing does not exist here (no
//! second thread, no other process, no pipe, no directory listing). One thread runs plugin code,
//! so a lock is always free.

use crate::crt::{cstr, rd, rt, wr};
use crate::winapi::{
    game_folder, system_time_as_file_time, wide_name, wide_units, ERROR_FILE_NOT_FOUND,
    INVALID_HANDLE,
};
use crate::x86::Stop;
use crate::{state, HostFn};
use engine_core::prelude::*;

const ERROR_ACCESS_DENIED: u32 = 5;
const ERROR_INVALID_HANDLE: u32 = 6;
const ERROR_NO_MORE_FILES: u32 = 18;
const ERROR_NOT_SUPPORTED: u32 = 50;
const ERROR_INVALID_PARAMETER: u32 = 87;
const ERROR_INSUFFICIENT_BUFFER: u32 = 122;
const ERROR_INVALID_FLAGS: u32 = 1004;
const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
const FILE_ATTRIBUTE_NORMAL: u32 = 0x80;
/// 100 ns ticks from 1601-01-01 to 1970-01-01.
const EPOCH_1970: u64 = 116_444_736_000_000_000;

fn fail(e: &mut Engine, code: u32, answer: u32) -> Result<u32, Stop> {
    rt(e).last_error = code;
    Ok(answer)
}

pub(crate) fn who(e: &mut Engine) -> String {
    let st = state(e);
    st.running
        .last()
        .map_or_else(String::new, |&i| st.plugins[i].file.clone())
}

// ---- directory listing, deleting and copying: not done -----------------------------------

/// `FindFirstFileA/W(name, data)` and `FindFirstFileExW(name, level, data, op, filter, flags)`:
/// no file (`INVALID_HANDLE_VALUE`, `ERROR_FILE_NOT_FOUND`). The host lists no folder for a
/// plugin: a plugin that looks for its own files by pattern finds none and goes on as on an
/// empty folder.
fn find_first(e: &mut Engine, _: &[u32]) -> Result<u32, Stop> {
    fail(e, ERROR_FILE_NOT_FOUND, INVALID_HANDLE)
}
/// `FindNextFileA/W(handle, data)`: no more files (no search was ever opened).
fn find_next(e: &mut Engine, _: &[u32]) -> Result<u32, Stop> {
    fail(e, ERROR_NO_MORE_FILES, 0)
}
/// `DeleteFileA/W`, `CopyFileW`, `SetFileInformationByHandle` (rename or delete through a handle):
/// refused with `ERROR_ACCESS_DENIED`; a plugin removes, copies or renames no file here.
fn access_denied(e: &mut Engine, _: &[u32]) -> Result<u32, Stop> {
    fail(e, ERROR_ACCESS_DENIED, 0)
}

// ---- file attributes and information over the mod-files seam ------------------------------

/// The attributes of a name: a folder, a file the mod-files seam can read, or none.
fn attributes(e: &mut Engine, name: &[u8]) -> Option<(u32, u64)> {
    if engine_core::mod_files::directory_exists(e, name) {
        return Some((FILE_ATTRIBUTE_DIRECTORY, 0));
    }
    engine_core::mod_files::read(e, name).map(|d| (FILE_ATTRIBUTE_NORMAL, d.len() as u64))
}
/// `GetFileAttributesA(name)`: `FILE_ATTRIBUTE_DIRECTORY` for a folder, `FILE_ATTRIBUTE_NORMAL`
/// for a file the mod-files seam reads, else `INVALID_FILE_ATTRIBUTES` and `ERROR_FILE_NOT_FOUND`.
fn file_attributes_a(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    let name = cstr(e, a[0])?;
    match attributes(e, &name) {
        Some((at, _)) => Ok(at),
        None => fail(e, ERROR_FILE_NOT_FOUND, u32::MAX),
    }
}
/// `GetFileAttributesExA(name, level, data)`: the `WIN32_FILE_ATTRIBUTE_DATA` (attributes, three
/// zero times, the size high word first), as [`file_attributes_a`] finds the name.
fn file_attributes_ex_a(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    let name = cstr(e, a[0])?;
    let Some((at, size)) = attributes(e, &name) else {
        return fail(e, ERROR_FILE_NOT_FOUND, 0);
    };
    let mut data = [0u8; 36];
    data[..4].copy_from_slice(&at.to_le_bytes());
    data[28..32].copy_from_slice(&((size >> 32) as u32).to_le_bytes());
    data[32..36].copy_from_slice(&(size as u32).to_le_bytes());
    wr(e, a[2], &data)?;
    Ok(1)
}
/// `GetFileAttributesW(name)`: [`file_attributes_a`] for a UTF-16 name.
fn file_attributes_w(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    let name = wide_name(e, a[0])?;
    match attributes(e, &name) {
        Some((at, _)) => Ok(at),
        None => fail(e, ERROR_FILE_NOT_FOUND, u32::MAX),
    }
}
/// `GetFileAttributesExW(name, level, data)`: [`file_attributes_ex_a`] for a UTF-16 name. The
/// C++ library's `std::filesystem::status` asks this first (`__std_fs_get_stats`): a folder
/// answers `FILE_ATTRIBUTE_DIRECTORY`, a missing name `ERROR_FILE_NOT_FOUND`, which the library
/// takes as "not found" rather than an error (#1363).
fn file_attributes_ex_w(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    let name = wide_name(e, a[0])?;
    let p = e.mem.alloc_asked(name.len() as u32 + 1);
    e.mem.write(p, &name);
    e.mem.set_u8(p + name.len() as u32, 0);
    let r = file_attributes_ex_a(e, &[p, a[1], a[2]]);
    e.mem.free_asked(p);
    r
}
/// `CreateDirectoryW(name, security)`: a mod's folder through the mod-files seam; its error
/// (`ERROR_ALREADY_EXISTS`, `ERROR_PATH_NOT_FOUND`, `ERROR_ACCESS_DENIED` outside the game's
/// folder) is the last error, as `std::filesystem::create_directories` reads it.
fn create_directory_w(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    let name = wide_name(e, a[0])?;
    match engine_core::mod_files::create_directory_or_error(e, &name) {
        Ok(()) => Ok(1),
        Err(code) => fail(e, code, 0),
    }
}
/// The size of an open file, or none for a handle that is not one.
fn open_size(e: &mut Engine, h: u32) -> Option<u64> {
    rt(e).files.get(&h).map(|f| f.data.len() as u64)
}
/// `GetFileInformationByHandle(h, info)`: an open file's `BY_HANDLE_FILE_INFORMATION`: a normal
/// file, zero times, volume 0, its size, one link, index 0.
fn file_information(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    let Some(size) = open_size(e, a[0]) else {
        return fail(e, ERROR_INVALID_HANDLE, 0);
    };
    let mut info = [0u8; 52];
    info[..4].copy_from_slice(&FILE_ATTRIBUTE_NORMAL.to_le_bytes());
    info[32..36].copy_from_slice(&((size >> 32) as u32).to_le_bytes());
    info[36..40].copy_from_slice(&(size as u32).to_le_bytes());
    info[40..44].copy_from_slice(&1u32.to_le_bytes());
    wr(e, a[1], &info)?;
    Ok(1)
}
/// `GetFileInformationByHandleEx(h, class, info, size)` for an open file: `FileBasicInfo` (0:
/// zero times, normal attributes) and `FileStandardInfo` (1: the size, one link, not a folder);
/// any other class `ERROR_NOT_SUPPORTED`.
fn file_information_ex(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    let Some(size) = open_size(e, a[0]) else {
        return fail(e, ERROR_INVALID_HANDLE, 0);
    };
    let info: Vec<u8> = match a[1] {
        0 => {
            let mut b = vec![0u8; 40];
            b[32..36].copy_from_slice(&FILE_ATTRIBUTE_NORMAL.to_le_bytes());
            b
        }
        1 => {
            let mut b = vec![0u8; 24];
            b[..8].copy_from_slice(&size.to_le_bytes());
            b[8..16].copy_from_slice(&size.to_le_bytes());
            b[16..20].copy_from_slice(&1u32.to_le_bytes());
            b
        }
        _ => return fail(e, ERROR_NOT_SUPPORTED, 0),
    };
    if (a[3] as usize) < info.len() {
        return fail(e, ERROR_INSUFFICIENT_BUFFER, 0);
    }
    wr(e, a[2], &info)?;
    Ok(1)
}
/// `GetFileTime(h, created, accessed, written)`: zero times for an open file.
fn file_time(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    if open_size(e, a[0]).is_none() {
        return fail(e, ERROR_INVALID_HANDLE, 0);
    }
    for &p in &a[1..4] {
        if p != 0 {
            wr(e, p, &[0u8; 8])?;
        }
    }
    Ok(1)
}
/// `CreateFile2(name, access, share, disposition, params)`: `CreateFileW` with no attributes.
fn create_file2(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    let f = crate::winapi::lookup("kernel32.dll", "CreateFileW")
        .expect("CreateFileW")
        .0;
    f(e, &[a[0], a[1], a[2], 0, a[3], 0, 0])
}

// ---- paths -----------------------------------------------------------------------------

/// A full path: a name with a drive or a leading backslash as it is, any other after the game's
/// folder (the process's current directory); `/` read as `\`.
fn full_path(e: &mut Engine, name: &[u8]) -> Vec<u8> {
    let name: Vec<u8> = name
        .iter()
        .map(|&c| if c == b'/' { b'\\' } else { c })
        .collect();
    if name.get(1) == Some(&b':') || name.first() == Some(&b'\\') {
        return name;
    }
    let mut s = game_folder(e);
    s.push(b'\\');
    s.extend_from_slice(&name);
    s
}
/// Writes `s` as Windows does for a path query with a buffer of `size` characters: too small,
/// the size needed with its NUL and nothing written; else the text, a NUL, and its length.
fn put_path(e: &mut Engine, s: &[u8], buf: u32, size: u32, wide: bool) -> Result<u32, Stop> {
    let n = s.len() as u32;
    if size <= n {
        return Ok(n + 1);
    }
    let mut out = Vec::new();
    for &c in s.iter().chain(std::iter::once(&0)) {
        if wide {
            out.extend_from_slice(&u16::from(c).to_le_bytes());
        } else {
            out.push(c);
        }
    }
    wr(e, buf, &out)?;
    Ok(n)
}
/// `GetFullPathNameA(name, size, buffer, *file_part)`: [`full_path`]; the file part points past
/// the last backslash.
fn full_path_name_a(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    let name = cstr(e, a[0])?;
    let s = full_path(e, &name);
    let n = put_path(e, &s, a[2], a[1], false)?;
    if a[3] != 0 && n < a[1] {
        let cut = s.iter().rposition(|&c| c == b'\\').map_or(0, |i| i + 1);
        wr(e, a[3], &(a[2] + cut as u32).to_le_bytes())?;
    }
    Ok(n)
}
/// `GetFullPathNameW`: the same in UTF-16, sizes in characters.
fn full_path_name_w(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    let name = wide_name(e, a[0])?;
    let s = full_path(e, &name);
    let n = put_path(e, &s, a[2], a[1], true)?;
    if a[3] != 0 && n < a[1] {
        let cut = s.iter().rposition(|&c| c == b'\\').map_or(0, |i| i + 1);
        wr(e, a[3], &(a[2] + 2 * cut as u32).to_le_bytes())?;
    }
    Ok(n)
}
/// `GetCurrentDirectoryW(size, buffer)`: the game's folder in UTF-16, as the A form.
fn current_directory_w(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    let s = game_folder(e);
    put_path(e, &s, a[1], a[0], true)
}
/// `GetTempPathA(size, buffer)`: the game's folder with a trailing backslash: a plugin's
/// temporary file goes through the mod-files seam as its other files do.
fn temp_path_a(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    let mut s = game_folder(e);
    s.push(b'\\');
    put_path(e, &s, a[1], a[0], false)
}
/// `GetDriveTypeW(root)`: `DRIVE_FIXED` (3).
fn drive_type(_: &mut Engine, _: &[u32]) -> Result<u32, Stop> {
    Ok(3)
}

// ---- threads, processes, pipes: none here ----------------------------------------------------

/// `CreateThread(...)`: a task for the game's thread, not a second thread ([`crate::threads`]).
fn create_thread(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    crate::threads::create_thread(e, a)
}
/// `ExitThread(code)` and `FreeLibraryAndExitThread(module, code)`: end the started thread whose
/// function runs; on the game's own thread the call stops.
fn exit_thread(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    crate::threads::exit_thread(e, a[0])
}
fn free_library_and_exit_thread(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    crate::threads::exit_thread(e, a[1])
}
/// `GetExitCodeThread(thread, code_out)`: a started thread's result, `STILL_ACTIVE` until it
/// ended; any other handle is no thread (`ERROR_INVALID_HANDLE`).
fn exit_code_thread(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    match crate::threads::exit_code(e, a[0], a[1]) {
        Some(r) => r,
        None => fail(e, ERROR_INVALID_HANDLE, 0),
    }
}
/// `CreateProcessW`, `CreateNamedPipeA`, `CreateToolhelp32Snapshot`: not done here
/// (`ERROR_NOT_SUPPORTED`); the handle-returning ones answer `INVALID_HANDLE_VALUE`, the others 0.
fn not_supported(e: &mut Engine, _: &[u32]) -> Result<u32, Stop> {
    fail(e, ERROR_NOT_SUPPORTED, 0)
}
fn not_supported_handle(e: &mut Engine, _: &[u32]) -> Result<u32, Stop> {
    fail(e, ERROR_NOT_SUPPORTED, INVALID_HANDLE)
}
/// `GetExitCodeProcess`, `ConnectNamedPipe`, `DisconnectNamedPipe`,
/// `PeekNamedPipe`: no such handle exists here (`ERROR_INVALID_HANDLE`).
fn invalid_handle(e: &mut Engine, _: &[u32]) -> Result<u32, Stop> {
    fail(e, ERROR_INVALID_HANDLE, 0)
}
/// `Process32First/Next(snapshot, entry)`: no process listed.
fn no_more(e: &mut Engine, _: &[u32]) -> Result<u32, Stop> {
    fail(e, ERROR_NO_MORE_FILES, 0)
}
/// `K32EnumProcessModules(process, modules, bytes, *needed)`: the game's module, then every
/// loaded plugin and runtime DLL, as many as `bytes` holds; `needed` is the whole list's size.
fn enum_process_modules(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    let mut list = vec![0x0040_0000u32];
    list.extend(
        state(e)
            .plugins
            .iter()
            .filter(|p| p.base != 0)
            .map(|p| p.base),
    );
    let fit = (a[2] / 4) as usize;
    let words: Vec<u8> = list
        .iter()
        .take(fit)
        .flat_map(|w| w.to_le_bytes())
        .collect();
    if !words.is_empty() {
        wr(e, a[1], &words)?;
    }
    if a[3] != 0 {
        wr(e, a[3], &(4 * list.len() as u32).to_le_bytes())?;
    }
    Ok(1)
}

// ---- locks, heap, memory -----------------------------------------------------------------

/// `TryAcquireSRWLockExclusive(lock)`: taken (one thread runs).
fn one(_: &mut Engine, _: &[u32]) -> Result<u32, Stop> {
    Ok(1)
}
/// `HeapQueryInformation(heap, class, info, length, *returned)`: for
/// `HeapCompatibilityInformation` (0) the low-fragmentation heap (2); other classes
/// `ERROR_INVALID_PARAMETER`.
fn heap_query(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    if a[1] != 0 || (a[3] < 4 && a[2] != 0) {
        return fail(e, ERROR_INVALID_PARAMETER, 0);
    }
    if a[2] != 0 {
        wr(e, a[2], &2u32.to_le_bytes())?;
    }
    if a[4] != 0 {
        wr(e, a[4], &4u32.to_le_bytes())?;
    }
    Ok(1)
}
/// `GlobalAlloc(flags, size)`: a fixed block (so `GlobalLock` answers it), zeroed with
/// `GMEM_ZEROINIT` (0x40).
fn global_alloc(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    let size = a[1].max(1);
    let p = e.mem.alloc_asked(size);
    if a[0] & 0x40 != 0 {
        e.mem.zero(p, size);
    }
    Ok(p)
}
/// `GlobalLock(h)`: the block itself.
fn global_lock(_: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    Ok(a[0])
}
/// `GlobalUnlock(h)`: 0 with no error (a fixed block is never locked).
fn global_unlock(e: &mut Engine, _: &[u32]) -> Result<u32, Stop> {
    fail(e, 0, 0)
}
/// `GlobalFree(h)`: freed, `NULL` for done.
fn global_free(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    if a[0] != 0 && e.mem.asked_size(a[0]).is_some() {
        e.mem.free_asked(a[0]);
    }
    Ok(0)
}
/// `GlobalMemoryStatusEx(*status)`: a 32-bit process that is large-address aware on a 64-bit
/// Windows with 4 GiB of memory, half of it free: 4 GiB physical (2 free), an 8 GiB page file
/// (4 free), 4 GiB less 128 KiB of address space (2 GiB free). Fixed numbers, not this machine's.
fn memory_status(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    const GIB: u64 = 1 << 30;
    let mut m = Vec::with_capacity(64);
    m.extend_from_slice(&64u32.to_le_bytes());
    m.extend_from_slice(&50u32.to_le_bytes());
    for v in [
        4 * GIB,
        2 * GIB,
        8 * GIB,
        4 * GIB,
        4 * GIB - (128 << 10),
        2 * GIB,
        0,
    ] {
        m.extend_from_slice(&v.to_le_bytes());
    }
    wr(e, a[0], &m)?;
    Ok(1)
}
/// `GetSystemInfo(*info)`: one x86 processor (Pentium class, level 6), 4 KiB pages, 64 KiB
/// allocation granularity, application addresses `0x00010000..=0x7FFEFFFF`.
fn system_info(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    let words: [u32; 9] = [0, 4096, 0x0001_0000, 0x7ffe_ffff, 1, 1, 586, 0x0001_0000, 6];
    let mut b: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
    // wProcessorLevel (6) and wProcessorRevision (0) are 16-bit: the last word splits in two.
    b.truncate(32);
    b.extend_from_slice(&6u16.to_le_bytes());
    b.extend_from_slice(&0u16.to_le_bytes());
    wr(e, a[0], &b)?;
    Ok(0)
}

// ---- time ------------------------------------------------------------------------------

/// `FileTimeToSystemTime(*file_time, *system_time)`: the 100 ns count since 1601 as a
/// `SYSTEMTIME`; a time before 1970 is refused (`ERROR_INVALID_PARAMETER`).
fn file_time_to_system_time(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    let b = rd(e, a[0], 8)?;
    let t = u64::from_le_bytes(b.try_into().expect("8 bytes"));
    let Some(since) = t.checked_sub(EPOCH_1970) else {
        return fail(e, ERROR_INVALID_PARAMETER, 0);
    };
    wr(e, a[1], &crate::winapi::system_time_fields(since / 10_000))?;
    Ok(1)
}
/// `SystemTimeToTzSpecificLocalTime(zone, *utc, *local)`: the same time (the host answers UTC
/// with no daylight time, as `GetTimeZoneInformation` does).
fn tz_local_time(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    let b = rd(e, a[1], 16)?;
    wr(e, a[2], &b)?;
    Ok(1)
}
/// The 16-bit fields of a `SYSTEMTIME`.
fn fields(e: &mut Engine, at: u32) -> Result<[u16; 8], Stop> {
    let b = rd(e, at, 16)?;
    let mut f = [0u16; 8];
    for (i, v) in f.iter_mut().enumerate() {
        *v = u16::from_le_bytes([b[2 * i], b[2 * i + 1]]);
    }
    Ok(f)
}
/// The current time's fields (UTC), for a call with no time given.
fn now_fields() -> [u16; 8] {
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64);
    let b = crate::winapi::system_time_fields(ms);
    let mut f = [0u16; 8];
    for (i, v) in f.iter_mut().enumerate() {
        *v = u16::from_le_bytes([b[2 * i], b[2 * i + 1]]);
    }
    f
}
const DAYS: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];
const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
/// A date or time picture as English (United States) formats it: `d dd ddd dddd`, `M MM MMM
/// MMMM`, `y yy yyyy`, `h hh H HH m mm s ss t tt`, text in single quotes as it is.
pub(crate) fn picture(pic: &str, f: [u16; 8]) -> String {
    let [year, month, weekday, day, hour, minute, second, _] = f.map(usize::from);
    let mut out = String::new();
    let c: Vec<char> = pic.chars().collect();
    let mut i = 0;
    while i < c.len() {
        let ch = c[i];
        if ch == '\'' {
            i += 1;
            while i < c.len() && c[i] != '\'' {
                out.push(c[i]);
                i += 1;
            }
            i += 1;
            continue;
        }
        let mut n = 1;
        while i + n < c.len() && c[i + n] == ch {
            n += 1;
        }
        let h12 = if hour % 12 == 0 { 12 } else { hour % 12 };
        let two = |v: usize| format!("{v:02}");
        let s = match (ch, n) {
            ('d', 1) => day.to_string(),
            ('d', 2) => two(day),
            ('d', 3) => DAYS[weekday % 7][..3].to_string(),
            ('d', _) => DAYS[weekday % 7].to_string(),
            ('M', 1) => month.to_string(),
            ('M', 2) => two(month),
            ('M', 3) => MONTHS[(month + 11) % 12][..3].to_string(),
            ('M', _) => MONTHS[(month + 11) % 12].to_string(),
            ('y', 1) => (year % 100).to_string(),
            ('y', 2) => two(year % 100),
            ('y', _) => year.to_string(),
            ('h', 1) => h12.to_string(),
            ('h', _) => two(h12),
            ('H', 1) => hour.to_string(),
            ('H', _) => two(hour),
            ('m', 1) => minute.to_string(),
            ('m', _) => two(minute),
            ('s', 1) => second.to_string(),
            ('s', _) => two(second),
            ('t', 1) => (if hour < 12 { "A" } else { "P" }).to_string(),
            ('t', _) => (if hour < 12 { "AM" } else { "PM" }).to_string(),
            _ => ch.to_string().repeat(n),
        };
        out.push_str(&s);
        i += n;
    }
    out
}
/// The picture a call gave (UTF-16), or the English (United States) default.
fn picture_arg(e: &mut Engine, at: u32, default: &str) -> Result<String, Stop> {
    if at == 0 {
        return Ok(default.to_string());
    }
    Ok(String::from_utf16_lossy(&wide_units(e, at, u32::MAX)?)
        .trim_end_matches('\0')
        .to_string())
}
/// Writes a formatted date or time as `GetDateFormatW` does: a size of 0 asks for the length with
/// its NUL; a buffer too small is `ERROR_INSUFFICIENT_BUFFER`.
fn put_formatted(e: &mut Engine, s: &str, buf: u32, size: u32) -> Result<u32, Stop> {
    let mut units: Vec<u16> = s.encode_utf16().collect();
    units.push(0);
    let n = units.len() as u32;
    if size == 0 {
        return Ok(n);
    }
    if size < n {
        return fail(e, ERROR_INSUFFICIENT_BUFFER, 0);
    }
    let b: Vec<u8> = units.iter().flat_map(|u| u.to_le_bytes()).collect();
    wr(e, buf, &b)?;
    Ok(n)
}
/// `GetDateFormatW(lcid, flags, *time, picture, buffer, size)`: English (United States) for
/// every locale; no picture: `M/d/yyyy`, or `dddd, MMMM d, yyyy` with `DATE_LONGDATE` (2).
fn date_format_w(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    let f = if a[2] == 0 {
        now_fields()
    } else {
        fields(e, a[2])?
    };
    let default = if a[1] & 2 != 0 {
        "dddd, MMMM d, yyyy"
    } else {
        "M/d/yyyy"
    };
    let pic = picture_arg(e, a[3], default)?;
    put_formatted(e, &picture(&pic, f), a[4], a[5])
}
/// `GetTimeFormatW(lcid, flags, *time, picture, buffer, size)`: English (United States); no
/// picture: `h:mm:ss tt`.
fn time_format_w(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    let f = if a[2] == 0 {
        now_fields()
    } else {
        fields(e, a[2])?
    };
    let pic = picture_arg(e, a[3], "h:mm:ss tt")?;
    put_formatted(e, &picture(&pic, f), a[4], a[5])
}

// ---- locale: English (United States) -----------------------------------------------------

/// What `GetLocaleInfo*` answers for a `LCTYPE` (without its flags): text, or a number for
/// `LOCALE_RETURN_NUMBER`. The answers are English (United States); others `ERROR_INVALID_FLAGS`.
fn locale_value(kind: u32) -> Option<&'static str> {
    Some(match kind {
        0x02 | 0x1001 => "English",       // LOCALE_SLANGUAGE, LOCALE_SENGLANGUAGE
        0x03 => "ENU",                    // LOCALE_SABBREVLANGNAME
        0x06 | 0x1002 => "United States", // LOCALE_SCOUNTRY, LOCALE_SENGCOUNTRY
        0x07 => "USA",                    // LOCALE_SABBREVCTRYNAME
        0x0b => "437",                    // LOCALE_IDEFAULTCODEPAGE
        0x0c => ",",                      // LOCALE_SLIST
        0x0e => ".",                      // LOCALE_SDECIMAL
        0x0f => ",",                      // LOCALE_STHOUSAND
        0x10 => "3;0",                    // LOCALE_SGROUPING
        0x14 => "$",                      // LOCALE_SCURRENCY
        0x1f => "M/d/yyyy",               // LOCALE_SSHORTDATE
        0x20 => "dddd, MMMM d, yyyy",     // LOCALE_SLONGDATE
        0x59 => "en",                     // LOCALE_SISO639LANGNAME
        0x5a => "US",                     // LOCALE_SISO3166CTRYNAME
        0x5c => "en-US",                  // LOCALE_SNAME
        0x1003 => "h:mm:ss tt",           // LOCALE_STIMEFORMAT
        0x1004 => "1252",                 // LOCALE_IDEFAULTANSICODEPAGE
        _ => return None,
    })
}
/// `GetLocaleInfoW(lcid, type, buffer, size)` and `GetLocaleInfoEx(name, type, buffer, size)`:
/// [`locale_value`] for any locale, in UTF-16 with its NUL; with `LOCALE_RETURN_NUMBER`
/// (0x20000000) the number as one 32-bit word (size counted in characters, 2).
fn locale_info(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    // The flags (`LOCALE_NOUSEROVERRIDE`, `LOCALE_USE_CP_ACP`, `LOCALE_RETURN_NUMBER`, ...) are
    // the top four bits.
    let Some(v) = locale_value(a[1] & 0x0fff_ffff) else {
        return fail(e, ERROR_INVALID_FLAGS, 0);
    };
    if a[1] & 0x2000_0000 != 0 {
        let Ok(n) = v.parse::<u32>() else {
            return fail(e, ERROR_INVALID_FLAGS, 0);
        };
        if a[3] == 0 {
            return Ok(2);
        }
        if a[3] < 2 {
            return fail(e, ERROR_INSUFFICIENT_BUFFER, 0);
        }
        wr(e, a[2], &n.to_le_bytes())?;
        return Ok(2);
    }
    put_formatted(e, v, a[2], a[3])
}
/// `GetUserDefaultLocaleName(buffer, size)`: `en-US`.
fn user_locale_name(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    put_formatted(e, "en-US", a[0], a[1])
}
/// `EnumSystemLocalesW(callback, flags)`: done, no locale enumerated (the callback is not
/// called): a C runtime that looks a locale name up this way finds none and keeps the `C` locale.
fn enum_locales(_: &mut Engine, _: &[u32]) -> Result<u32, Stop> {
    Ok(1)
}
/// The units of a counted UTF-16 string (-1: up to its NUL, without it).
fn counted(e: &mut Engine, at: u32, n: u32) -> Result<Vec<u16>, Stop> {
    let mut u = wide_units(e, at, n)?;
    if n == u32::MAX {
        u.pop();
    }
    Ok(u)
}
/// The comparison's answer: `CSTR_LESS_THAN` 1, `CSTR_EQUAL` 2, `CSTR_GREATER_THAN` 3.
fn compare(x: &[u16], y: &[u16], ignore_case: bool) -> u32 {
    let fold = |s: &[u16]| -> Vec<u32> {
        s.iter()
            .map(|&c| {
                let c = u32::from(c);
                if ignore_case {
                    char::from_u32(c)
                        .and_then(|ch| ch.to_uppercase().next())
                        .map_or(c, |u| u as u32)
                } else {
                    c
                }
            })
            .collect()
    };
    match fold(x).cmp(&fold(y)) {
        std::cmp::Ordering::Less => 1,
        std::cmp::Ordering::Equal => 2,
        std::cmp::Ordering::Greater => 3,
    }
}
/// `CompareStringW(lcid, flags, a, na, b, nb)`: by code unit (not by the locale's sort order),
/// without case for `NORM_IGNORECASE` (1).
fn compare_string_w(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    let x = counted(e, a[2], a[3])?;
    let y = counted(e, a[4], a[5])?;
    Ok(compare(&x, &y, a[1] & 1 != 0))
}
/// `CompareStringEx(name, flags, a, na, b, nb, version, reserved, param)`: as
/// [`compare_string_w`].
fn compare_string_ex(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    compare_string_w(e, &a[..6])
}
/// `CompareStringOrdinal(a, na, b, nb, ignore_case)`.
fn compare_string_ordinal(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    let x = counted(e, a[0], a[1])?;
    let y = counted(e, a[2], a[3])?;
    Ok(compare(&x, &y, a[4] != 0))
}

// ---- console and environment ---------------------------------------------------------------

/// `ReadConsoleW(h, buffer, count, *read, control)`: the end of input (done, 0 characters read):
/// no console is attached.
fn read_console_w(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    if a[3] != 0 {
        wr(e, a[3], &0u32.to_le_bytes())?;
    }
    Ok(1)
}
/// `SetEnvironmentVariableW(name, value)`: the plugins' environment ([`crate::crt::Rt::env`], what
/// `getenv_s` reads); a null value removes the name.
fn set_environment_w(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    let name = wide_name(e, a[0])?;
    if name.is_empty() {
        return fail(e, ERROR_INVALID_PARAMETER, 0);
    }
    if a[1] == 0 {
        rt(e).env.remove(&name);
    } else {
        let value = wide_name(e, a[1])?;
        rt(e).env.insert(name, value);
    }
    Ok(1)
}

/// (name, function, argument words); all stdcall.
pub const KERNEL32: &[(&str, HostFn, u32)] = &[
    ("FindFirstFileA", find_first, 2),
    ("FindFirstFileW", find_first, 2),
    ("FindFirstFileExW", find_first, 6),
    ("FindNextFileA", find_next, 2),
    ("FindNextFileW", find_next, 2),
    ("DeleteFileA", access_denied, 1),
    ("DeleteFileW", access_denied, 1),
    ("CopyFileW", access_denied, 3),
    ("SetFileInformationByHandle", access_denied, 4),
    ("GetFileAttributesA", file_attributes_a, 1),
    ("GetFileAttributesExA", file_attributes_ex_a, 3),
    ("GetFileAttributesW", file_attributes_w, 1),
    ("GetFileAttributesExW", file_attributes_ex_w, 3),
    ("CreateDirectoryW", create_directory_w, 2),
    ("GetFileInformationByHandle", file_information, 2),
    ("GetFileInformationByHandleEx", file_information_ex, 4),
    ("GetFileTime", file_time, 4),
    ("CreateFile2", create_file2, 5),
    ("GetFullPathNameA", full_path_name_a, 4),
    ("GetFullPathNameW", full_path_name_w, 4),
    ("GetCurrentDirectoryW", current_directory_w, 2),
    ("GetTempPathA", temp_path_a, 2),
    ("GetDriveTypeW", drive_type, 1),
    ("CreateThread", create_thread, 6),
    ("ExitThread", exit_thread, 1),
    ("FreeLibraryAndExitThread", free_library_and_exit_thread, 2),
    ("GetExitCodeThread", exit_code_thread, 2),
    ("CreateProcessW", not_supported, 10),
    ("GetExitCodeProcess", invalid_handle, 2),
    ("CreateNamedPipeA", not_supported_handle, 8),
    ("ConnectNamedPipe", invalid_handle, 2),
    ("DisconnectNamedPipe", invalid_handle, 1),
    ("PeekNamedPipe", invalid_handle, 6),
    ("CreateToolhelp32Snapshot", not_supported_handle, 2),
    ("Process32First", no_more, 2),
    ("Process32Next", no_more, 2),
    ("K32EnumProcessModules", enum_process_modules, 4),
    ("TryAcquireSRWLockExclusive", one, 1),
    ("HeapValidate", one, 3),
    ("HeapQueryInformation", heap_query, 5),
    ("GlobalAlloc", global_alloc, 2),
    ("GlobalLock", global_lock, 1),
    ("GlobalUnlock", global_unlock, 1),
    ("GlobalFree", global_free, 1),
    ("GlobalMemoryStatusEx", memory_status, 1),
    ("GetSystemInfo", system_info, 1),
    (
        "GetSystemTimePreciseAsFileTime",
        system_time_as_file_time,
        1,
    ),
    ("FileTimeToSystemTime", file_time_to_system_time, 2),
    ("SystemTimeToTzSpecificLocalTime", tz_local_time, 3),
    ("GetDateFormatW", date_format_w, 6),
    ("GetTimeFormatW", time_format_w, 6),
    ("GetLocaleInfoW", locale_info, 4),
    ("GetLocaleInfoEx", locale_info, 4),
    ("GetUserDefaultLocaleName", user_locale_name, 2),
    ("EnumSystemLocalesW", enum_locales, 2),
    ("CompareStringW", compare_string_w, 6),
    ("CompareStringEx", compare_string_ex, 9),
    ("CompareStringOrdinal", compare_string_ordinal, 5),
    ("ReadConsoleW", read_console_w, 5),
    ("SetEnvironmentVariableW", set_environment_w, 2),
];

/// The shim for a kernel32 import this file answers: (function, argument words).
pub fn lookup(dll: &str, name: &str) -> Option<(HostFn, u32)> {
    if !dll.eq_ignore_ascii_case("kernel32.dll") {
        return None;
    }
    KERNEL32.iter().find(|s| s.0 == name).map(|s| (s.1, s.2))
}

#[cfg(test)]
#[path = "imports_tests.rs"]
pub(crate) mod tests;
