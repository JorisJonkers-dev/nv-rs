// SPDX-License-Identifier: GPL-3.0-only
//! `NiPSysEmitterCtlrData` (Xbox PDB source unit `nipsysemitterctlrdata`): the emitter
//! controller's old key data (0x28 bytes): the birth-rate keys (count +0x8, keys +0xC, type +0x10,
//! key size byte +0x14) and the emitter-active keys (count +0x18, keys +0x1C, type +0x20, key size
//! byte +0x24). Its link step, class record, comparison, key replacement, deleting destructor,
//! binary load and save and viewer strings.
//!
//! Each is typed from its translation in `engine-gamebryo`'s `units/niparticle`. The key
//! functions (equality, delete, load, fill and save) are the exe's tables by key type and are
//! called through them; `NiObject`'s functions go by address; the empty stream step (`scene`), the sized release (`crt`), the
//! viewer string formatters (`nimain_data`) and the string array's store (`process`) through
//! `typed_call!`.

use super::{add_class_name, psys_free_sized, viewer_text, viewer_word};
use crate::nimain_data::{transfer_bytes, READ, WRITE};
use crate::scene;
use engine_core::ptr::Ptr;
use engine_core::{args, typed_call, Engine};

/// The class's `NiRTTI` record, the vtable its destructor stores and its size.
const RTTI: u32 = 0x0120_2760;
const VTABLE: u32 = 0x010b_fd54;
const SIZE: u32 = 0x28;
/// The fields (Xbox PDB names).
const BIRTH_COUNT: u32 = 0x8;
const BIRTH_KEYS: u32 = 0xc;
const BIRTH_TYPE: u32 = 0x10;
const BIRTH_SIZE: u32 = 0x14;
const ACTIVE_COUNT: u32 = 0x18;
const ACTIVE_KEYS: u32 = 0x1c;
const ACTIVE_TYPE: u32 = 0x20;
const ACTIVE_SIZE: u32 = 0x24;

/// The key function tables by key type: equality (`011f3ae0`), the deletes (`011f38a0`, and
/// `011f3918` for the active keys in the destructor), the loads (`011f3db0`, `011f3e28`), the
/// fills (`011f3780`, `011f37f8`) and the saves (`011f3a50`, `011f3ac8`); the key size bytes by
/// type (`011f3758`, `011f3776`).
const KEY_EQUAL_TABLE: u32 = 0x011f_3ae0;
const BIRTH_KEY_DELETE_TABLE: u32 = 0x011f_38a0;
const ACTIVE_KEY_DELETE_TABLE: u32 = 0x011f_3918;
const BIRTH_KEY_LOAD_TABLE: u32 = 0x011f_3db0;
const ACTIVE_KEY_LOAD_TABLE: u32 = 0x011f_3e28;
const BIRTH_KEY_FILL_TABLE: u32 = 0x011f_3780;
const ACTIVE_KEY_FILL_TABLE: u32 = 0x011f_37f8;
const BIRTH_KEY_SAVE_TABLE: u32 = 0x011f_3a50;
const ACTIVE_KEY_SAVE_TABLE: u32 = 0x011f_3ac8;
const BIRTH_KEY_SIZES: u32 = 0x011f_3758;
const ACTIVE_KEY_SIZES: u32 = 0x011f_3776;

/// `NiObject`'s `IsEqual` (`00a5d470`), `LoadBinary` (`00a5d610`), `GetViewerStrings`
/// (`00a5d6e0`) and destructor body (`00a5d3d0`); all `thiscall`.
const OBJECT_IS_EQUAL: u32 = 0x00a5_d470;
const OBJECT_LOAD_BINARY: u32 = 0x00a5_d610;
const OBJECT_GET_VIEWER_STRINGS: u32 = 0x00a5_d6e0;
const OBJECT_DESTRUCT: u32 = 0x00a5_d3d0;

/// Streams older than 10.1.0.104 store no emitter-active key type: 5 is used.
const VERSION_ACTIVE_KEY_TYPE: u32 = 0x0a01_0068;
const DEFAULT_ACTIVE_KEY_TYPE: u32 = 5;

/// The labels "Num Birth Rate Keys", "Birth Rate Key Type" and "Num Emitter Active Keys", and the
/// key type names "LINKEY", "BEZKEY", "TCBKEY" and "Unknown".
const LABEL_NUM_BIRTH_KEYS: u32 = 0x010b_fe24;
const LABEL_BIRTH_KEY_TYPE: u32 = 0x010b_fdf8;
const LABEL_NUM_ACTIVE_KEYS: u32 = 0x010b_fde0;
const TEXT_LINKEY: u32 = 0x010b_fe0c;
const TEXT_BEZKEY: u32 = 0x010b_fe14;
const TEXT_TCBKEY: u32 = 0x010b_fe1c;
const TEXT_UNKNOWN: u32 = 0x0106_f148;

/// The word at `offset` of `object`.
fn word(e: &Engine, object: Ptr, offset: u32) -> u32 {
    e.mem.u32(object.addr().wrapping_add(offset))
}

/// The function of `table` for key type `key_type`.
fn key_function(e: &Engine, table: u32, key_type: u32) -> u32 {
    e.mem.u32(table.wrapping_add(key_type.wrapping_mul(4)))
}

// Typed from 00a724d0
/// `NiPSysEmitterCtlrData::LinkObject` (Xbox PDB; `thiscall`, the stream): a jump to the link
/// step `00a89af0` with the same arguments.
pub fn link_object(e: &mut Engine, this: Ptr, stream: Ptr) {
    object_step(e, this, stream.addr());
}

/// The empty stream step `00a89af0` (typed in `scene`).
fn object_step(e: &mut Engine, this: Ptr, stream: u32) {
    typed_call!(
        scene::FAMILY,
        0x00a8_9af0,
        scene::helpers::nothing(e, this, stream)
    );
}

// Typed from 00c2baa0
/// `NiPSysEmitterCtlrData::GetRTTI` (Xbox PDB): the class's `NiRTTI` record.
pub fn rtti(_e: &mut Engine) -> Ptr {
    Ptr::new(RTTI)
}

/// The keys of the array at `keys_at` with `size_at`'s key size and `count_at`'s count of both
/// objects equal one by one through `equal` (the other's key first).
fn keys_equal(e: &mut Engine, this: Ptr, other: Ptr, at: (u32, u32, u32), equal: u32) -> bool {
    let (count_at, keys_at, size_at) = at;
    let mut index = 0u32;
    while index < word(e, this, count_at) {
        let size = u32::from(e.mem.u8(this.addr().wrapping_add(size_at)));
        let offset = size.wrapping_mul(index);
        let ours = word(e, this, keys_at).wrapping_add(offset);
        let theirs = word(e, other, keys_at).wrapping_add(offset);
        if !e.call(equal, &args![theirs, ours]).bool() {
            return false;
        }
        index += 1;
    }
    true
}

// Typed from 00c2bab0
/// `NiPSysEmitterCtlrData::IsEqual` (Xbox PDB; `thiscall`, the other data): `NiObject`'s, then
/// equal birth-rate key counts and types, emitter-active key counts and birth-rate key sizes; then
/// every birth-rate key and every emitter-active key (at this one's key sizes) through the
/// equality test of this one's birth-rate key type.
pub fn is_equal(e: &mut Engine, this: Ptr, other: Ptr) -> bool {
    if !e.call(OBJECT_IS_EQUAL, &args![this, other]).bool() {
        return false;
    }
    if word(e, other, BIRTH_COUNT) != word(e, this, BIRTH_COUNT)
        || word(e, other, BIRTH_TYPE) != word(e, this, BIRTH_TYPE)
        || word(e, other, ACTIVE_COUNT) != word(e, this, ACTIVE_COUNT)
        || e.mem.u8(other.addr().wrapping_add(BIRTH_SIZE))
            != e.mem.u8(this.addr().wrapping_add(BIRTH_SIZE))
    {
        return false;
    }
    let equal = key_function(e, KEY_EQUAL_TABLE, word(e, this, BIRTH_TYPE));
    keys_equal(e, this, other, (BIRTH_COUNT, BIRTH_KEYS, BIRTH_SIZE), equal)
        && keys_equal(
            e,
            this,
            other,
            (ACTIVE_COUNT, ACTIVE_KEYS, ACTIVE_SIZE),
            equal,
        )
}

// Typed from 00c2bb70
/// The birth-rate keys replaced (no PDB name; `thiscall`, the keys, count and type): the old keys
/// deleted by their type (`011f38a0`); with keys and a count, the keys, the type's key size, the
/// count and the type stored; else count, keys, type and size cleared.
pub fn replace_birth_keys(e: &mut Engine, this: Ptr, keys: u32, count: u32, key_type: u32) {
    let base = this.addr();
    let old = word(e, this, BIRTH_KEYS);
    if old != 0 {
        let delete = key_function(e, BIRTH_KEY_DELETE_TABLE, word(e, this, BIRTH_TYPE));
        e.call(delete, &args![old]);
    }
    if keys != 0 && count != 0 {
        let size = e.mem.u8(BIRTH_KEY_SIZES.wrapping_add(key_type));
        e.mem.set_u32(base.wrapping_add(BIRTH_KEYS), keys);
        e.mem.set_u8(base.wrapping_add(BIRTH_SIZE), size);
        e.mem.set_u32(base.wrapping_add(BIRTH_COUNT), count);
        e.mem.set_u32(base.wrapping_add(BIRTH_TYPE), key_type);
        return;
    }
    e.mem.set_u32(base.wrapping_add(BIRTH_COUNT), 0);
    e.mem.set_u32(base.wrapping_add(BIRTH_KEYS), 0);
    e.mem.set_u32(base.wrapping_add(BIRTH_TYPE), 0);
    e.mem.set_u8(base.wrapping_add(BIRTH_SIZE), 0);
}

// Typed from 00c2bbd0
/// The emitter-active keys replaced (no PDB name; `thiscall`, the keys, count and type): the old
/// keys deleted through the birth-rate delete table (`011f38a0`) at their type, as the exe does;
/// with keys and a count, the keys, the type's key size, the count and the type stored; else
/// count, keys and size cleared (the type kept).
pub fn replace_active_keys(e: &mut Engine, this: Ptr, keys: u32, count: u32, key_type: u32) {
    let base = this.addr();
    let old = word(e, this, ACTIVE_KEYS);
    if old != 0 {
        let delete = key_function(e, BIRTH_KEY_DELETE_TABLE, word(e, this, ACTIVE_TYPE));
        e.call(delete, &args![old]);
    }
    if keys != 0 && count != 0 {
        let size = e.mem.u8(ACTIVE_KEY_SIZES.wrapping_add(key_type));
        e.mem.set_u32(base.wrapping_add(ACTIVE_KEYS), keys);
        e.mem.set_u8(base.wrapping_add(ACTIVE_SIZE), size);
        e.mem.set_u32(base.wrapping_add(ACTIVE_COUNT), count);
        e.mem.set_u32(base.wrapping_add(ACTIVE_TYPE), key_type);
        return;
    }
    e.mem.set_u32(base.wrapping_add(ACTIVE_COUNT), 0);
    e.mem.set_u32(base.wrapping_add(ACTIVE_KEYS), 0);
    e.mem.set_u8(base.wrapping_add(ACTIVE_SIZE), 0);
}

// Typed from 00c2bc30
/// `NiPSysEmitterCtlrData`'s deleting destructor (Xbox PDB; `thiscall`, the flags): the vtable
/// back to this class's, the birth-rate keys deleted (`011f38a0` by type) and the emitter-active
/// keys (`011f3918` by type), `NiObject`'s destructor body, and for bit 0 the 0x28-byte block
/// released. Answers `this`.
pub fn delete(e: &mut Engine, this: Ptr, flags: u32) -> Ptr {
    e.mem.set_u32(this.addr(), VTABLE);
    let keys = word(e, this, BIRTH_KEYS);
    if keys != 0 {
        let delete = key_function(e, BIRTH_KEY_DELETE_TABLE, word(e, this, BIRTH_TYPE));
        e.call(delete, &args![keys]);
    }
    let keys = word(e, this, ACTIVE_KEYS);
    if keys != 0 {
        let delete = key_function(e, ACTIVE_KEY_DELETE_TABLE, word(e, this, ACTIVE_TYPE));
        e.call(delete, &args![keys]);
    }
    e.call(OBJECT_DESTRUCT, &args![this]);
    if flags & 1 != 0 {
        psys_free_sized(e, this.addr(), SIZE);
    }
    this
}

/// One kind of keys loaded: the load function of the type with the count (its keys), the fill
/// function on them with the count and the size word (the type's word with its low byte the key
/// size), then the replacement with the keys, the count and the type (called as the
/// translation calls it, as a plain function: the replacement is this family's own).
#[allow(clippy::too_many_arguments)]
fn load_keys(
    e: &mut Engine,
    this: Ptr,
    stream: u32,
    count_at: u32,
    size_word: u32,
    key_type: u32,
    tables: (u32, u32, u32),
    replace_keys: fn(&mut Engine, Ptr, u32, u32, u32),
) {
    let (sizes, loads, fills) = tables;
    let size = e.mem.u8(sizes.wrapping_add(key_type));
    let count = e.mem.u32(count_at);
    e.mem.set_u8(size_word, size);
    let load = key_function(e, loads, key_type);
    let keys = e.call(load, &args![stream, count]).u32();
    let word = e.mem.u32(size_word);
    let fill = key_function(e, fills, key_type);
    let count = e.mem.u32(count_at);
    e.call(fill, &args![keys, count, word]);
    let count = e.mem.u32(count_at);
    replace_keys(e, this, keys, count, key_type);
}

// Typed from 00c2bc90
/// `NiPSysEmitterCtlrData::LoadBinary` (Xbox PDB; `thiscall`, the stream): `NiObject`'s, then the
/// birth-rate key count; with keys, their type and the keys (load, fill, replace through the
/// birth-rate tables). Then the emitter-active key count; with keys, their type (5 before file
/// version 10.1.0.104) and the keys through the active tables. Each word is 4 bytes through the
/// stream's read function; the exe keeps the counts, the active type and the type-and-size word in
/// its stack words and passes the component size through them.
pub fn load_binary(e: &mut Engine, this: Ptr, stream: Ptr) {
    let stream = stream.addr();
    e.call(OBJECT_LOAD_BINARY, &args![this, stream]);
    e.with_stack(0x10, |e, locals| {
        let birth_count = locals.addr();
        let active_count = birth_count + 4;
        let active_type = birth_count + 8;
        let size_word = birth_count + 0xc;
        transfer_bytes(e, READ, stream, birth_count, (4, 4), active_type);
        if e.mem.u32(birth_count) != 0 {
            transfer_bytes(e, READ, stream, size_word, (4, 4), active_type);
            let key_type = e.mem.u32(size_word);
            let tables = (BIRTH_KEY_SIZES, BIRTH_KEY_LOAD_TABLE, BIRTH_KEY_FILL_TABLE);
            load_keys(
                e,
                this,
                stream,
                birth_count,
                size_word,
                key_type,
                tables,
                replace_birth_keys,
            );
        }
        transfer_bytes(e, READ, stream, active_count, (4, 4), size_word);
        if e.mem.u32(active_count) != 0 {
            let mut key_type = DEFAULT_ACTIVE_KEY_TYPE;
            if e.mem.u32(stream.wrapping_add(0xd8)) >= VERSION_ACTIVE_KEY_TYPE {
                transfer_bytes(e, READ, stream, active_type, (4, 4), size_word);
                key_type = e.mem.u32(active_type);
            }
            let tables = (
                ACTIVE_KEY_SIZES,
                ACTIVE_KEY_LOAD_TABLE,
                ACTIVE_KEY_FILL_TABLE,
            );
            load_keys(
                e,
                this,
                stream,
                active_count,
                size_word,
                key_type,
                tables,
                replace_active_keys,
            );
        }
    });
}

// Typed from 00c2bdf0
/// `NiPSysEmitterCtlrData::SaveBinary` (Xbox PDB; `thiscall`, the stream): the step `00a89af0`,
/// the birth-rate key count and, with keys, their type and the keys (the type's save); then the
/// emitter-active key count and, once per emitter-active key (the exe's loop, the count read again
/// each round), their type and all the keys.
pub fn save_binary(e: &mut Engine, this: Ptr, stream: Ptr) {
    let base = this.addr();
    let stream = stream.addr();
    object_step(e, this, stream);
    e.with_stack(4, |e, slot| {
        let slot = slot.addr();
        let at = |offset: u32| base.wrapping_add(offset);
        transfer_bytes(e, WRITE, stream, at(BIRTH_COUNT), (4, 4), slot);
        if word(e, this, BIRTH_COUNT) != 0 {
            transfer_bytes(e, WRITE, stream, at(BIRTH_TYPE), (4, 4), slot);
            let count = word(e, this, BIRTH_COUNT);
            let keys = word(e, this, BIRTH_KEYS);
            let save = key_function(e, BIRTH_KEY_SAVE_TABLE, word(e, this, BIRTH_TYPE));
            e.call(save, &args![stream, keys, count]);
        }
        transfer_bytes(e, WRITE, stream, at(ACTIVE_COUNT), (4, 4), slot);
        let mut count = word(e, this, ACTIVE_COUNT);
        if count == 0 {
            return;
        }
        let mut index = 0u32;
        loop {
            if count != 0 {
                transfer_bytes(e, WRITE, stream, at(ACTIVE_TYPE), (4, 4), slot);
                let count = word(e, this, ACTIVE_COUNT);
                let keys = word(e, this, ACTIVE_KEYS);
                let save = key_function(e, ACTIVE_KEY_SAVE_TABLE, word(e, this, ACTIVE_TYPE));
                e.call(save, &args![stream, keys, count]);
            }
            index += 1;
            count = word(e, this, ACTIVE_COUNT);
            if index >= count {
                break;
            }
        }
    });
}

// Typed from 00c2bf00
/// `NiPSysEmitterCtlrData::GetViewerStrings` (Xbox PDB; `thiscall`, the strings array):
/// `NiObject`'s strings, the class name, the birth-rate key count, its key type ("LINKEY" for 1,
/// "BEZKEY" for 2, "TCBKEY" for 3, else "Unknown") and the emitter-active key count.
pub fn viewer_strings(e: &mut Engine, this: Ptr, strings: Ptr) {
    e.call(OBJECT_GET_VIEWER_STRINGS, &args![this, strings]);
    let strings = strings.addr();
    add_class_name(e, strings, RTTI);
    let count = word(e, this, BIRTH_COUNT);
    viewer_word(e, strings, LABEL_NUM_BIRTH_KEYS, count);
    let text = match word(e, this, BIRTH_TYPE) {
        1 => TEXT_LINKEY,
        2 => TEXT_BEZKEY,
        3 => TEXT_TCBKEY,
        _ => TEXT_UNKNOWN,
    };
    viewer_text(e, strings, LABEL_BIRTH_KEY_TYPE, text);
    let count = word(e, this, ACTIVE_COUNT);
    viewer_word(e, strings, LABEL_NUM_ACTIVE_KEYS, count);
}
