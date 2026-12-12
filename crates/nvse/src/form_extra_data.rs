//! xNVSE's form extra data (`FormExtraData.cpp`, `FormExtraData.h`, `LegacyPluginFormExtraData.h`
//! (xNVSE)): data a plugin hangs on a form by name, kept by xNVSE until the plugin removes it or
//! the form goes (destroyed, or a reference the garbage collector trashes).
//!
//! The data are the plugin's own objects in guest memory, reference counted (`NiPointer`): a
//! vtable first, then a reserved word and the count (`FormExtraData`, version 1), or the name and
//! the count (`LegacyFormExtraData`, before xNVSE 6.4.9). The count is at `+8` in both. xNVSE keeps
//! two maps, one per kind, form to the list of its data; a name is unique per form and kind.
//!
//! The current kind's name, version, removal notice and deletion are virtual functions of the
//! plugin's (`GetName` `+0x08`, `GetVersion` `+0x0C`, `OnRemoval` `+0x14`, `DeleteThis` `+0x04`);
//! the legacy kind's name is its field and it has no removal notice. The plugin host runs them
//! ([`Calls`], given once its interfaces exist); with no plugin host nothing calls in here.
//!
//! The store is one for the game, shared by every thread's engine (a form may go on a loading
//! thread, as in xNVSE, where the removal hooks run on whatever thread destroys the form). The
//! data leave the maps at once on any thread; the plugin's `OnRemoval` and `DeleteThis` are plugin
//! code, which runs only on the main thread, so for a form gone on another thread they are handed
//! over and run at the main thread's next safe point ([`deliver`], from [`crate::handover`]), in
//! the order the forms went. A plugin hears of such a removal up to a frame later than xNVSE's
//! would, on the main thread; the form's address it is given may be freed by then.

use engine_core::prelude::*;
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

/// `FormExtraData::kVersion`: data of a later version are refused.
pub const VERSION: u32 = 1;

/// `FormExtraData::RemovalReason`.
pub mod reason {
    pub const MANUAL_REQUEST: u32 = 0;
    pub const FORM_DELETION: u32 = 1;
    pub const TRASHED_REFERENCE: u32 = 2;
}

/// The vtable slots (bytes): `DeleteThis`, `GetName`, `GetVersion`, `OnRemoval` (the virtual
/// destructor is slot 0).
const DELETE_THIS: u32 = 0x04;
const GET_NAME: u32 = 0x08;
const GET_VERSION: u32 = 0x0c;
const ON_REMOVAL: u32 = 0x14;
/// `refCount`, in both kinds; the legacy kind's `name` (an `NiFixedString`: its handle, the text).
const REF_COUNT: u32 = 0x08;
const LEGACY_NAME: u32 = 0x04;

/// The plugin host's call into plugin code: the `thiscall` function `func` on `this` with `args`,
/// its `eax`; `None` when it could not run (no plugin code here, or the plugin stopped).
#[derive(Clone, Copy)]
pub struct Calls {
    pub this_call: fn(&mut Engine, func: u32, this: u32, args: &[u32]) -> Option<u32>,
}

/// The two maps (`g_formExtraDataMap`, `g_legacyFormExtraDataMap`), form to its data in the order
/// added.
#[derive(Default)]
pub struct Store {
    maps: Mutex<[HashMap<u32, Vec<u32>>; 2]>,
    /// How many forms have data, of both kinds: a form that goes is looked up only when some do.
    forms: AtomicUsize,
    calls: Mutex<Option<Calls>>,
    /// The data of forms gone on another thread, for the main thread to tell and release.
    gone: Mutex<Vec<Gone>>,
    gone_len: AtomicUsize,
}

/// A form's data taken off on a thread that cannot run plugin code: the current kind's, the
/// legacy kind's, and why the form went.
struct Gone {
    form: u32,
    why: u32,
    data: [Vec<u32>; 2],
}

impl Store {
    fn maps(&self) -> std::sync::MutexGuard<'_, [HashMap<u32, Vec<u32>>; 2]> {
        self.maps.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn recount(&self, maps: &[HashMap<u32, Vec<u32>>; 2]) {
        self.forms
            .store(maps[0].len() + maps[1].len(), Ordering::Relaxed);
    }
}

/// Makes the store (before the threads start, so every thread's engine shares it).
pub fn install(e: &mut Engine) {
    e.ext_free::<Store>();
}

/// The plugin host gives its call into plugin code.
pub fn set_calls(e: &mut Engine, calls: Calls) {
    *e.ext_free::<Store>()
        .calls
        .lock()
        .unwrap_or_else(|p| p.into_inner()) = Some(calls);
}

fn calls(e: &mut Engine) -> Option<Calls> {
    *e.ext_free::<Store>()
        .calls
        .lock()
        .unwrap_or_else(|p| p.into_inner())
}

fn virt(e: &mut Engine, obj: u32, slot: u32, args: &[u32]) -> Option<u32> {
    let calls = calls(e)?;
    let vtable = e.mem.u32(obj);
    let func = e.mem.u32(vtable.wrapping_add(slot));
    (calls.this_call)(e, func, obj, args)
}

/// The data's name: its `NiFixedString`'s handle (0: none).
fn name_of(e: &mut Engine, obj: u32, legacy: bool) -> u32 {
    if legacy {
        return e.mem.u32(obj + LEGACY_NAME);
    }
    match virt(e, obj, GET_NAME, &[]) {
        Some(fixed) if fixed != 0 => e.mem.u32(fixed),
        _ => 0,
    }
}

// Translated from xNVSE 6.4.9 (xNVSE/NVSE at 0ccd23a), NiTypes.cpp:
// operator==(const NiFixedString&, const char*).
/// A name against a text: the same handle, or the same characters.
fn name_is(e: &Engine, handle: u32, text: u32) -> bool {
    if handle == text {
        return true;
    }
    if handle == 0 || text == 0 {
        return false;
    }
    e.mem.cstr(handle) == e.mem.cstr(text)
}

/// `NiPointer`'s hold: `IncRefCount`.
fn hold(e: &mut Engine, obj: u32) {
    let n = e.mem.u32(obj + REF_COUNT);
    e.mem.set_u32(obj + REF_COUNT, n.wrapping_add(1));
}

/// `NiPointer`'s release: `DecRefCount`, the plugin's `DeleteThis` at 0.
fn release(e: &mut Engine, obj: u32) {
    let n = e.mem.u32(obj + REF_COUNT).wrapping_sub(1);
    e.mem.set_u32(obj + REF_COUNT, n);
    if n == 0 {
        virt(e, obj, DELETE_THIS, &[]);
    }
}

fn list(e: &mut Engine, form: u32, legacy: bool) -> Vec<u32> {
    e.ext_free::<Store>().maps()[usize::from(legacy)]
        .get(&form)
        .cloned()
        .unwrap_or_default()
}

// Translated from xNVSE 6.4.9 (xNVSE/NVSE at 0ccd23a), FormExtraData.cpp:
// FormExtraDataManager::Add and FormExtraDataMap::AddData.
/// `Add(form, data)`: false for a missing form or data, a later version, a nameless one or a name
/// the form has already.
pub fn add(e: &mut Engine, form: u32, obj: u32, legacy: bool) -> bool {
    if form == 0 || obj == 0 {
        return false;
    }
    if !legacy && virt(e, obj, GET_VERSION, &[]).is_none_or(|v| v > VERSION) {
        return false;
    }
    let name = name_of(e, obj, legacy);
    if name == 0 {
        return false;
    }
    // `NiFixedString == NiFixedString`: the same handle.
    for other in list(e, form, legacy) {
        if name_of(e, other, legacy) == name {
            return false;
        }
    }
    hold(e, obj);
    let store = e.ext_free::<Store>();
    let mut maps = store.maps();
    maps[usize::from(legacy)].entry(form).or_default().push(obj);
    store.recount(&maps);
    true
}

/// Takes the data `pick` chooses off the form; the ones taken.
fn take(
    e: &mut Engine,
    form: u32,
    legacy: bool,
    pick: &mut dyn FnMut(&mut Engine, u32) -> bool,
) -> Vec<u32> {
    let mut taken = Vec::new();
    for obj in list(e, form, legacy) {
        if pick(e, obj) {
            taken.push(obj);
        }
    }
    if taken.is_empty() {
        return taken;
    }
    let store = e.ext_free::<Store>();
    let mut maps = store.maps();
    let map = &mut maps[usize::from(legacy)];
    if let Some(objs) = map.get_mut(&form) {
        objs.retain(|o| !taken.contains(o));
        if objs.is_empty() {
            map.remove(&form);
        }
    }
    store.recount(&maps);
    taken
}

/// What a removal on request does after the data left the map: the last one taken told
/// (`OnRemoval`, the current kind only), then every one released.
fn removed(e: &mut Engine, form: u32, taken: &[u32], legacy: bool) -> bool {
    let Some(&last) = taken.last() else {
        return false;
    };
    if !legacy {
        virt(e, last, ON_REMOVAL, &[form, reason::MANUAL_REQUEST]);
    }
    for &obj in taken {
        release(e, obj);
    }
    true
}

// Translated from xNVSE 6.4.9 (xNVSE/NVSE at 0ccd23a), FormExtraData.cpp:
// FormExtraDataManager::RemoveByName and FormExtraDataMap::RemoveByName.
/// `RemoveByName(form, name)`: whether data of that name was there.
pub fn remove_by_name(e: &mut Engine, form: u32, name: u32, legacy: bool) -> bool {
    if form == 0 || name == 0 {
        return false;
    }
    let taken = take(e, form, legacy, &mut |e, obj| {
        let handle = name_of(e, obj, legacy);
        name_is(e, handle, name)
    });
    removed(e, form, &taken, legacy)
}

// Translated from xNVSE 6.4.9 (xNVSE/NVSE at 0ccd23a), FormExtraData.cpp:
// FormExtraDataManager::RemoveByPtr and FormExtraDataMap::RemoveByPtr.
/// `RemoveByPtr(form, data)`: whether the form had it.
pub fn remove_by_ptr(e: &mut Engine, form: u32, obj: u32, legacy: bool) -> bool {
    if form == 0 || obj == 0 {
        return false;
    }
    let taken = take(e, form, legacy, &mut |_, o| o == obj);
    removed(e, form, &taken, legacy)
}

// Translated from xNVSE 6.4.9 (xNVSE/NVSE at 0ccd23a), FormExtraData.cpp:
// FormExtraDataManager::Get and FormExtraDataMap::Get.
/// `Get(form, name)`: the form's data of that name, 0 when none.
pub fn get(e: &mut Engine, form: u32, name: u32, legacy: bool) -> u32 {
    if form == 0 || name == 0 {
        return 0;
    }
    for obj in list(e, form, legacy) {
        let handle = name_of(e, obj, legacy);
        if name_is(e, handle, name) {
            return obj;
        }
    }
    0
}

// Translated from xNVSE 6.4.9 (xNVSE/NVSE at 0ccd23a), FormExtraData.cpp:
// FormExtraDataManager::GetAll, LegacyGetAll and FormExtraDataMap::GetAll.
/// `GetAll(form, outData)`: how many data the form has, and with `out` given, each written there
/// (the current kind as `NiPointer`s: the new one held, the one it replaces released; the legacy
/// kind as plain pointers).
pub fn get_all(e: &mut Engine, form: u32, out: u32, legacy: bool) -> u32 {
    if form == 0 {
        return 0;
    }
    let objs = list(e, form, legacy);
    if out != 0 {
        for (i, &obj) in objs.iter().enumerate() {
            let at = out + 4 * i as u32;
            let old = e.mem.u32(at);
            if !legacy && old != obj {
                hold(e, obj);
            }
            e.mem.set_u32(at, obj);
            if !legacy && old != obj && old != 0 {
                release(e, old);
            }
        }
    }
    objs.len() as u32
}

// Translated from xNVSE 6.4.9 (xNVSE/NVSE at 0ccd23a), FormExtraData.cpp: Hooks::RemoveForm and
// FormExtraDataMap::RemoveForForm.
/// The form goes (`reason`: destroyed or trashed): all its data leave both maps, each of the
/// current kind told, then released; on a thread other than the main one, told and released at
/// the main thread's next safe point ([`deliver`]).
pub fn remove_for_form(e: &mut Engine, form: u32, why: u32) {
    if e.ext_free::<Store>().forms.load(Ordering::Relaxed) == 0 {
        return;
    }
    let data = {
        let store = e.ext_free::<Store>();
        let mut maps = store.maps();
        let data = [
            maps[0].remove(&form).unwrap_or_default(),
            maps[1].remove(&form).unwrap_or_default(),
        ];
        store.recount(&maps);
        data
    };
    if data.iter().all(Vec::is_empty) {
        return;
    }
    let gone = Gone { form, why, data };
    if crate::handover::on_main_thread(e) {
        tell_and_release(e, gone);
    } else {
        let store = e.ext_free::<Store>();
        let mut list = store.gone.lock().unwrap_or_else(|p| p.into_inner());
        list.push(gone);
        store.gone_len.store(list.len(), Ordering::Release);
    }
}

/// The main thread's safe point: the data of the forms gone on other threads since, told and
/// released, oldest first (main thread only).
pub fn deliver(e: &mut Engine) {
    if !crate::handover::on_main_thread(e) {
        return;
    }
    let store = e.ext_free::<Store>();
    if store.gone_len.load(Ordering::Acquire) == 0 {
        return;
    }
    let list: Vec<Gone> = {
        let mut list = store.gone.lock().unwrap_or_else(|p| p.into_inner());
        store.gone_len.store(0, Ordering::Release);
        list.drain(..).collect()
    };
    for gone in list {
        tell_and_release(e, gone);
    }
}

/// xNVSE's order per kind: the current kind's data each told (`OnRemoval`), then released; then
/// the legacy kind's released.
fn tell_and_release(e: &mut Engine, gone: Gone) {
    let [current, legacy] = gone.data;
    for &obj in &current {
        virt(e, obj, ON_REMOVAL, &[gone.form, gone.why]);
    }
    for obj in current.into_iter().chain(legacy) {
        release(e, obj);
    }
}

#[cfg(test)]
#[path = "form_extra_data_tests.rs"]
mod tests;
