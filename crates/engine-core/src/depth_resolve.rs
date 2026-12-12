// SPDX-License-Identifier: GPL-3.0-only
//! Depth Resolve (nv-rs#520, a fork setting: `shaders.depth_resolve`, taken only with
//! `shaders.reversed_depth`). The NVSE plugin Depth Resolve (its DLL and its shaders are read here, not
//! copied) makes the game's depth readable to the shaders of its pack: the scene's depth is copied into an
//! `INTZ` texture (the layer answers AMD's RESZ request, `crates/d3d9-wgpu/src/resz.rs`) and the game's
//! passes that read depth take it from there. The engine loads no plugin DLL, so with the setting on it
//! makes the plugin's changes to the exe itself; off, nothing here runs and the frame is the game's.
//!
//! The plugin's patch sites (FalloutNV.exe 1.4.0.525; its `NVSEPlugin_Load` writes them):
//! - the water pass's first-person block of the world draw (`00870bd0`): the `jne` at `00870eb3` becomes
//!   `jmp 00870ee8`, so the block (`00874b50` and `008746d0`) does not run and the stage flag stays clear.
//!   This is the one change made so far.
//!
//! Left out for now, each for a reason written in `docs/fork/GRAPHICS.md` ("Readable depth"): the
//! `GetDepthTexture` answer (`00b54090`) and the INTZ texture it answers with, the depth-of-field depth
//! pass (`00875e40`) and the depth-of-field parameters (`010bc410`), and the accumulator's order
//! (`00b65ae0`, `00b65c60`).
//!
//! The switch is set by the host at the start (the graphics settings) and read by the translated
//! functions it changes; the tests choose per thread ([`for_this_thread`]).

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

static ON: AtomicBool = AtomicBool::new(false);
/// How many threads hold a [`ThreadChoice`] (0 in a run: then no thread's own choice is looked at).
static THREAD_CHOICES: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    static THREAD_ON: Cell<Option<bool>> = const { Cell::new(None) };
}

/// Turns Depth Resolve's changes on or off for the process. The host sets it once, before the game starts.
pub fn set(on: bool) {
    ON.store(on, Ordering::Relaxed);
}

/// Whether Depth Resolve's changes are made: this thread's [`ThreadChoice`] while one is held, else the
/// process's [`set`].
#[inline]
pub fn wanted() -> bool {
    if THREAD_CHOICES.load(Ordering::Relaxed) != 0 {
        if let Some(on) = THREAD_ON.with(Cell::get) {
            return on;
        }
    }
    ON.load(Ordering::Relaxed)
}

/// A choice for the calling thread only, over the process's, until dropped: the seams' tests run side
/// by side in one process and must not see each other's choice.
pub struct ThreadChoice {
    before: Option<bool>,
}

/// Chooses for the calling thread only (see [`ThreadChoice`]).
pub fn for_this_thread(on: bool) -> ThreadChoice {
    THREAD_CHOICES.fetch_add(1, Ordering::Relaxed);
    ThreadChoice {
        before: THREAD_ON.with(|c| c.replace(Some(on))),
    }
}

impl Drop for ThreadChoice {
    fn drop(&mut self) {
        THREAD_ON.with(|c| c.set(self.before));
        THREAD_CHOICES.fetch_sub(1, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn depth_resolve_is_off_unless_the_host_turns_it_on() {
        assert!(!wanted());
    }

    #[test]
    fn a_thread_s_choice_is_its_own() {
        assert!(!wanted());
        {
            let _on = for_this_thread(true);
            assert!(wanted());
            let other = std::thread::spawn(wanted).join().unwrap();
            assert!(!other, "another thread keeps the process's choice");
            let _off = for_this_thread(false);
            assert!(!wanted(), "the innermost choice of this thread counts");
        }
        assert!(!wanted());
    }
}
