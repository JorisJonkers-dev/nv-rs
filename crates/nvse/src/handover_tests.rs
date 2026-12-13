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

/// What one frame with a late AI job on the Havok helper heard: before `late_ai::update`
/// returned and the frame tail's next call, at main's next safe point, and main's thread.
type LateAiFrame = (Vec<Heard>, Vec<Heard>, std::thread::ThreadId);

const LATE_REF: u32 = 0x0200_0100;
const TAIL_REF: u32 = 0x0200_0200;

/// One frame with `NV_LATE_AI=1`, once for the process (the stepped Havok helper belongs to one
/// run a process): the late AI body's queued child attach, reduced to the extender's site it
/// reaches, runs on the helper while main, holding the script extender's slot from earlier in the
/// frame, joins it; then the frame tail's next call raises its own message on main. The whole
/// frame runs on a thread of its own, watched with a time limit: a deadlock fails the tests
/// instead of hanging them.
fn late_ai_frame() -> &'static Result<LateAiFrame, &'static str> {
    use engine_core::{late_ai, real_threads, Ptr};
    use std::sync::mpsc;
    use std::time::Duration;

    fn body(e: &mut Engine, this: Ptr) {
        assert!(real_threads::on_havok_helper(), "the body ran inline");
        e.site(crate::call_sites::REF_ATTACH.addr(), &[this.addr()]);
        assert!(heard().is_empty(), "the listener ran on the helper");
    }

    static FRAME: std::sync::OnceLock<Result<LateAiFrame, &'static str>> =
        std::sync::OnceLock::new();
    FRAME.get_or_init(|| {
        let (done, finished) = mpsc::channel();
        std::thread::Builder::new()
            .name("late-ai frame".into())
            .spawn(move || {
                let mut e = engine();
                e.share_ext::<Nvse>();
                // The cell state setter the sites wrap; this frame does not call it.
                e.register(0x0045_12a0, |_, _| Ret::default());
                crate::call_sites::install(&mut e);
                // Main holds the script extender's slot from earlier in the frame.
                let _ = e.ext::<Nvse>();
                late_ai::set_on_for_test(true);
                late_ai::update(&mut e, Ptr::new(LATE_REF), body as late_ai::LateAiBody);
                late_ai::set_on_for_test(false);
                assert!(!late_ai::posted(), "the job was still in flight");
                // The frame tail's next call, on main: its message goes out at once.
                e.site(crate::call_sites::REF_ATTACH.addr(), &[TAIL_REF]);
                let same_frame = heard();
                // Main takes the slot again (the helper gave it back) at its next safe point.
                let _ = e.ext::<Nvse>();
                deliver(&mut e);
                done.send((same_frame, heard(), std::thread::current().id()))
                    .expect("the test is waiting");
            })
            .expect("the frame's thread");
        match finished.recv_timeout(Duration::from_secs(20)) {
            Ok(got) => Ok(got),
            Err(mpsc::RecvTimeoutError::Timeout) => {
                Err("deadlock: main joins the Havok helper, the helper waits for main's slot")
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => Err("the frame stopped (above)"),
        }
    })
}

/// nv-rs#1339: with `NV_LATE_AI=1` the late AI body runs on the stepped Havok helper while main
/// joins it. A reference attach on that path raises xNVSE's reference-attach message there: the
/// helper must not wait for the script extender's slot that main holds (main waits for the
/// helper), must not run the plugin's listener (plugin code runs on main only), and must give the
/// slot back when its job ends, so main's next use of it (the delivery after the join, the next
/// safe point) does not wait for the idle helper.
#[test]
fn a_late_ai_job_on_the_havok_helper_hands_its_message_over_without_a_deadlock() {
    let (same_frame, next_frame, main) = match late_ai_frame() {
        Ok(frame) => frame,
        Err(why) => panic!("{why}"),
    };
    let all: Vec<&Heard> = same_frame.iter().chain(next_frame).collect();
    assert!(
        all.iter().all(|h| h.3 == *main),
        "the listener ran off main"
    );
    let attaches: Vec<&&Heard> = all.iter().filter(|h| h.2 == [LATE_REF]).collect();
    assert_eq!(attaches.len(), 1, "the attach message, once, on main");
    assert_eq!((attaches[0].0, attaches[0].1), (28, 4));
}

/// A late AI job's message reaches the listeners in the frame it was raised in: main delivers
/// right after the join, inside `late_ai::update`, before the frame tail's next call raises its
/// own message. So the order heard is the order raised, as with the body inline, all of it on
/// main, and main's next safe point has nothing left of it.
#[test]
fn a_late_ai_jobs_message_is_delivered_in_the_same_frame_right_after_the_join() {
    let (same_frame, next_frame, main) = match late_ai_frame() {
        Ok(frame) => frame,
        Err(why) => panic!("{why}"),
    };
    assert_eq!(
        *same_frame,
        [
            (28, 4, vec![LATE_REF], *main),
            (28, 4, vec![TAIL_REF], *main)
        ],
        "the job's message first, then the tail's, both on main, in this frame"
    );
    assert!(next_frame.is_empty(), "{next_frame:?}");
}

/// The safe point also runs the calls other game threads handed to main (nv-rs#1376: plugin code
/// the game calls from a thread of its own). With real threads and main in no wait, a thread's
/// call is answered by main's next safe point, on main.
#[test]
fn the_safe_point_serves_a_call_a_game_thread_handed_to_main() {
    use engine_core::{main_calls, real_threads, thread_host};
    const THREAD: u32 = 0x0040_9000;
    const BLOCK: u32 = 0x0300_0000;
    fn on_main(e: &mut Engine, _: u32, args: &[u32]) -> Ret {
        assert!(on_main_thread(e), "served on the main thread");
        Ret {
            eax: args[0] + 1,
            ..Ret::default()
        }
    }
    fn asks(e: &mut Engine, _: &[u32]) -> Ret {
        let answer = main_calls::run_on_main(e, on_main, 0x2000_0000, &[41]);
        e.mem.set_u32(BLOCK, answer.map_or(u32::MAX, |r| r.eax));
        Ret::default()
    }
    let mut e = Engine::new();
    e.mem.map(BLOCK, 0x1000);
    install(&mut e);
    crate::form_extra_data::install(&mut e);
    main_calls::install(&mut e);
    main_calls::set_wait_limit(&mut e, std::time::Duration::from_secs(5));
    e.register(THREAD, asks);
    real_threads::start(&mut e).expect("real threads on");
    thread_host::create(&mut e, 0xa10, THREAD, 0, false);
    let started = std::time::Instant::now();
    while e.mem.u32(BLOCK) == 0 {
        assert!(started.elapsed().as_secs() < 30, "a hang");
        deliver(&mut e);
        std::thread::yield_now();
    }
    assert_eq!(e.mem.u32(BLOCK), 42, "answered, not refused");
}
