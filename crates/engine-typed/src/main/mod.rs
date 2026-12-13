//! The main family (`NV_TYPED=main`): the game's entry point and the start-up and shut-down around
//! it, from the game's main unit (`fallout/misc` in the Xbox PDB). `main` (`WinMain`, `0086a850`) opens the logs, makes
//! the window and the `Main` object, initialises the renderer, the shaders and the world, runs the
//! message loop and shuts everything down in reverse; the family also has the pieces it drives:
//! the `MessageBox` wrapper and the warning menu callback, the renderer's callback arrays and
//! off-screen frame guards, the shader timer and shader set-up, the small global setters and
//! getters, the `Main` object's constructor with the task queues it builds, the `TES` and scene
//! graph start-up, and the per-frame idle update (`0086e650`) with its rendering half
//! (`0086ff70`).
//!
//! Stage 1: the objects stay in guest memory where the game made them. Each function stays
//! registered at its exe address; a call inside the family is a `typed_call!`, and the
//! overridable functions of the unit (`0086ba60`, `0086bae0`, `0086c600`, `0086e650`,
//! `0086ff70`) are called with `e.call`.
//!
//! **Threads and floats.** The unit runs on the main thread, and the message-box wrapper and the
//! shader timer can be reached from the game's other threads too, so the family says
//! [`Threads::Both`]. The only float maths (the shader timer's products and quotient, and the
//! idle update's accumulated seconds) is done in `f64` locals and rounded once where the exe
//! stores a float ([`crate::native::to_float`]); every other float is moved, never computed.

use engine_core::typed::{Family, FamilyId, Threads};
use engine_core::AbiFn;

pub mod main_p2;
pub mod misc_018;
pub mod unit;

/// This family's bit: what each `typed_call!` of it names.
// Fork: 56 in slaterain/nv-rs#1501; the fork's 56 is slaterain/nv-rs#1517's (55-58 there),
// so #1501's four families take 64-67, numbers upstream's 64-bit flag word cannot give out.
pub const FAMILY: FamilyId = FamilyId::new(65);

/// `NV_TYPED=main:off` turns it off. On by default, proved by its differential tests and review.
pub static MAIN: Family = Family {
    name: "main",
    id: FAMILY,
    past_gate: true,
    threads: Threads::Both,
    stage2: false,
    // Fork: without the functions kept on the fork's translations.
    funcs: || crate::kept::registered(funcs()),
};

/// The family's functions, by exe address.
fn funcs() -> Vec<(u32, AbiFn)> {
    let mut funcs = unit::funcs();
    funcs.extend(main_p2::funcs());
    funcs.extend(misc_018::funcs());
    funcs.retain(|(addr, _)| !FORK_FAMILIES_HOLD.contains(addr));
    funcs
}

/// Fork: members of the fork's own families (ids 200 and up) that slaterain/nv-rs#1501 types here
/// too. An address has one implementation, so these stay with the fork's families: the scene and
/// interface draw flags (`s680707dea67c970e`), the stub that ignores both words (`f0086a830`) and
/// the limit word (`s36e3734a7b8ae1e9`).
const FORK_FAMILIES_HOLD: [u32; 4] = [0x0087_05c0, 0x0087_09f0, 0x0086_a830, 0x0087_81f0];
