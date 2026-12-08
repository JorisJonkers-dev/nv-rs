// SPDX-License-Identifier: GPL-3.0-only
//! The runner's place in the game's frame. The game's own functions (cell loads, placement) must run
//! on the game's main thread inside a frame: called from the host's thread between frames they wait
//! for loader threads while the host holds the kernel lock (the first try of this slice spun there
//! for minutes). So the runner is called at the entry of `Main::OnIdle` (`0086e650`): this module
//! registers a function there that runs the runner and then the translation itself.

use crate::Runner;
use engine::prelude::*;
use engine::units::fallout_misc::main::fn_0086e650;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::Mutex;
use std::time::Instant;

/// `Main::OnIdle`.
const ON_IDLE: u32 = 0x0086_e650;
/// Not ended.
const RUNNING: i32 = i32::MIN;

static RUNNER: Mutex<Option<(Runner, Instant)>> = Mutex::new(None);
static EXIT: AtomicI32 = AtomicI32::new(RUNNING);

/// `main`'s call of `StartMenu::Create(0, 0)` (`007053f0`, no argument) before its message loop.
const START_MENU_CREATE_AT_START: u32 = 0x0070_53f0;

/// Before the game's code starts ([`host::fork_prestart`]): no main menu is built (so no menu music or menu assets are
/// loaded either); the runner sends the player to the first place from the first frame. Only called for `NV_SCENE_MENU=0`.
pub fn skip_main_menu() {
    host::fork_prestart::add(|e| e.register(START_MENU_CREATE_AT_START, |_, _| Ret::default()));
}

/// `MoviePlayer::StartSequence` (`00ec16d0`, thiscall): `main`'s start of the intro movie sequence (it creates the sequence thread
/// and waits for it), and the loading menu's start of the title music's sequence.
const MOVIE_START_SEQUENCE: u32 = 0x00ec_16d0;
/// `MoviePlayer::Play` (`00ec2320`, thiscall: the player, the file name, then nine bytes): plays one movie to its end inside
/// the call. Its callers: the script command `PlayBink` (`005d15d0`), which the opening quest `VCG00` runs at stage 0 as
/// `PlayBink "FNVIntro.bik" 1 1 0 1` (docs/MOVIES.md), and `PlayerCharacter::PositionPlayer` while a new game's flag
/// (`011d8907`) is set, which the runner sets as `ConfirmNewGame` does.
const MOVIE_PLAY: u32 = 0x00ec_2320;

/// Before the game's code starts: no movie is played ([`no_movies`]). Measured in docs/fork/SCENE.md ("No main menu").
pub fn skip_intro_movie() {
    host::fork_prestart::add(no_movies);
}

/// The movie player plays nothing: the intro sequence is not started, and a single movie answers "not every frame shown"
/// at once (its callers go on as after a skipped movie: `PlayBink` returns true and the quest sets its next stage). The
/// intro sequence alone is not enough: `sIntroSequence` is empty in the game's own INI, and the movie a start without the
/// menu showed (nv-rs-scene bench, Raul's Toolbox issue 984: `movie.frame x2145` in the log) is the opening quest's
/// `PlayBink "FNVIntro.bik"`, played through `MoviePlayer::Play`.
pub(crate) fn no_movies(e: &mut Engine) {
    e.register(MOVIE_START_SEQUENCE, |_, _| Ret::default());
    e.register(MOVIE_PLAY, |e, a| {
        let name = a.get(1).map_or_else(Vec::new, |&at| {
            if at == 0 {
                Vec::new()
            } else {
                e.mem.cstr(at)
            }
        });
        fork_log::info!(target: "scene", "scene: movie {} not played (NV_SCENE_INTRO=0)", String::from_utf8_lossy(&name));
        Ret::default()
    });
}

/// Registers the runner at `Main::OnIdle`. Call once, after the host started (real threads take the
/// registration too) and before main's next frame.
pub fn install(e: &mut Engine, runner: Runner) {
    crate::view::install(e);
    *RUNNER.lock().unwrap_or_else(|p| p.into_inner()) = Some((runner, Instant::now()));
    e.register(ON_IDLE, |e, a| {
        {
            let mut slot = RUNNER.lock().unwrap_or_else(|p| p.into_inner());
            if let Some((runner, started)) = slot.as_mut() {
                if EXIT.load(Ordering::Relaxed) == RUNNING {
                    if let Some(status) = runner.frame(e, started.elapsed().as_secs_f64()) {
                        EXIT.store(status, Ordering::Relaxed);
                    }
                }
            }
        }
        fn_0086e650(e, Ptr::new(a[0]));
        Ret::default()
    });
}

/// The status the scene run ends with, once it has ended; the viewer's loop checks it after each frame.
pub fn exit_status() -> Option<i32> {
    match EXIT.load(Ordering::Relaxed) {
        RUNNING => None,
        status => Some(status),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_movie_is_played_neither_the_intro_sequence_nor_the_opening_quests_play_bink() {
        let mut e = Engine::new();
        // Stand-ins for the movie player's translations: a call that reaches them would play a movie.
        e.register(MOVIE_PLAY, |_, _| panic!("MoviePlayer::Play ran"));
        e.register(MOVIE_START_SEQUENCE, |_, _| {
            panic!("MoviePlayer::StartSequence ran")
        });
        no_movies(&mut e);
        let name = e.mem.alloc(0x20);
        e.mem.write(name, b"FNVIntro.bik\0");
        // `PlayBink "FNVIntro.bik" 1 1 0 1`'s call: the player, the name, nine bytes.
        let played = e
            .call(
                MOVIE_PLAY,
                &args![0x1234u32, name, 1u32, 0u32, 0u32, 0u32, 1u32, 0u32, 1u32, 1u32, 0u32],
            )
            .u32();
        assert_eq!(
            played & 0xff,
            0,
            "not every frame shown: the movie was skipped"
        );
        // `main`'s intro sequence.
        e.call(
            MOVIE_START_SEQUENCE,
            &args![0x1234u32, name, 0u32, u32::MAX, 1u32, 1u32, 0.0f32],
        );
    }
}
