// SPDX-License-Identifier: GPL-3.0-only
//! Where kNVSE's script commands change an actor's animations: at once, or on the main thread.
//!
//! Translated from kNVSE (korri123/kNVSE at 0777ffb, `NOTICE`), `commands_animation.cpp`
//! (`QueueScriptAnimOperation`) and `main.cpp` (`g_mainThreadQueue.RunAllAndClear` at
//! `kMessage_MainGameLoop`). An operation runs at once for the player on the main thread, or when
//! the game is not running its AI linear tasks (`AILinearTaskManager::ShouldQueue3DTask`,
//! `008c7aa0`, false); the command's result is then the operation's. Otherwise the result is 1
//! and the operation waits for xNVSE's next `MainGameLoop`, which comes before those threads
//! start, and its own result is dropped. An operation names its actor by form id and looks it up
//! again when it runs (`LookupFormByID`), as kNVSE's lambdas do.

use crate::playing::is_actor;
use crate::seam::PLAYER_SINGLETON;
use crate::State;
use engine_core::prelude::*;
use nvse::CommandArgs;

/// A queued operation: its result.
pub type Op = Box<dyn FnOnce(&mut Engine) -> f64 + Send>;

/// `AILinearTaskManager::ShouldQueue3DTask` (`008c7aa0`, cdecl, no arguments).
pub(crate) const SHOULD_QUEUE_3D_TASK: u32 = 0x008c_7aa0;
/// `LookupFormByID` (`004839c0`, cdecl: the form id; the form or 0).
pub(crate) const LOOKUP_FORM_BY_ID: u32 = 0x0048_39c0;

/// `QueueScriptAnimOperation(actor, result, op)`.
pub(crate) fn run_or_queue(e: &mut Engine, actor: u32, a: &CommandArgs, op: Op) {
    let player: u32 = e.global(PLAYER_SINGLETON);
    let player_on_main = actor == player && nvse::handover::on_main_thread(e);
    if player_on_main || !e.call(SHOULD_QUEUE_3D_TASK, &args![]).bool() {
        let result = op(e);
        a.set_result(e, result);
        return;
    }
    a.set_result(e, 1.0);
    e.ext::<State>().queue.push(op);
}

/// The queued operations, oldest first, each once (`RunAllAndClear`); what they queue in turn
/// waits for the next frame.
pub(crate) fn run_queued(e: &mut Engine) {
    let ops = std::mem::take(&mut e.ext::<State>().queue);
    for op in ops {
        op(e);
    }
}

/// The actor of a form id, 0 when the id names no actor (`LookupFormByID` and `IsActor`).
pub(crate) fn actor_by_id(e: &mut Engine, id: u32) -> u32 {
    let form = e.call(LOOKUP_FORM_BY_ID, &args![id]).u32();
    if is_actor(e, form) {
        form
    } else {
        0
    }
}

#[cfg(test)]
#[path = "queue_tests.rs"]
mod tests;
