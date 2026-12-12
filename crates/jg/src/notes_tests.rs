// SPDX-License-Identifier: GPL-3.0-only
//! The note commands through their records, on a voice note, an image note and a sound note,
//! with stand-ins for the game's setters (each stores what it is given where the getter reads
//! it), the texture name functions and `SetThreadAllowChanges`.

use super::*;
use crate::test_support::{
    array_result, call, eax, engine_with_heap, form, form_result, n, node, r, s, set_script_ref,
    string_result,
};
use fork_catalogue::{covers, ids};
use nvse::vars::Data;

const SET_READ_OP: u32 = 0x3184;
const GET_SPEAKER: u32 = 0x3216;
const SET_SPEAKER_OP: u32 = 0x3217;
const GET_TYPE: u32 = 0x3218;
const SET_TYPE_OP: u32 = 0x3219;
const GET_SOUND: u32 = 0x321a;
const SET_SOUND_OP: u32 = 0x321b;
const GET_TOPIC: u32 = 0x321c;
const SET_TOPIC_OP: u32 = 0x321d;
const GET_IMAGE: u32 = 0x321e;
const SET_IMAGE: u32 = 0x321f;
const GET_QUESTS: u32 = 0x3220;
const ADD_QUEST: u32 = 0x3221;
const REMOVE_QUEST: u32 = 0x3222;

const VOICE_NOTE: u32 = 0x0300_4000;
const IMAGE_NOTE: u32 = 0x0300_4100;
const SOUND_NOTE: u32 = 0x0300_4200;
const TOPIC: u32 = 0x0300_4300;
const TOPIC_2: u32 = 0x0300_4340;
const SPEAKER: u32 = 0x0300_4380;
const SOUND_FORM: u32 = 0x0300_43c0;
const QUEST_A: u32 = 0x0300_4400;
const QUEST_B: u32 = 0x0300_4440;
const TEXTURE: u32 = 0x0300_4500;
const PATHS: u32 = 0x0300_4600;
const SAVES: u32 = 0x0300_4700;

fn store_data(e: &mut Engine, a: &[u32]) -> Ret {
    e.mem.set_u32(a[0] + NOTE_DATA, a[1]);
    eax(0)
}

fn store_speaker(e: &mut Engine, a: &[u32]) -> Ret {
    e.mem.set_u32(a[0] + NOTE_SPEAKER, a[1]);
    eax(0)
}

fn setup() -> Engine {
    let mut e = engine_with_heap();
    form(&mut e, VOICE_NOTE, VTBL_NOTE, 49, 0x0001_0001);
    form(&mut e, IMAGE_NOTE, VTBL_NOTE, 49, 0x0001_0002);
    form(&mut e, SOUND_NOTE, VTBL_NOTE, 49, 0x0001_0003);
    form(&mut e, TOPIC, VTBL_TOPIC, 69, 0x0002_0001);
    form(&mut e, TOPIC_2, VTBL_TOPIC, 69, 0x0002_0002);
    form(&mut e, SPEAKER, 0x0102_6464, 42, 0x0002_0003);
    form(&mut e, SOUND_FORM, 0x0104_4ffc, 13, 0x0002_0004);
    form(&mut e, QUEST_A, VTBL_QUEST, 71, 0x0003_0001);
    form(&mut e, QUEST_B, VTBL_QUEST, 71, 0x0003_0002);
    e.mem.set_u8(VOICE_NOTE + NOTE_TYPE, VOICE as u8);
    e.mem.set_u32(VOICE_NOTE + NOTE_DATA, TOPIC);
    e.mem.set_u32(VOICE_NOTE + NOTE_SPEAKER, SPEAKER);
    node(&mut e, VOICE_NOTE + NOTE_QUESTS, QUEST_A, 0);
    e.mem.set_u8(IMAGE_NOTE + NOTE_TYPE, IMAGE as u8);
    e.mem.set_u32(IMAGE_NOTE + NOTE_DATA, TEXTURE);
    e.mem.set_u8(SOUND_NOTE + NOTE_TYPE, SOUND as u8);
    e.mem.set_u32(SOUND_NOTE + NOTE_DATA, SOUND_FORM);
    e.register(SET_TYPE, |e, a| {
        e.mem.set_u8(a[0] + NOTE_TYPE, a[1] as u8);
        eax(0)
    });
    e.register(SET_SOUND, store_data);
    e.register(SET_TOPIC, store_data);
    e.register(SET_SPEAKER, store_speaker);
    e.register(SET_READ, |e, a| {
        // The read flag and the save permission it was written under.
        e.mem.set_u8(a[0] + 0x7d, a[1] as u8);
        let allowed = e.mem.u8(SAVES);
        e.mem.set_u8(a[0] + 0x7e, allowed);
        eax(0)
    });
    e.register(SET_THREAD_ALLOW_CHANGES, |e, a| {
        let before = e.mem.u8(a[0]);
        e.mem.set_u8(a[0], a[1] as u8);
        eax(u32::from(before))
    });
    e.mem.set_u32(SAVE_LOAD_GAME, SAVES);
    e.mem.set_u8(SAVES, 1);
    e.mem.write(PATHS, b"Notes\\map.dds\0");
    e.mem.set_u32(TEXTURE, PATHS);
    e.register(GET_TEXTURE_NAME, |e, a| eax(e.mem.u32(a[0])));
    e.register(SET_TEXTURE_NAME, |e, a| {
        let text = nvse::table::guest_text(e, a[1]);
        e.mem.write(PATHS + 0x40, &text);
        e.mem.set_u8(PATHS + 0x40 + text.len() as u32, 0);
        e.mem.set_u32(a[0], PATHS + 0x40);
        eax(0)
    });
    for (i, f) in [
        VOICE_NOTE, IMAGE_NOTE, SOUND_NOTE, TOPIC, TOPIC_2, SPEAKER, SOUND_FORM, QUEST_A, QUEST_B,
    ]
    .iter()
    .enumerate()
    {
        set_script_ref(&mut e, 1 + i as u16, *f);
    }
    e
}

const R_VOICE: u16 = 1;
const R_IMAGE: u16 = 2;
const R_SOUND: u16 = 3;
const R_TOPIC: u16 = 4;
const R_TOPIC_2: u16 = 5;
const R_SPEAKER: u16 = 6;
const R_SOUND_FORM: u16 = 7;
const R_QUEST_A: u16 = 8;
const R_QUEST_B: u16 = 9;

fn run(e: &mut Engine, opcode: u32, args: &[Vec<u8>]) -> f64 {
    let (ok, v) = call(e, opcode, 0, args);
    assert_eq!(ok, 1);
    v
}

fn id_of(e: &mut Engine, opcode: u32, note: u16) -> u32 {
    form_result(run(e, opcode, &[r(note)]))
}

#[test]
fn records_sit_at_their_opcodes() {
    let opcodes: Vec<u32> = COMMANDS.iter().map(|c| c.opcode).collect();
    assert_eq!(
        opcodes,
        [
            SET_READ_OP,
            GET_SPEAKER,
            SET_SPEAKER_OP,
            GET_TYPE,
            SET_TYPE_OP,
            GET_SOUND,
            SET_SOUND_OP,
            GET_TOPIC,
            SET_TOPIC_OP,
            GET_IMAGE,
            SET_IMAGE,
            GET_QUESTS,
            ADD_QUEST,
            REMOVE_QUEST
        ]
    );
}

#[test]
fn type_is_read_and_set_within_range() {
    covers(&[
        ids::extenders::johnnyguitar::GETNOTETYPE,
        ids::extenders::johnnyguitar::SETNOTETYPE,
    ]);
    let mut e = setup();
    assert_eq!(run(&mut e, GET_TYPE, &[r(R_VOICE)]), 3.0);
    assert_eq!(run(&mut e, GET_TYPE, &[r(R_IMAGE)]), 2.0);
    assert_eq!(run(&mut e, SET_TYPE_OP, &[r(R_IMAGE), n(1)]), 1.0);
    assert_eq!(run(&mut e, GET_TYPE, &[r(R_IMAGE)]), 1.0);
    assert_eq!(run(&mut e, SET_TYPE_OP, &[r(R_IMAGE), n(4)]), 0.0);
    assert_eq!(run(&mut e, SET_TYPE_OP, &[r(R_IMAGE), n(-1)]), 0.0);
    assert_eq!(run(&mut e, GET_TYPE, &[r(R_TOPIC)]), 0.0, "not a note");
}

#[test]
fn topic_and_speaker_belong_to_voice_notes() {
    covers(&[
        ids::extenders::johnnyguitar::GETNOTETOPIC,
        ids::extenders::johnnyguitar::SETNOTETOPIC,
        ids::extenders::johnnyguitar::GETNOTESPEAKER,
        ids::extenders::johnnyguitar::SETNOTESPEAKER,
    ]);
    let mut e = setup();
    assert_eq!(id_of(&mut e, GET_TOPIC, R_VOICE), 0x20001);
    assert_eq!(id_of(&mut e, GET_SPEAKER, R_VOICE), 0x20003);
    assert_eq!(
        id_of(&mut e, GET_TOPIC, R_IMAGE),
        0,
        "an image note has no topic"
    );
    assert_eq!(run(&mut e, SET_TOPIC_OP, &[r(R_VOICE), r(R_TOPIC_2)]), 1.0);
    assert_eq!(id_of(&mut e, GET_TOPIC, R_VOICE), 0x20002);
    assert_eq!(
        run(&mut e, SET_TOPIC_OP, &[r(R_VOICE), r(R_QUEST_A)]),
        0.0,
        "not a topic"
    );
    assert_eq!(
        run(&mut e, SET_TOPIC_OP, &[r(R_SOUND), r(R_TOPIC)]),
        0.0,
        "not a voice note"
    );
    // The speaker is taken unchecked.
    assert_eq!(
        run(&mut e, SET_SPEAKER_OP, &[r(R_VOICE), r(R_QUEST_B)]),
        1.0
    );
    assert_eq!(id_of(&mut e, GET_SPEAKER, R_VOICE), 0x30002);
    assert_eq!(
        run(&mut e, SET_SPEAKER_OP, &[r(R_IMAGE), r(R_SPEAKER)]),
        0.0
    );
}

#[test]
fn sound_belongs_to_sound_notes() {
    covers(&[
        ids::extenders::johnnyguitar::GETNOTESOUND,
        ids::extenders::johnnyguitar::SETNOTESOUND,
    ]);
    let mut e = setup();
    assert_eq!(id_of(&mut e, GET_SOUND, R_SOUND), 0x20004);
    assert_eq!(id_of(&mut e, GET_SOUND, R_VOICE), 0);
    assert_eq!(run(&mut e, SET_SOUND_OP, &[r(R_SOUND), r(R_TOPIC)]), 1.0);
    assert_eq!(id_of(&mut e, GET_SOUND, R_SOUND), 0x20001, "unchecked");
    assert_eq!(
        run(&mut e, SET_SOUND_OP, &[r(R_VOICE), r(R_SOUND_FORM)]),
        0.0
    );
}

#[test]
fn image_path_is_read_and_set() {
    covers(&[
        ids::extenders::johnnyguitar::GETNOTEIMAGE,
        ids::extenders::johnnyguitar::SETNOTEIMAGE,
    ]);
    let mut e = setup();
    let id = run(&mut e, GET_IMAGE, &[r(R_IMAGE)]);
    assert_eq!(string_result(&e, id), "Notes\\map.dds");
    assert_eq!(
        run(&mut e, SET_IMAGE, &[r(R_IMAGE), s("Notes\\x.dds")]),
        1.0
    );
    let id = run(&mut e, GET_IMAGE, &[r(R_IMAGE)]);
    assert_eq!(string_result(&e, id), "Notes\\x.dds");
    assert_eq!(
        run(&mut e, GET_IMAGE, &[r(R_VOICE)]),
        0.0,
        "nothing assigned"
    );
    assert_eq!(run(&mut e, SET_IMAGE, &[r(R_VOICE), s("a")]), 0.0);
}

#[test]
fn quests_are_listed_as_numbers_added_and_removed() {
    covers(&[
        ids::extenders::johnnyguitar::GETNOTEQUESTLIST,
        ids::extenders::johnnyguitar::ADDNOTEQUEST,
        ids::extenders::johnnyguitar::REMOVENOTEQUEST,
    ]);
    let mut e = setup();
    let quests = |e: &mut Engine, note: u16| {
        let id = run(e, GET_QUESTS, &[r(note)]);
        array_result(e, id)
    };
    assert_eq!(quests(&mut e, R_VOICE), [Data::Number(f64::from(0x30001))]);
    assert_eq!(run(&mut e, ADD_QUEST, &[r(R_VOICE), r(R_QUEST_B)]), 1.0);
    assert_eq!(
        quests(&mut e, R_VOICE),
        [
            Data::Number(f64::from(0x30001)),
            Data::Number(f64::from(0x30002))
        ]
    );
    assert_eq!(run(&mut e, REMOVE_QUEST, &[r(R_VOICE), r(R_QUEST_A)]), 1.0);
    assert_eq!(quests(&mut e, R_VOICE), [Data::Number(f64::from(0x30002))]);
    assert_eq!(
        run(&mut e, ADD_QUEST, &[r(R_VOICE), r(R_TOPIC)]),
        0.0,
        "not a quest"
    );
    assert_eq!(quests(&mut e, R_IMAGE), [], "no quests");
    assert_eq!(quests(&mut e, R_TOPIC), [], "not a note");
}

#[test]
fn read_flag_is_written_under_the_save_permission_asked() {
    covers(&[ids::extenders::johnnyguitar::SETNOTEREAD]);
    let mut e = setup();
    assert_eq!(run(&mut e, SET_READ_OP, &[r(R_VOICE), n(1)]), 1.0);
    assert_eq!(e.mem.u8(VOICE_NOTE + 0x7d), 1);
    assert_eq!(
        e.mem.u8(VOICE_NOTE + 0x7e),
        0,
        "no save without the third argument"
    );
    assert_eq!(e.mem.u8(SAVES), 1, "the permission restored");
    assert_eq!(run(&mut e, SET_READ_OP, &[r(R_VOICE), n(0), n(1)]), 1.0);
    assert_eq!(e.mem.u8(VOICE_NOTE + 0x7d), 0);
    assert_eq!(e.mem.u8(VOICE_NOTE + 0x7e), 1);
    // Any form: the plugin does not check the type.
    assert_eq!(run(&mut e, SET_READ_OP, &[r(R_TOPIC), n(5)]), 1.0);
    assert_eq!(e.mem.u8(TOPIC + 0x7d), 1);
}
