//! Fork-owned: the fork's own rows of [`FIXES`](crate::fixes::FIXES) (each a [`Fix`] and its install), kept
//! out of upstream's `fixes.rs` so the two never meet in one place (docs/fork/DIVERGENCE.md, "Fork
//! rows of upstream tables"). `fixes.rs` takes them through one line (`pub use
//! fork_fixes::rows::*`), so they keep their paths (`crate::fixes::VATS_LAG`); `fork_fixes::PLACED`
//! puts each in the list. A row upstream takes over leaves this file: the copy in `fixes.rs` then
//! clashes with this one at compile time.

use crate::fixes::Fix;
use engine::prelude::*;

/// Scripts after the AI tasks: with real threads the main loop body (`0086e650`) kicks the two AI
/// linear task threads (`008c78c0` at `0086ec87`), renders, and runs every object and quest script
/// (`008705d0` -> `0086f670` -> `00455490`) before it waits for the threads (`008c7990` at
/// `0086ee4e`). On Windows their few milliseconds are done long before main's scripts; here they
/// overlap them, and the second thread's physics step (`008c7f50` -> `00453550` ->
/// `hkpWorld::stepDeltaTime`) and a script moving a node (360 Movement's `SetNifBlockRotation`:
/// `00c65b00` -> `bhkRigidBody::SetPosRot` `00c8d1d0` -> `00ca8700`) change the Havok world's
/// critical-operation count (`hkpWorld` +0x94) at once without a lock. A lost update leaves the
/// count held by nobody, and the world's pending operations then queue themselves again for good:
/// the guest stack fills in `00cf7c10`, or `00cb5570`'s merges loop forever. With the row,
/// `008705d0` waits before `0086f670` until each worker kicked this frame has released its done
/// semaphore, without taking it, so `008c7990` goes on as before
/// (`engine::units::fallout_misc::main_p2::fn_008705d0_scripts_after_ai_tasks`): the order the
/// game relies on. A frame that kicked none does not wait (`011dfa19` clear), and with stepped
/// threads, where the workers take turns, nothing changes. Between the kick and the scripts no
/// worker waits for main: the workers wait only on each other's stage events (`008c7a70`) and on
/// the semaphore at `011dfafc`, which main releases at the end of its drawing (`008c80e0(0)` in
/// `0086ff70`, before `008705d0`), and main holds no lock at the wait. Only the frame's object
/// and quest scripts wait: mod code main runs earlier in the frame, after the kick (JohnnyGuitar
/// NVSE's render events, `e.site(0x0087_0244)` in `0086ff70`), still runs beside the workers.
/// Vanilla runs the scripts while the workers run.
pub const SCRIPTS_AFTER_AI_TASKS: Fix = Fix {
    name: "scripts after the AI tasks",
    env: "NV_SCRIPTS_AFTER_AI_TASKS",
    addresses: &[0x0087_05d0],
    summary: "the frame's object and quest scripts wait for the AI threads' work of the frame, as they come after it on the original's hardware, so such a script moving an object can no longer meet the physics step and freeze or stop the game",
    install: install_scripts_after_ai_tasks,
};

fn install_scripts_after_ai_tasks(e: &mut Engine) {
    use engine::units::fallout_misc::main_p2::fn_008705d0_scripts_after_ai_tasks;
    let (at, f) = engine::entry!(0x0087_05d0, fn_008705d0_scripts_after_ai_tasks(Ptr));
    e.register(at, f);
}

/// V.A.T.S. shows a target's chances once the camera has turned to it: the menu's scan
/// (`007f3e00`) gave the parts it has not measured the average of the measured ones only after a
/// fixed 2000 ms (`007f4058`); with the row also once the camera's heading is reached
/// (`bHeadingReached`), as lStewieAl's VATS Lag Fix does, and a part has been measured (the
/// plugin's average would be 0/0 before). Vanilla keeps the wait.
pub const VATS_LAG: Fix = Fix {
    name: "V.A.T.S. waits only for the camera",
    env: "NV_VATS_LAG",
    addresses: &[0x007f_3e00],
    summary: "V.A.T.S. shows a target's chances as soon as the camera reaches it, not after a fixed 2 seconds",
    install: install_vats_lag,
};

fn install_vats_lag(e: &mut Engine) {
    use engine::units::fallout_interface::vatsmenu::{fn_007f3e00_heading_ends_wait, VatsMenu};
    let (at, f) = engine::entry!(
        0x007f_3e00,
        fn_007f3e00_heading_ends_wait(Ptr<VatsMenu>) -> bool
    );
    e.register(at, f);
}

/// An `ActorCause` (made for each projectile and explosion an actor causes) copied the actor's
/// whole detection list, and every saved cause wrote it, one record per actor detected: with the
/// row the constructor (`0066e010`) copies nothing and the load (`0066e440`) reads the records
/// and keeps none, as lStewieAl's ActorCause Save Bloat Fix does. Nothing reads the list but the
/// cause's own functions. Vanilla copies, saves and loads it.
pub const ACTOR_CAUSE_WITNESSES: Fix = Fix {
    name: "causes keep no witness lists",
    env: "NV_ACTOR_CAUSE",
    addresses: &[0x0066_e010, 0x0066_e440],
    summary: "projectiles and explosions no longer copy their actor's detection list, which every save wrote out (save bloat)",
    install: install_actor_cause_witnesses,
};

fn install_actor_cause_witnesses(e: &mut Engine) {
    use engine::units::fallout_shared::actorcause::{
        actor_cause_load_game_without_witnesses, ActorCause,
    };
    use engine::units::fallout_shared::run_0066e010::fn_0066e010_without_witnesses;
    let (at, f) = engine::entry!(0x0066_e010, fn_0066e010_without_witnesses(Ptr, u32) -> Ptr);
    e.register(at, f);
    let (at, f) = engine::entry!(
        0x0066_e440,
        actor_cause_load_game_without_witnesses(Ptr<ActorCause>, u32)
    );
    e.register(at, f);
}

/// The radio's two music bugs, from Psycho: a channel's duration cleared when a file opens on it
/// (`008300c0`) and written by the music thread (`00830b30`) only while the channel is still its
/// file's, so a station never takes the length of the song that channel played before (its
/// thread, still fading out, wrote it back once more); and the music thread's sync (the loop at
/// `00831790`) bounded, so a length of 0 no longer spins the thread for good. Vanilla keeps both.
pub const RADIO_LENGTHS: Fix = Fix {
    name: "radio song lengths",
    env: "NV_RADIO_LENGTHS",
    addresses: &[0x0083_00c0, 0x0083_0b30],
    summary: "a radio song never takes the length of the song before last, and a song with no length no longer hangs the music thread",
    install: install_radio_lengths,
};

fn install_radio_lengths(e: &mut Engine) {
    use engine::units::fallout_audio::falloutaudiomedia::{
        fallout_audio_media_thread_proc_radio_row, fn_008300c0_clearing_duration,
    };
    let (at, f) = engine::entry!(
        0x0083_00c0,
        fn_008300c0_clearing_duration(i32, Ptr, u32, u8, u8, f32, u32)
    );
    e.register(at, f);
    let (at, f) = engine::entry!(
        0x0083_0b30,
        fallout_audio_media_thread_proc_radio_row(Ptr) -> u32
    );
    e.register(at, f);
}

/// Loading a save could hang three game threads on each other for good (#1474): main, loading a
/// character's face (`BipedAnim::LoadFaceGenModel`, `004ae790`), holds the biped part lock
/// (`011c5cf0`) while it asks the FaceGen manager (`00651b50`), which takes the face-gen lock
/// (`011d5a9c`, in `00652140`); an IO thread building a head (`QueuedHead::Run`, `0043ecb0`) holds
/// the face-gen lock and looks a model up under the model loader's map lock
/// (`ModelLoader::LoadFile`); a thread in `RemoveAllParts` (`004aae70`, the background clone
/// thread's character animation) holds the map lock and waits for the part lock: part, face-gen,
/// map, part. With the row `004ae790` leaves the part lock once the `Meshes\<model path>` name is
/// built, before the FaceGen manager is asked
/// (`engine::units::fallout_shared::bipedanim::biped_anim_load_face_gen_model_leaving_the_part_lock_early`):
/// nothing then waits for anything while holding the part lock, so no cycle runs through it.
/// `RemoveAllParts` keeps the exe's map-then-part order: the garbage collector holds the map lock
/// (tried, `00868250`) while it destroys bipeds through `RemoveAllParts`
/// (`GarbageCollector::Update` `00868850` every frame on main, `Add` `00868560`, `ClearAll`
/// `00868d70`), so taking the part lock first there would hang it against the collector.
///
/// The part lock also kept two biped face loads (main's and a `QueuedHelmet::Run`'s) of the same
/// `.egm` from building at once: `00651b50` looks the key up and puts the built model in under
/// separate holds of the face-gen lock, and the second insert would replace the first's entry and
/// let go of the model the first caller was answered. So the row also registers
/// `engine::units::fallout_shared_facegen::bsfacegenmanager::fn_00651b50_rechecking_before_insert`,
/// which looks the key up again under the face-gen lock before it inserts and answers the entry
/// already there, if any; it holds that lock across the look-up and the insert only (which take it
/// anyway), never across the build, and adds no lock order. It also makes a missing model map (the
/// manager's +0x1194, null until the first face load) under that lock and hands it over only once
/// it is set up, so two first loads at once make one map rather than each storing its own and
/// dropping the other's entries. Vanilla asks the FaceGen manager under
/// the part lock and inserts without looking again.
pub const PART_LOCK_BEFORE_FACE_GEN: Fix = Fix {
    name: "part lock left before face-gen loads",
    env: "NV_PART_LOCK_FACE_GEN",
    addresses: &[0x004a_e790, 0x0065_1b50],
    summary: "a character's face is loaded without the biped part lock held, so a load can no longer hang three game threads on each other",
    install: install_part_lock_before_face_gen,
};

fn install_part_lock_before_face_gen(e: &mut Engine) {
    use engine::units::fallout_shared::bipedanim::{
        biped_anim_load_face_gen_model_leaving_the_part_lock_early, BipedAnim,
    };
    use engine::units::fallout_shared_facegen::bsfacegenmanager::fn_00651b50_rechecking_before_insert;
    let (at, f) = engine::entry!(
        0x004a_e790,
        biped_anim_load_face_gen_model_leaving_the_part_lock_early(Ptr<BipedAnim>, u32) -> Ptr
    );
    e.register(at, f);
    let (at, f) = engine::entry!(
        0x0065_1b50,
        fn_00651b50_rechecking_before_insert(u32, u32, u32, u32, u8, u32, u8) -> u32
    );
    e.register(at, f);
}

pub const STEWIE: Fix = Fix {
    name: "lStewieAl's Tweaks built in",
    env: "NV_STEWIE",
    addresses: &[],
    summary: "lStewieAl's Tweaks built in: its engine fixes (crash fixes first), each with its own off key in [nv-rs Stewie], with VNV's settings unless the player's nvse_stewie_tweaks.ini says otherwise",
    install: install_stewie,
};

fn install_stewie(e: &mut Engine) {
    stewie::set_on(e, true);
}

/// The Mod Configuration Menu's NVSE plugin built in (`crates/mcm`: MCM.dll 1.5, "MCM Extensions"):
/// its nine commands at `0x21C0` up, which MCM's scripts and the menus of the mods that use it call
/// (`GetMCMFloat`, `SetMCMFloat`, `GetModINI`, ...). On in `fixes` (with JIP, which MCM's mods need),
/// off in vanilla. The row sets a flag; `mcm::install` (after JIP, before
/// UIO, in `install_rows_and_extenders`) registers the commands.
pub const MCM: Fix = Fix {
    name: "The Mod Configuration Menu's plugin built in",
    env: "NV_MCM",
    addresses: &[],
    summary: "The Mod Configuration Menu's NVSE plugin (MCM.dll) built in: its script commands, which MCM's menu needs to show",
    install: install_mcm,
};

fn install_mcm(e: &mut Engine) {
    mcm::set_on(e, true);
}

/// kNVSE answers "installed" (off in every preset, [`OFF_IN_EVERY_PRESET`](crate::fixes::OFF_IN_EVERY_PRESET), until its commands are
/// checked in the game, nv-rs#1329): its script commands in the table at its opcodes, its seams in
/// the animation code, its place in xNVSE's list of plugins (`crates/knvse`). The row sets a flag
/// `knvse::install` reads. Off, nothing of kNVSE is registered and a player's `kNVSE.dll` is handed
/// to the plugin loader as a plugin with no built-in counterpart (`fork_plugins`, nv-rs#1336).
pub const KNVSE_INSTALLED: Fix = Fix {
    name: "kNVSE built in (for testing)",
    env: "NV_KNVSE_INSTALLED",
    addresses: &[],
    summary: "for testing, off in every preset: kNVSE answers \"installed\" to mods, with the animation commands built so far and its animation overrides; off, a kNVSE.dll in Data\\NVSE\\Plugins is left to the plugin loader",
    install: install_knvse_installed,
};

fn install_knvse_installed(e: &mut Engine) {
    knvse::set_answers_installed(e, true);
}
