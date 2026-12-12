//! Tests of the messages handed over to the main thread.

use super::*;
use crate::plugins::{BuiltIn, Message};
use std::cell::RefCell;

/// A message heard: its type, length, data's words and the OS thread it ran on.
type Heard = (u32, u32, Vec<u32>, std::thread::ThreadId);

thread_local! {
    /// What the listener heard: the message, its data's words, the OS thread it ran on.
    static HEARD: RefCell<Vec<Heard>> = const { RefCell::new(Vec::new()) };
}

fn heard() -> Vec<Heard> {
    HEARD.with(|h| h.borrow_mut().drain(..).collect())
}

fn listener(e: &mut Engine, m: &Message) {
    // An object message carries the object itself; a struct message its words.
    let words = if m.len == 4 && m.kind != 24 {
        vec![m.data]
    } else {
        (0..m.len / 4).map(|i| e.mem.u32(m.data + 4 * i)).collect()
    };
    HEARD.with(|h| {
        h.borrow_mut()
            .push((m.kind, m.len, words, std::thread::current().id()))
    });
}

fn engine() -> Engine {
    heard();
    let mut e = Engine::new();
    install(&mut e);
    crate::plugins::register(
        &mut e,
        BuiltIn {
            file: "test.dll",
            name: "Test",
            version: 1,
            opcode_base: 0x3f00,
            listed: true,
            listener: Some(listener),
            save: None,
            load: None,
            pre_load: None,
            new_game: None,
        },
    );
    e
}

/// Raised on the main thread, a message goes out at once, a struct's words on the stack.
#[test]
fn on_the_main_thread_a_message_goes_out_at_once() {
    let mut e = engine();
    assert!(on_main_thread(&e));
    send(&mut e, 29, Payload::Words(vec![0x100, 4, 3]));
    send(&mut e, 27, Payload::Object(0x200));
    let me = std::thread::current().id();
    assert_eq!(
        heard(),
        [(29, 12, vec![0x100, 4, 3], me), (27, 4, vec![0x200], me)]
    );
    deliver(&mut e);
    assert!(heard().is_empty(), "nothing was queued");
}

/// Real OS threads (the loading threads' stand-ins) raise messages at the same time: none is
/// delivered there; at the main thread's safe point every one goes out, on the main thread,
/// each thread's in the order it raised them.
#[test]
fn messages_from_other_threads_are_delivered_on_the_main_thread() {
    const THREADS: u32 = 4;
    const EACH: u32 = 500;
    let mut e = engine();
    let store = e.ext_free::<HandOver>();
    std::thread::scope(|scope| {
        for t in 0..THREADS {
            scope.spawn(move || {
                for n in 0..EACH {
                    store.push(Queued {
                        kind: 31,
                        payload: Payload::Object(t << 16 | n),
                    });
                }
                assert!(HEARD.with(|h| h.borrow().is_empty()), "nothing ran here");
            });
        }
    });
    deliver(&mut e);
    let got = heard();
    assert_eq!(got.len() as u32, THREADS * EACH);
    let me = std::thread::current().id();
    assert!(got.iter().all(|(kind, _, _, at)| *kind == 31 && *at == me));
    for t in 0..THREADS {
        let order: Vec<u32> = got
            .iter()
            .map(|(_, _, w, _)| w[0])
            .filter(|w| w >> 16 == t)
            .map(|w| w & 0xffff)
            .collect();
        assert_eq!(order, (0..EACH).collect::<Vec<_>>(), "thread {t}");
    }
    deliver(&mut e);
    assert!(heard().is_empty(), "delivered once");
}

/// With nobody listening, nothing is kept.
#[test]
fn an_unheard_message_is_not_kept() {
    let mut e = Engine::new();
    install(&mut e);
    send(&mut e, 26, Payload::Words(vec![1, 2]));
    assert!(e.ext_free::<HandOver>().take().is_empty());
}

/// xNVSE's message hooks on the game's seams: OnRefSet3D with the new model, OnRefUnset3D only
/// for a reference with loaded data, OnCellStateChange with the state before, the form load and
/// unload messages, the main loop's present (`loadingScreen` 0) and the loading screen's
/// (`loadingScreen` 1).
#[test]
fn the_seams_send_xnvses_messages() {
    const AREA: u32 = 0x0200_0000;
    const REF: u32 = AREA + 0x100;
    const CELL: u32 = AREA + 0x400;
    fn store_state(e: &mut Engine, a: &[u32]) -> Ret {
        e.mem.set_u8(a[0] + 0x26, a[1] as u8);
        Ret::default()
    }
    let mut e = engine();
    e.map(AREA, 0x1000);
    e.register(0x0045_12a0, store_state);
    crate::call_sites::install(&mut e);
    let me = std::thread::current().id();
    e.site(0x0057_1090, &[REF, 0x0300_0000]);
    e.site(0x0057_10ac, &[REF]);
    e.mem.set_u32(REF + 0x64, 1);
    e.site(0x0057_10ac, &[REF]);
    e.site(0x0054_9787, &[REF]);
    e.mem.set_u8(CELL + 0x26, 3);
    e.call(0x0045_12a0, &[CELL, 4]);
    e.site(0x0084_95dc, &[REF]);
    e.site(0x0084_9769, &[REF]);
    e.site(0x0087_055e, &[]);
    e.site(0x0071_47c4, &[]);
    let got: Vec<(u32, u32, Vec<u32>)> = heard()
        .into_iter()
        .map(|(k, len, w, at)| {
            assert_eq!(at, me);
            (k, len, w)
        })
        .collect();
    assert_eq!(
        got,
        [
            (26, 8, vec![REF, 0x0300_0000]),
            (27, 4, vec![REF]),
            (28, 4, vec![REF]),
            (29, 12, vec![CELL, 4, 3]),
            (31, 4, vec![REF]),
            (32, 4, vec![REF]),
            (24, 4, vec![0]),
            (24, 4, vec![1]),
        ]
    );
}
