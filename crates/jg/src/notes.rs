// SPDX-License-Identifier: GPL-3.0-only
//! JohnnyGuitar NVSE's note commands: a note's type, its sound, topic, speaker and image, the
//! quests that own it and whether it has been read. Translated from JohnnyGuitar NVSE 5.28
//! (carxt/JohnnyGuitarNVSE at 6215c70, LGPL-2.1; see `NOTICE`), `JG/functions/fn_form.cpp` and
//! `JG/internal/Game/Bethesda/BGSNote.cpp`, `provenance/06-books-regions-terminals-notes.md`.
//!
//! A note is a form whose vtable is `BGSNote`'s (`IS_TYPE`). Its layout (engine-fallout-forms
//! `bgsnote.rs`): the union of sound, text, image (a `TESTexture`) and topic at +0x6C, chosen by
//! the type byte at +0x7C (0 sound, 1 text, 2 image, 3 voice); the speaker at +0x70; the owner
//! quests, a `BSSimpleList<TESQuest *>`, at +0x74; the read flag at +0x7D. A getter answers the
//! union's member only for the note type it belongs to (`GetNoteSound` and so on), else nothing.
//! The setters are the game's: `SetNoteType` (`005e8f90`), `SetNoteSound` (`005e9130`),
//! `SetNoteTopic` (`005e9270`), `SetNoteSpeaker` (`005e92d0`), `SetHasBeenRead` (`005e9300`),
//! `TESTexture::SetTextureName` (`00489100`) and `GetTextureName` (`00408da0`).
//!
//! As in the plugin: `SetNoteSound` and `SetNoteSpeaker` take the form given without checking
//! its type (a voice note's speaker, a sound note's sound); `SetNoteRead` takes any form (it
//! writes the game's read flag of whatever form it is given) and lets the change reach the save
//! only when its third argument is not 0 (`AutoSaveFormChanges`: `BGSSaveLoadGame`'s
//! `SetThreadAllowChanges`, `004623f0`, around the write); `GetNoteQuestList` lists the quests'
//! ids as numbers, not as forms.

use crate::commands::Cmd;
use crate::identity::OPCODE_BASE;
use crate::support::{c_text, form_id, is_type, kind, list, p, set_number_array, set_string};
use engine_core::prelude::*;
use nvse::commands::Read;
use nvse::table::{Param, Returns};
use nvse::{handled, CommandArgs};

const ONE_FORM: &[Param] = &[p("form", kind::ANY_FORM, false)];
const FORM_INT: &[Param] = &[p("form", kind::ANY_FORM, false), p("int", kind::INT, false)];
const TWO_FORMS: &[Param] = &[
    p("form", kind::ANY_FORM, false),
    p("form", kind::ANY_FORM, false),
];
const FORM_STRING: &[Param] = &[
    p("Form", kind::ANY_FORM, false),
    p("String", kind::STRING, false),
];
const FORM_INT_OPTIONAL_INT: &[Param] = &[
    p("form", kind::ANY_FORM, false),
    p("int", kind::INT, false),
    p("int", kind::INT, true),
];

const fn cmd(
    offset: u32,
    name: &'static str,
    params: &'static [Param],
    execute: AbiFn,
    returns: Returns,
) -> Cmd {
    Cmd {
        opcode: OPCODE_BASE + offset,
        name,
        short: "",
        params,
        execute,
        eval: None,
        needs_ref: false,
        returns,
    }
}

const NUM: Returns = Returns::Default;

/// The commands, in the order of their opcodes.
pub static COMMANDS: [Cmd; 14] = [
    cmd(
        0x84,
        "SetNoteRead",
        FORM_INT_OPTIONAL_INT,
        set_note_read,
        NUM,
    ),
    cmd(
        0x116,
        "GetNoteSpeaker",
        ONE_FORM,
        get_speaker,
        Returns::Form,
    ),
    cmd(0x117, "SetNoteSpeaker", TWO_FORMS, set_speaker, NUM),
    cmd(0x118, "GetNoteType", ONE_FORM, get_type, NUM),
    cmd(0x119, "SetNoteType", FORM_INT, set_type, NUM),
    cmd(0x11a, "GetNoteSound", ONE_FORM, get_sound, Returns::Form),
    cmd(0x11b, "SetNoteSound", TWO_FORMS, set_sound, NUM),
    cmd(0x11c, "GetNoteTopic", ONE_FORM, get_topic, Returns::Form),
    cmd(0x11d, "SetNoteTopic", TWO_FORMS, set_topic, NUM),
    cmd(0x11e, "GetNoteImage", ONE_FORM, get_image, Returns::String),
    cmd(0x11f, "SetNoteImage", FORM_STRING, set_image, NUM),
    cmd(
        0x120,
        "GetNoteQuestList",
        ONE_FORM,
        get_quests,
        Returns::Array,
    ),
    cmd(0x121, "AddNoteQuest", TWO_FORMS, add_quest, NUM),
    cmd(0x122, "RemoveNoteQuest", TWO_FORMS, remove_quest, NUM),
];

/// `kVtbl_BGSNote`, `kVtbl_TESTopic`, `kVtbl_TESQuest`.
pub(crate) const VTBL_NOTE: u32 = 0x0104_6874;
pub(crate) const VTBL_TOPIC: u32 = 0x0104_d19c;
pub(crate) const VTBL_QUEST: u32 = 0x0104_ac44;
/// `BGSNote`: the data union, the speaker, the owner quests, the type and the read flag.
pub(crate) const NOTE_DATA: u32 = 0x6c;
pub(crate) const NOTE_SPEAKER: u32 = 0x70;
pub(crate) const NOTE_QUESTS: u32 = 0x74;
pub(crate) const NOTE_TYPE: u32 = 0x7c;
/// The note types.
pub(crate) const SOUND: i8 = 0;
pub(crate) const IMAGE: i8 = 2;
pub(crate) const VOICE: i8 = 3;
/// The game's setters (`thiscall`, one word).
pub(crate) const SET_TYPE: u32 = 0x005e_8f90;
pub(crate) const SET_SOUND: u32 = 0x005e_9130;
pub(crate) const SET_TOPIC: u32 = 0x005e_9270;
pub(crate) const SET_SPEAKER: u32 = 0x005e_92d0;
pub(crate) const SET_READ: u32 = 0x005e_9300;
/// `TESTexture::SetTextureName` and `GetTextureName` (`thiscall`).
pub(crate) const SET_TEXTURE_NAME: u32 = 0x0048_9100;
pub(crate) const GET_TEXTURE_NAME: u32 = 0x0040_8da0;
/// `BGSSaveLoadGame::GetSingleton` (the pointer at `011ddf38`) and `SetThreadAllowChanges`
/// (`thiscall`, a `bool`; answers the earlier value).
pub(crate) const SAVE_LOAD_GAME: u32 = 0x011d_df38;
pub(crate) const SET_THREAD_ALLOW_CHANGES: u32 = 0x0046_23f0;

/// The note argument when it is a note, else 0; the result starts at 0.
fn note_arg(e: &mut Engine, a: &CommandArgs) -> (u32, Read) {
    a.set_result(e, 0.0);
    let read = Read::of(e, a);
    let note = if read.ok && is_type(e, read.form(0), VTBL_NOTE) {
        read.form(0)
    } else {
        0
    };
    (note, read)
}

fn note_type(e: &Engine, note: u32) -> i8 {
    e.mem.i8(note + NOTE_TYPE)
}

/// The note's word at `at` when its type is `kind`, else 0.
fn member(e: &Engine, note: u32, kind: i8, at: u32) -> u32 {
    if note_type(e, note) == kind {
        e.mem.u32(note + at)
    } else {
        0
    }
}

/// The id of the note's member as a form result.
fn get_member(e: &mut Engine, w: &[u32], kind: i8, at: u32) -> Ret {
    let a = CommandArgs::new(w);
    let (note, _) = note_arg(e, &a);
    if note != 0 {
        let form = member(e, note, kind, at);
        if form != 0 {
            let id = form_id(e, form);
            a.set_form_result(e, id);
        }
    }
    handled(true)
}

fn set_note_read(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, 0.0);
    let read = Read::of(e, &a);
    let note = read.form(0);
    if read.ok && note != 0 {
        let is_read = read.int(1, 0) as i32 > 0;
        let save = read.int(2, 0) != 0;
        let saves = e.mem.u32(SAVE_LOAD_GAME);
        let before = e
            .call(SET_THREAD_ALLOW_CHANGES, &args![saves, u32::from(save)])
            .u32()
            & 0xff;
        e.call(SET_READ, &args![note, u32::from(is_read)]);
        e.call(SET_THREAD_ALLOW_CHANGES, &args![saves, before]);
        a.set_result(e, 1.0);
    }
    handled(true)
}

fn get_speaker(e: &mut Engine, w: &[u32]) -> Ret {
    get_member(e, w, VOICE, NOTE_SPEAKER)
}

/// A voice note's speaker (the form given, unchecked).
fn set_speaker(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    let (note, read) = note_arg(e, &a);
    if note != 0 && note_type(e, note) == VOICE {
        e.call(SET_SPEAKER, &args![note, read.form(1)]);
        a.set_result(e, 1.0);
    }
    handled(true)
}

fn get_type(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    let (note, _) = note_arg(e, &a);
    if note != 0 {
        let t = f64::from(note_type(e, note));
        a.set_result(e, t);
    }
    handled(true)
}

/// A type from 0 (sound) to 3 (voice); any other answers 0.
fn set_type(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    let (note, read) = note_arg(e, &a);
    let t = read.int(1, u32::MAX) as i32;
    if note != 0 && (0..=3).contains(&t) {
        e.call(SET_TYPE, &args![note, t as u32]);
        a.set_result(e, 1.0);
    }
    handled(true)
}

fn get_sound(e: &mut Engine, w: &[u32]) -> Ret {
    get_member(e, w, SOUND, NOTE_DATA)
}

/// A sound note's sound (the form given, unchecked).
fn set_sound(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    let (note, read) = note_arg(e, &a);
    if note != 0 && note_type(e, note) == SOUND {
        e.call(SET_SOUND, &args![note, read.form(1)]);
        a.set_result(e, 1.0);
    }
    handled(true)
}

fn get_topic(e: &mut Engine, w: &[u32]) -> Ret {
    get_member(e, w, VOICE, NOTE_DATA)
}

/// A voice note's topic, which must be a topic.
fn set_topic(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    let (note, read) = note_arg(e, &a);
    let topic = read.form(1);
    if note != 0 && is_type(e, topic, VTBL_TOPIC) && note_type(e, note) == VOICE {
        e.call(SET_TOPIC, &args![note, topic]);
        a.set_result(e, 1.0);
    }
    handled(true)
}

/// An image note's texture path; nothing is assigned for another note.
fn get_image(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    let (note, _) = note_arg(e, &a);
    if note != 0 {
        let image = member(e, note, IMAGE, NOTE_DATA);
        if image != 0 {
            let at = e.call(GET_TEXTURE_NAME, &args![image]).u32();
            let path = c_text(e, at);
            set_string(e, &a, &path);
        }
    }
    handled(true)
}

fn set_image(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    let (note, read) = note_arg(e, &a);
    if note == 0 {
        return handled(true);
    }
    let image = member(e, note, IMAGE, NOTE_DATA);
    if image != 0 {
        let path = nvse::commands::arg_in_buffer(e, &read, 1, 260, "SetNoteImage");
        let size = (path.len() as u32 + 1).next_multiple_of(4);
        e.with_stack(size, |e, buffer| {
            e.mem.write(buffer.addr(), &path);
            e.mem.set_u8(buffer.addr() + path.len() as u32, 0);
            e.call(SET_TEXTURE_NAME, &args![image, buffer.addr()]);
        });
        a.set_result(e, 1.0);
    }
    handled(true)
}

/// The owner quests' ids, as numbers, in list order; an empty array for anything else.
fn get_quests(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    let (note, _) = note_arg(e, &a);
    let mut ids = Vec::new();
    if note != 0 && !list::is_empty(e, note + NOTE_QUESTS) {
        for quest in list::items(e, note + NOTE_QUESTS) {
            if quest != 0 {
                ids.push(f64::from(form_id(e, quest)));
            }
        }
    }
    set_number_array(e, &a, &ids);
    handled(true)
}

/// The note and the quest argument, both checked; `None` otherwise.
fn note_and_quest(e: &mut Engine, a: &CommandArgs) -> Option<(u32, u32)> {
    let (note, read) = note_arg(e, a);
    let quest = read.form(1);
    (note != 0 && is_type(e, quest, VTBL_QUEST)).then_some((note, quest))
}

fn add_quest(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    if let Some((note, quest)) = note_and_quest(e, &a) {
        list::add_tail(e, note + NOTE_QUESTS, quest);
        a.set_result(e, 1.0);
    }
    handled(true)
}

fn remove_quest(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    if let Some((note, quest)) = note_and_quest(e, &a) {
        list::remove(e, note + NOTE_QUESTS, quest);
        a.set_result(e, 1.0);
    }
    handled(true)
}

#[cfg(test)]
#[path = "notes_tests.rs"]
mod tests;
