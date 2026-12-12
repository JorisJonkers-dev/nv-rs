// SPDX-License-Identifier: GPL-3.0-only
//! The override folders: `Data\Meshes\AnimGroupOverride` read at the deferred start.
//!
//! Translated from kNVSE (korri123/kNVSE at 0777ffb, `NOTICE`), `file_animations.cpp`
//! (`LoadFileAnimPaths`, `LoadModAnimPaths`, `HandleJson`, `LoadJsonEntry`, `GetLooseFiles`,
//! `GetArchiveFiles`, `CollectKFs`, `GetSortedEntries`, `ForEachForm`) and `commands_animation.cpp`
//! (`GetAnimGroupId`, `GetDirectoryAnimPaths`).
//!
//! The folder holds:
//! - a folder per mod (`<name>.esp` or `.esm`, of a loaded mod): its `_male` and `_1stperson`
//!   files are for every actor of that mod; each folder named by a form id (hexadecimal, the
//!   mod's own index replaced by its load order's) holds that form's files (a form list: each of
//!   its forms');
//! - JSON files: an array of entries `{mod, form, folder, condition, pollCondition,
//!   matchBaseAnimGroup, priority}`, each naming a folder below `AnimGroupOverride` for a form (or
//!   forms) of a mod, or for every actor; in the order of their priority (stable);
//! - BSA archives: their `meshes\animgroupoverride\` files. Not read by the port yet: an archive
//!   in that folder is opened by kNVSE itself, not by the game; it is reported as a problem.
//!
//! The read is split from the game's calls ([`Host`]), so it is tested on any machine.

use crate::names;
use crate::registry::{File, Ident, Origin, OriginKind, ProblemKind, Source};
use engine_core::prelude::*;
use serde_json::Value;
use std::collections::BTreeMap;

/// `AnimGroupOverride` below the game's folder, as kNVSE names it.
pub const ROOT: &[u8] = b"Data\\Meshes\\AnimGroupOverride";
/// What a path relative to `Data\Meshes` drops (`kMeshes`).
const MESHES: &[u8] = b"Data\\Meshes\\";

/// One entry of a folder: its name and whether it is a folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: Vec<u8>,
    pub is_dir: bool,
}

/// What the read asks of the game.
pub trait Host {
    /// The entries of a folder (relative to the game's folder), in any order; none when missing.
    fn entries(&mut self, dir: &[u8]) -> Vec<Entry>;
    /// The file's bytes, `None` when it cannot be read.
    fn read(&mut self, path: &[u8]) -> Option<Vec<u8>>;
    /// The `.kf` files the archives have in a folder relative to `Data\Meshes`, each relative to
    /// `Data\Meshes`.
    fn archive_kfs(&mut self, folder: &[u8]) -> Vec<Vec<u8>>;
    /// The load order index of a loaded mod (`DataHandler::LookupModByName`), none when not loaded.
    fn mod_index(&mut self, name: &[u8]) -> Option<u32>;
    /// Whether a form of that id exists (`LookupFormByID`).
    fn form_exists(&mut self, id: u32) -> bool;
    /// A form list's forms' ids (0 for an empty node), none when the form is no list.
    fn list_members(&mut self, id: u32) -> Option<Vec<u32>>;
}

/// A batch to register, in order.
pub type Batch = (Source, Vec<File>);

/// What the read makes: the batches in registration order, and the problems found.
#[derive(Debug, Default)]
pub struct Scan {
    pub batches: Vec<Batch>,
    pub problems: Vec<(ProblemKind, Vec<u8>)>,
}

/// A JSON entry (`JSONEntry`).
#[derive(Clone, Debug)]
struct JsonEntry {
    folder: Vec<u8>,
    form: Option<u32>,
    condition: Vec<u8>,
    priority: i64,
    poll: bool,
    match_base: bool,
    file: Vec<u8>,
}

fn join(dir: &[u8], name: &[u8]) -> Vec<u8> {
    let mut p = dir.to_vec();
    p.push(b'\\');
    p.extend_from_slice(name);
    p
}

/// `GetSortedEntries`: by upper case name, stably (as NTFS lists them).
fn sorted(host: &mut dyn Host, dir: &[u8]) -> Vec<Entry> {
    let mut entries = host.entries(dir);
    entries.sort_by_key(|e| e.name.to_ascii_uppercase());
    entries
}

fn has_extension(name: &[u8], ext: &[u8]) -> bool {
    names::extension(name).eq_ignore_ascii_case(ext)
}

/// `CollectKFs`: the `.kf` files below the folder, depth first in sorted order.
fn collect_kfs(host: &mut dyn Host, dir: &[u8], out: &mut Vec<Vec<u8>>) {
    for entry in sorted(host, dir) {
        let path = join(dir, &entry.name);
        if entry.is_dir {
            collect_kfs(host, &path, out);
        } else if has_extension(&entry.name, b".kf") {
            out.push(path);
        }
    }
}

/// `GetLooseFiles`: the `.kf` files of the folder's `_male` and `_1stperson` folders (and those
/// below them), relative to `Data\Meshes`; in each, the files directly in it first, so a later
/// conditional variant goes above the base set. `folder` starts with `Data\Meshes`.
fn loose_files(
    host: &mut dyn Host,
    folder: &[u8],
    cache: &mut BTreeMap<Vec<u8>, Vec<File>>,
) -> Vec<File> {
    if let Some(files) = cache.get(folder) {
        return files.clone();
    }
    let mut files = Vec::new();
    for entry in sorted(host, folder) {
        if !entry.is_dir {
            continue;
        }
        let first_person = entry.name.eq_ignore_ascii_case(b"_1stperson");
        if !first_person && !entry.name.eq_ignore_ascii_case(b"_male") {
            continue;
        }
        let sub = join(folder, &entry.name);
        let mut kfs = Vec::new();
        collect_kfs(host, &sub, &mut kfs);
        let (direct, deeper): (Vec<_>, Vec<_>) = kfs.into_iter().partition(|p| {
            p.iter()
                .rposition(|&b| b == b'\\')
                .is_some_and(|i| p[..i] == sub[..])
        });
        for path in direct.into_iter().chain(deeper) {
            if path.len() <= MESHES.len() {
                continue;
            }
            files.push(File {
                path: path[MESHES.len()..].to_vec(),
                first_person,
            });
        }
    }
    cache.insert(folder.to_vec(), files.clone());
    files
}

/// `GetArchiveFiles`: the archives' `.kf` files of the folder's `_1stperson` and `_male` folders
/// and the condition folders in them.
fn archive_files(host: &mut dyn Host, folder: &[u8]) -> Vec<File> {
    let base = join(b"animgroupoverride", &folder.to_ascii_lowercase());
    let mut files = Vec::new();
    for (sub, first_person) in [(&b"_1stperson"[..], true), (b"_male", false)] {
        let mut lists = vec![join(&base, sub)];
        for child in [
            &b"mod1"[..],
            b"mod2",
            b"mod3",
            b"hurt",
            b"human",
            b"male",
            b"female",
        ] {
            lists.push(join(&join(&base, sub), child));
        }
        for list in lists {
            for path in host.archive_kfs(&list) {
                files.push(File { path, first_person });
            }
        }
    }
    files
}

/// `ForEachForm`: the form, or each form of a form list (deep).
fn for_each_form(host: &mut dyn Host, form: u32, out: &mut Vec<u32>) {
    match host.list_members(form) {
        None => out.push(form),
        Some(members) => {
            for m in members.into_iter().filter(|&m| m != 0) {
                for_each_form(host, m, out);
            }
        }
    }
}

/// `LoadModAnimPaths`.
fn mod_folder(
    host: &mut dyn Host,
    scan: &mut Scan,
    path: &[u8],
    name: &[u8],
    index: u32,
    cache: &mut BTreeMap<Vec<u8>, Vec<File>>,
) {
    let source = |ident, origin: &[u8]| Source {
        ident: Some(ident),
        keep_condition: true,
        origin: Some(Origin::new(OriginKind::ModFolder, origin)),
        ..Source::default()
    };
    let files = loose_files(host, path, cache);
    if !files.is_empty() {
        scan.batches
            .push((source(Ident::module(index), name), files));
    }
    for entry in sorted(host, path) {
        if !entry.is_dir || entry.name.is_empty() || entry.name[0] == b'_' {
            continue;
        }
        let id = names::hex_to_int(&entry.name);
        if id == u32::MAX {
            let mut problem = b"Failed to convert ".to_vec();
            problem.extend_from_slice(&entry.name);
            problem.extend_from_slice(b" to a form ID");
            scan.problems.push((ProblemKind::Files, problem));
            continue;
        }
        let form = (id & 0x00ff_ffff) + (index << 24);
        if !host.form_exists(form) {
            let problem = format!(
                "{}\\{}: form {form:X} not found",
                String::from_utf8_lossy(name),
                String::from_utf8_lossy(&entry.name)
            );
            scan.problems
                .push((ProblemKind::Files, problem.into_bytes()));
            continue;
        }
        let origin = join(name, &entry.name);
        let sub = join(path, &entry.name);
        let mut forms = Vec::new();
        for_each_form(host, form, &mut forms);
        for f in forms {
            let files = loose_files(host, &sub, cache);
            if !files.is_empty() {
                scan.batches.push((source(Ident::form(f), &origin), files));
            }
        }
    }
}

/// A JSON value as `get<int>` reads it (a number, truncated, or a boolean); `Err` otherwise.
fn json_int(v: &Value) -> Result<i64, ()> {
    match v {
        Value::Number(n) => n
            .as_i64()
            .or_else(|| n.as_u64().map(|u| u as i64))
            .or_else(|| n.as_f64().map(|f| f as i64))
            .ok_or(()),
        Value::Bool(b) => Ok(i64::from(*b)),
        _ => Err(()),
    }
}

fn json_str(v: Option<&Value>) -> Result<Vec<u8>, ()> {
    match v {
        Some(Value::String(s)) => Ok(s.as_bytes().to_vec()),
        _ => Err(()),
    }
}

fn json_bool(v: &Value) -> Result<bool, ()> {
    v.as_bool().ok_or(())
}

/// `HandleJson`: the entries of one JSON file. A type error stops the file where it is (kNVSE's
/// exception), keeping the entries read before it.
fn handle_json(
    host: &mut dyn Host,
    scan: &mut Scan,
    path: &[u8],
    file: &[u8],
    out: &mut Vec<JsonEntry>,
) {
    let Some(bytes) = host.read(path) else {
        return;
    };
    if bytes.is_empty() {
        return;
    }
    let report = |scan: &mut Scan, what: &str| {
        let mut p = path.to_vec();
        p.extend_from_slice(what.as_bytes());
        scan.problems.push((ProblemKind::Files, p));
    };
    // `operator>>` reads one value; what follows it is not read.
    let value = serde_json::Deserializer::from_slice(&bytes)
        .into_iter::<Value>()
        .next();
    let Some(Ok(value)) = value else {
        report(scan, ": the JSON is incorrectly formatted");
        return;
    };
    let Value::Array(items) = value else {
        report(scan, ": not a JSON array");
        return;
    };
    let result: Result<(), ()> = (|| {
        for elem in &items {
            let Value::Object(obj) = elem else {
                continue;
            };
            let priority = match obj.get("priority") {
                Some(v) => json_int(v)?,
                None => 0,
            };
            let mod_name = match obj.get("mod") {
                Some(v) => json_str(Some(v))?,
                None => Vec::new(),
            };
            let index = if mod_name.is_empty() {
                None
            } else {
                match host.mod_index(&mod_name) {
                    Some(i) => Some(i),
                    // A mod that is not loaded: its entry is skipped.
                    None => continue,
                }
            };
            let mut folder = json_str(obj.get("folder"))?;
            for b in &mut folder {
                if *b == b'/' {
                    *b = b'\\';
                }
            }
            let start = folder
                .iter()
                .position(|&b| b != b'\\')
                .unwrap_or(folder.len());
            folder.drain(..start);
            let mut forms = Vec::new();
            if let Some(f) = obj.get("form") {
                match f {
                    Value::Array(list) => {
                        for v in list {
                            forms.push(names::hex_to_int(&json_str(Some(v))?));
                        }
                    }
                    v => forms.push(names::hex_to_int(&json_str(Some(v))?)),
                }
                if forms.contains(&u32::MAX) {
                    continue;
                }
            }
            let mut condition = Vec::new();
            let mut poll = false;
            if let Some(c) = obj.get("condition") {
                condition = json_str(Some(c))?;
                if let Some(p) = obj.get("pollCondition") {
                    poll = json_bool(p)?;
                }
            }
            let match_base = match obj.get("matchBaseAnimGroup") {
                Some(v) => json_bool(v)?,
                None => false,
            };
            let entry = JsonEntry {
                folder: folder.clone(),
                form: None,
                condition,
                priority,
                poll,
                match_base,
                file: file.to_vec(),
            };
            match index {
                Some(index) if !forms.is_empty() => {
                    for form in forms {
                        let id = (index << 24) + (form & 0x00ff_ffff);
                        if !host.form_exists(id) {
                            continue;
                        }
                        out.push(JsonEntry {
                            form: Some(id),
                            ..entry.clone()
                        });
                    }
                }
                _ => out.push(entry),
            }
        }
        Ok(())
    })();
    if result.is_err() {
        report(scan, ": the JSON is incorrectly formatted");
    }
}

/// `LoadJsonEntry`: the entry's archived files, then its loose files, each a batch of its own.
fn json_entry(
    host: &mut dyn Host,
    scan: &mut Scan,
    entry: &JsonEntry,
    cache: &mut BTreeMap<Vec<u8>, Vec<File>>,
) {
    let folder_path = join(ROOT, &entry.folder);
    let loose_exists = !host.entries(&folder_path).is_empty();
    let origin = Origin {
        kind: OriginKind::Json,
        name: entry.folder.clone(),
        json_file: entry.file.clone(),
        json_priority: entry.priority as i32,
    };
    let source = |ident| Source {
        ident: Some(ident),
        condition_text: entry.condition.clone(),
        poll: entry.poll,
        match_base: entry.match_base,
        keep_condition: true,
        origin: Some(origin.clone()),
        ..Source::default()
    };
    let mut idents = Vec::new();
    match entry.form {
        None => idents.push(Ident::EVERYONE),
        Some(form) => {
            let mut forms = Vec::new();
            for_each_form(host, form, &mut forms);
            idents.extend(forms.into_iter().map(Ident::form));
        }
    }
    let archived = archive_files(host, &entry.folder);
    for ident in idents {
        if !archived.is_empty() {
            scan.batches.push((source(ident), archived.clone()));
        }
        if loose_exists {
            let files = loose_files(host, &folder_path, cache);
            if !files.is_empty() {
                scan.batches.push((source(ident), files));
            }
        }
    }
}

/// `LoadFileAnimPaths`: every batch of the override folder, in kNVSE's order.
pub fn scan(host: &mut dyn Host) -> Scan {
    let mut scan = Scan::default();
    let mut cache = BTreeMap::new();
    let mut json = Vec::new();
    for entry in sorted(host, ROOT) {
        let path = join(ROOT, &entry.name);
        if entry.is_dir {
            if has_extension(&entry.name, b".esp") || has_extension(&entry.name, b".esm") {
                if let Some(index) = host.mod_index(&entry.name) {
                    mod_folder(host, &mut scan, &path, &entry.name, index, &mut cache);
                }
            }
        } else if has_extension(&entry.name, b".json") {
            handle_json(host, &mut scan, &path, &entry.name, &mut json);
        } else if has_extension(&entry.name, b".bsa") {
            let mut p = path.clone();
            p.extend_from_slice(b": archives in the override folder are not read yet");
            scan.problems.push((ProblemKind::Files, p));
        }
    }
    json.sort_by_key(|j| j.priority);
    for entry in &json {
        json_entry(host, &mut scan, entry, &mut cache);
    }
    scan
}

/// The exe's group names (`g_animGroupInfos`, 245 entries of 0x24 bytes at `011977d8`, the name
/// first), move type names (3 at `01197798`) and hand type names (11 at `011977a8`).
#[derive(Clone, Debug, Default)]
pub struct GroupNames {
    pub groups: Vec<Vec<u8>>,
    pub moves: Vec<Vec<u8>>,
    pub hands: Vec<Vec<u8>>,
}

const GROUP_INFOS: u32 = 0x0119_77d8;
const GROUP_INFO_SIZE: u32 = 0x24;
const GROUP_COUNT: u32 = 245;
const MOVE_TYPE_NAMES: u32 = 0x0119_7798;
const HAND_TYPE_NAMES: u32 = 0x0119_77a8;
/// `GetMoveHandAndPowerArmorTypeFromAnimName` (`005f38d0`, cdecl: name, &move, &hand, &power armor).
const MOVE_HAND_FROM_NAME: u32 = 0x005f_38d0;
/// The id of a `TESAnimGroup` (group and type bytes).
pub(crate) const ANIM_GROUP_ID: u32 = 0x0047_d3b0;

fn read_names(e: &mut Engine, at: u32, count: u32, stride: u32) -> Vec<Vec<u8>> {
    (0..count)
        .map(|i| {
            let p = e.mem.u32(at + stride * i);
            if p == 0 {
                Vec::new()
            } else {
                e.mem.cstr(p).to_vec()
            }
        })
        .collect()
}

fn group_names(e: &mut Engine) -> GroupNames {
    if let Some(n) = &e.ext::<crate::State>().group_names {
        return n.clone();
    }
    let names = GroupNames {
        groups: read_names(e, GROUP_INFOS, GROUP_COUNT, GROUP_INFO_SIZE),
        moves: read_names(e, MOVE_TYPE_NAMES, 3, 4),
        hands: read_names(e, HAND_TYPE_NAMES, 11, 4),
    };
    e.ext::<crate::State>().group_names = Some(names.clone());
    names
}

/// `GetAnimGroupId`: the full group id of a file (lower case, relative to `Data\Meshes`): from its
/// name when the name says it (the base group plus the move, hand and power armor types the game
/// reads from the path), else from the loaded file, which is let go again; `INVALID_GROUP` for
/// none.
pub fn group_of(e: &mut Engine, path: &[u8]) -> u16 {
    let n = group_names(e);
    let stem = names::stem(path);
    let base = names::base_group_name(stem, &n.moves, &n.hands);
    let id = names::simple_group_id(base, &n.groups);
    if id != names::group::INVALID && !path.contains(&0) {
        let size = (path.len() as u32 + 1 + 12 + 3) & !3;
        let (mv, hand, pa) = e.with_stack(size, |e, at| {
            let (text, out) = (at.addr(), at.addr() + 12);
            for i in 0..3 {
                e.mem.set_u32(at.addr() + 4 * i, 0);
            }
            e.mem.write(out, path);
            e.mem.set_u8(out + path.len() as u32, 0);
            e.call(MOVE_HAND_FROM_NAME, &args![out, text, text + 4, text + 8]);
            (e.mem.u32(text), e.mem.u32(text + 4), e.mem.u32(text + 8))
        });
        return id
            .wrapping_add((mv << 12) as u16)
            .wrapping_add((pa << 15) as u16)
            .wrapping_add((hand << 8) as u16);
    }
    let kf = crate::load_kf(e, path);
    if kf == 0 {
        return crate::registry::INVALID_GROUP;
    }
    let group = e.call(crate::seam::KF_MODEL_ANIM_GROUP, &args![kf]).u32();
    let id = if group == 0 {
        crate::registry::INVALID_GROUP
    } else {
        e.call(ANIM_GROUP_ID, &args![group]).u16()
    };
    e.call(crate::KF_MODEL_RELEASE, &args![kf]);
    id
}

/// The game as the read's [`Host`]: its file calls, its file finder, its data handler and forms.
pub struct Game<'a>(pub &'a mut Engine);

/// The game's file imports (`FindFirstFileA`, `FindNextFileA`, `FindClose`) as xNVSE's port
/// reaches them, and `WIN32_FIND_DATAA`'s size, attributes and name.
const FIND_FIRST_FILE_A: u32 = 0x00fd_f070;
const FIND_NEXT_FILE_A: u32 = 0x00fd_f068;
const FIND_CLOSE: u32 = 0x00fd_f064;
const FIND_DATA_SIZE: u32 = 0x140;
const FIND_DATA_NAME: u32 = 0x2c;
const INVALID_HANDLE_VALUE: u32 = 0xffff_ffff;
const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
/// `FileFinder::BuildFileList(pattern, path, archive types, list)` (cdecl): the loose and the
/// archived files matching `pattern`, each named by the directory part of `path` and its file
/// name, in a new list (0 for none). Type 1: the meshes archives.
pub(crate) const BUILD_FILE_LIST: u32 = 0x00af_e420;
pub(crate) const MESH_ARCHIVES: u32 = 1;
/// What `ModelLoader` gives such a list back with: each name freed (`00401030`), the head taken
/// off (`0063f7b0`), the emptied list deleted (`004702f0`).
const MEMORY_FREE: u32 = 0x0040_1030;
const LIST_REMOVE_HEAD: u32 = 0x0063_f7b0;
const LIST_DELETE: u32 = 0x0047_02f0;
/// `DataHandler` and its loaded files (count `+0x218`, array `+0x21c`), a file's name (`+0x20`)
/// and index (`+0x40c`).
const DATA_HANDLER: u32 = 0x011c_3f2c;
const LOADED_COUNT: u32 = 0x218;
const LOADED_MODS: u32 = 0x21c;
const MOD_NAME: u32 = 0x20;
const MOD_INDEX: u32 = 0x40c;
/// The exe's form lookup by id.
const LOOKUP_FORM: u32 = 0x0048_39c0;
/// `kFormType_BGSListForm`; its list (`+0x18`, nodes `[form, next]`).
const FORM_TYPE_LIST: u8 = 0x55;
const LIST_FORM_LIST: u32 = 0x18;

fn guest_text<R>(e: &mut Engine, text: &[u8], f: impl FnOnce(&mut Engine, u32) -> R) -> R {
    let size = (text.len() as u32 + 4) & !3;
    e.with_stack(size, |e, at| {
        e.mem.write(at.addr(), text);
        e.mem.set_u8(at.addr() + text.len() as u32, 0);
        f(e, at.addr())
    })
}

/// The files the game's file finder lists for `pattern` in the archives of `archive_types` (and
/// loose), named from `names_from`'s directory part, the list given back as the game gives its own
/// back (kNVSE's `FileFinder::FindFiles`, game_types.cpp).
pub(crate) fn file_finder(
    e: &mut Engine,
    pattern: &[u8],
    names_from: &[u8],
    archive_types: u32,
) -> Vec<Vec<u8>> {
    if pattern.len() > crate::MAX_PATH || names_from.len() > crate::MAX_PATH {
        return Vec::new();
    }
    let room = (crate::MAX_PATH as u32 + 1 + 3) & !3;
    let list = e.with_stack(2 * room, |e, at| {
        let (p, n) = (at.addr(), at.addr() + room);
        e.mem.write(p, pattern);
        e.mem.set_u8(p + pattern.len() as u32, 0);
        e.mem.write(n, names_from);
        e.mem.set_u8(n + names_from.len() as u32, 0);
        e.call(BUILD_FILE_LIST, &args![p, n, archive_types, 0u32])
            .u32()
    });
    if list == 0 {
        return Vec::new();
    }
    let mut names = Vec::new();
    let mut node = list;
    let mut nodes = 0usize;
    while node != 0 {
        let item = e.mem.u32(node);
        if item != 0 {
            names.push(e.mem.cstr(item).to_vec());
        }
        node = e.mem.u32(node + 4);
        nodes += 1;
    }
    for _ in 0..nodes {
        if e.mem.u32(list) == 0 && e.mem.u32(list + 4) == 0 {
            break;
        }
        let item = e.mem.u32(list);
        if item != 0 {
            e.call(MEMORY_FREE, &args![item]);
        }
        e.call(LIST_REMOVE_HEAD, &args![list]);
    }
    e.call(LIST_DELETE, &args![list, 1u32]);
    names
}

impl Host for Game<'_> {
    fn entries(&mut self, dir: &[u8]) -> Vec<Entry> {
        let e = &mut *self.0;
        let mut pattern = dir.to_vec();
        pattern.extend_from_slice(b"\\*");
        let mut out = Vec::new();
        e.with_stack(FIND_DATA_SIZE, |e, data| {
            let data = data.addr();
            let handle = guest_text(e, &pattern, |e, p| {
                e.call(FIND_FIRST_FILE_A, &args![p, data]).u32()
            });
            if handle == INVALID_HANDLE_VALUE {
                return;
            }
            loop {
                let name = e.mem.cstr(data + FIND_DATA_NAME).to_vec();
                if name != b"." && name != b".." && !name.is_empty() {
                    out.push(Entry {
                        name,
                        is_dir: e.mem.u32(data) & FILE_ATTRIBUTE_DIRECTORY != 0,
                    });
                }
                if e.call(FIND_NEXT_FILE_A, &args![handle, data]).u32() == 0 {
                    break;
                }
            }
            e.call(FIND_CLOSE, &args![handle]);
        });
        out
    }

    fn read(&mut self, path: &[u8]) -> Option<Vec<u8>> {
        nvse::saveload::read_file(self.0, path)
    }

    fn archive_kfs(&mut self, folder: &[u8]) -> Vec<Vec<u8>> {
        let pattern = [MESHES, folder, b"\\*.kf"].concat();
        let names_from = [folder, &b"\\*.kf"[..]].concat();
        file_finder(self.0, &pattern, &names_from, MESH_ARCHIVES)
            .into_iter()
            .filter(|n| has_extension(n, b".kf"))
            .collect()
    }

    fn mod_index(&mut self, name: &[u8]) -> Option<u32> {
        let e = &*self.0;
        let handler = e.mem.u32(DATA_HANDLER);
        if handler == 0 {
            return None;
        }
        let count = e.mem.u32(handler + LOADED_COUNT).min(0xff);
        (0..count).find_map(|i| {
            let info = e.mem.u32(handler + LOADED_MODS + 4 * i);
            (info != 0 && e.mem.cstr(info + MOD_NAME).eq_ignore_ascii_case(name))
                .then(|| u32::from(e.mem.u8(info + MOD_INDEX)))
        })
    }

    fn form_exists(&mut self, id: u32) -> bool {
        self.0.call(LOOKUP_FORM, &args![id]).u32() != 0
    }

    fn list_members(&mut self, id: u32) -> Option<Vec<u32>> {
        let e = &mut *self.0;
        let form = e.call(LOOKUP_FORM, &args![id]).u32();
        if form == 0 || e.mem.u8(form + crate::seam::FORM_TYPE) != FORM_TYPE_LIST {
            return None;
        }
        let mut out = Vec::new();
        let mut node = form + LIST_FORM_LIST;
        while node != 0 {
            let item = e.mem.u32(node);
            out.push(if item == 0 {
                0
            } else {
                e.mem.u32(item + crate::seam::FORM_ID)
            });
            node = e.mem.u32(node + 4);
        }
        Some(out)
    }
}

/// Reads the override folder once and registers its batches (`FileAnimations::StartLoading`;
/// kNVSE reads on a thread of its own while the game goes on to the main menu, the port at the
/// deferred start itself).
pub fn load(e: &mut Engine) {
    if e.ext::<crate::State>().files_loaded {
        return;
    }
    e.ext::<crate::State>().files_loaded = true;
    let scan = scan(&mut Game(e));
    for (source, files) in &scan.batches {
        crate::register(e, source, files, true);
    }
    let registry = &mut e.ext::<crate::State>().registry;
    for (kind, text) in &scan.problems {
        registry.report(*kind, text);
    }
}

#[cfg(test)]
#[path = "files_tests.rs"]
mod tests;
