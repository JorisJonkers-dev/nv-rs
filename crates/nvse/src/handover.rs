//! xNVSE's messages whose call sites run on whatever thread the game is on: the present
//! (`OnFramePresent`, the loading screen's on the loading thread), the reference, cell and form
//! load messages (`OnRefSet3D` to `OnNonPersistentFormUnload`, 26 to 32), which the game raises
//! on its loading threads too (`Hooks_Other.cpp`, `Hooks_Gameplay.cpp` (xNVSE)).
//!
//! xNVSE calls the listeners right there, on that thread. Here a listener may be plugin code,
//! which runs only on the game's main thread (one x86 interpreter state, the plugin host's): a
//! message raised on another thread is handed over, queued in a store every thread's engine
//! shares, and delivered on the main thread at the next safe point (the main loop's tick, before
//! `MainGameLoop`), in the order raised, its data copied with it. Raised on the main thread, it
//! goes out at once, as in xNVSE. A late AI job (`NV_LATE_AI`, `engine_core::late_ai`) runs main's
//! own frame tail on a helper while main waits: main delivers right after that join, so the
//! job's messages go out in the frame they were raised in, before the tail's next call.
//!
//! What the hand-over changes: a listener hears a loading thread's message later than xNVSE's
//! would (at most one frame), on the main thread, and the object it names may have changed or
//! gone by then (a reference unloaded in between): its pointer is what the message carried.

use crate::plugins;
use crate::Nvse;
use engine_core::prelude::*;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

/// What a message's data is: an object's address itself (`data` = the pointer, length 4), or
/// a small struct of words xNVSE builds on its stack (`data` = its address).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Payload {
    Object(u32),
    Words(Vec<u32>),
}

/// One message waiting for the main thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Queued {
    pub kind: u32,
    pub payload: Payload,
}

/// The messages handed over, oldest first; one for the game, shared by every thread's engine.
#[derive(Default)]
pub struct HandOver {
    queue: Mutex<VecDeque<Queued>>,
    len: AtomicUsize,
}

impl HandOver {
    /// Queues a message raised off the main thread.
    pub fn push(&self, q: Queued) {
        let mut queue = self.queue.lock().unwrap_or_else(|p| p.into_inner());
        queue.push_back(q);
        self.len.store(queue.len(), Ordering::Release);
    }

    /// Takes every queued message, oldest first.
    pub fn take(&self) -> Vec<Queued> {
        if self.len.load(Ordering::Acquire) == 0 {
            return Vec::new();
        }
        let mut queue = self.queue.lock().unwrap_or_else(|p| p.into_inner());
        self.len.store(0, Ordering::Release);
        queue.drain(..).collect()
    }
}

/// Makes the store (before the threads start, so every thread's engine shares it), and has the
/// late AI job's poster deliver right after its join ([`deliver`]): what the job raised on its
/// helper goes out in the same frame, where the body's inline run would have raised it.
pub fn install(e: &mut Engine) {
    e.ext_free::<HandOver>();
    engine_core::late_ai::set_after_join(e, deliver);
}

/// Whether this is the game's main thread, the one plugin code runs on: not another game thread
/// (the loading thread, with real threads or the switched ones), not a helper (draw, scene, Havok
/// and its jobs, the pool's), though a stepped helper answers with main's thread id (nv-rs#1339:
/// the late AI body's reference attaches on the Havok helper).
pub fn on_main_thread(e: &Engine) -> bool {
    engine_core::thread_host::on_main(e)
        && !engine_core::real_threads::on_other_game_thread()
        && !engine_core::real_threads::on_draw_helper()
        && !engine_core::real_threads::on_scene_helper()
        && !engine_core::real_threads::on_havok_helper()
        && !engine_core::real_threads::on_pool_helper()
}

/// Whether anything listens to xNVSE's messages (a built-in or a loaded plugin).
fn listened(e: &Engine) -> bool {
    e.ext_get::<Nvse>()
        .is_some_and(|n| n.plugins.built_ins.iter().any(|p| p.listener.is_some()))
}

/// `PluginManager::Dispatch_Message(0, kind, data, len, nullptr)` from a site on any thread: at
/// once on the main thread, else handed over.
pub fn send(e: &mut Engine, kind: u32, payload: Payload) {
    if !listened(e) {
        return;
    }
    let q = Queued { kind, payload };
    if on_main_thread(e) {
        dispatch_now(e, &q);
    } else {
        e.ext_free::<HandOver>().push(q);
    }
}

/// The safe point: every handed-over message goes out, oldest first, then the removals of form
/// extra data handed over ([`crate::form_extra_data::deliver`]), then the calls other game
/// threads handed to main ([`engine_core::main_calls::serve`]) (main thread only).
pub fn deliver(e: &mut Engine) {
    if !on_main_thread(e) {
        return;
    }
    for q in e.ext_free::<HandOver>().take() {
        dispatch_now(e, &q);
    }
    // Then the form extra data of forms gone on other threads (their unload messages first).
    crate::form_extra_data::deliver(e);
    // Then the calls other game threads handed to main (plugin code the game called from a
    // thread of its own, nv-rs#1376): with real threads they are served here once a frame, and in
    // main's waits and sleeps between.
    engine_core::main_calls::serve(e);
}

fn dispatch_now(e: &mut Engine, q: &Queued) {
    match &q.payload {
        Payload::Object(at) => plugins::dispatch(e, q.kind, *at, 4),
        Payload::Words(words) => {
            let len = 4 * words.len() as u32;
            e.with_stack(len.max(4), |e, at| {
                for (i, w) in words.iter().enumerate() {
                    e.mem.set_u32(at.addr() + 4 * i as u32, *w);
                }
                plugins::dispatch(e, q.kind, at.addr(), len);
            });
        }
    }
}

#[cfg(test)]
#[path = "handover_tests.rs"]
mod tests;
