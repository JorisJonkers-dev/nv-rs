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

/// nv-rs#1339: with `NV_LATE_AI=1` the late AI body runs on the stepped Havok helper while main
/// joins it. A reference attach on that path raises xNVSE's reference-attach message there: the
/// helper must not wait for the script extender's slot that main holds (main waits for the
/// helper), must not run the plugin's listener (plugin code runs on main only), and must give the
/// slot back when its job ends, so main's next use of it does not wait for the idle helper. The
/// whole frame runs on a thread of its own, watched with a time limit: a deadlock fails the test
/// instead of hanging it.
#[test]
fn a_late_ai_job_on_the_havok_helper_hands_its_message_over_without_a_deadlock() {
    use engine_core::{late_ai, real_threads, Ptr};
    use std::sync::mpsc;
    use std::time::Duration;

    const REF: u32 = 0x0200_0100;
    // The late AI body's queued child attach, reduced to the extender's site it reaches.
    fn body(e: &mut Engine, this: Ptr) {
        assert!(real_threads::on_havok_helper(), "the body ran inline");
        e.site(crate::call_sites::REF_ATTACH.addr(), &[this.addr()]);
    }

    let (done, finished) = mpsc::channel();
    std::thread::Builder::new()
        .name("late-ai frame".into())
        .spawn(move || {
            let mut e = engine();
            e.share_ext::<Nvse>();
            // The cell state setter the sites wrap; this test does not call it.
            e.register(0x0045_12a0, |_, _| Ret::default());
            crate::call_sites::install(&mut e);
            // Main holds the script extender's slot from earlier in the frame.
            let _ = e.ext::<Nvse>();
            late_ai::set_on_for_test(true);
            late_ai::update(&mut e, Ptr::new(REF), body as late_ai::LateAiBody);
            late_ai::set_on_for_test(false);
            assert!(heard().is_empty(), "the listener ran off main");
            // Main takes the slot again (the helper gave it back) and delivers at its safe point.
            let _ = e.ext::<Nvse>();
            deliver(&mut e);
            done.send(heard()).expect("the test is waiting");
        })
        .expect("the frame's thread");
    let got = match finished.recv_timeout(Duration::from_secs(20)) {
        Ok(got) => got,
        Err(mpsc::RecvTimeoutError::Timeout) => {
            panic!("deadlock: main joins the Havok helper, the helper waits for main's slot")
        }
        Err(mpsc::RecvTimeoutError::Disconnected) => panic!("the frame stopped (above)"),
    };
    let heard: Vec<(u32, u32, Vec<u32>)> = got.into_iter().map(|(k, l, w, _)| (k, l, w)).collect();
    assert_eq!(
        heard,
        [(28, 4, vec![REF])],
        "the attach message, once, on main"
    );
}
