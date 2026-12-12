//! Fork-only: the test files slaterain/nv-rs#1517 adds, run in the job "typed native code from the sync to 0b057a66,
//! part 2" (.fork/components.toml), as one test binary, each file a module. One binary compiles and links once and runs
//! all its tests in one pool, where a binary per file linked the engine once per file and ran the files one after
//! another. The files are upstream's; a file that names `crate::` or has modules of its own stays a binary of its own.
//! Test names gain the file as prefix.
#![allow(clippy::duplicate_mod)]
#[path = "typed_ai_36f0.rs"]
mod typed_ai_36f0;
#[path = "typed_ai_88e0.rs"]
mod typed_ai_88e0;
#[path = "typed_ai_beam.rs"]
mod typed_ai_beam;
#[path = "typed_ai_contact.rs"]
mod typed_ai_contact;
#[path = "typed_ai_missile.rs"]
mod typed_ai_missile;
#[path = "typed_ai_procedures.rs"]
mod typed_ai_procedures;
#[path = "typed_ai_projectile_class.rs"]
mod typed_ai_projectile_class;
#[path = "typed_ai_projectiles.rs"]
mod typed_ai_projectiles;
#[path = "typed_ai_runs.rs"]
mod typed_ai_runs;
#[path = "typed_anim_bip_only.rs"]
mod typed_anim_bip_only;
#[path = "typed_anim_group_sequence.rs"]
mod typed_anim_group_sequence;
#[path = "typed_anim_note_receiver.rs"]
mod typed_anim_note_receiver;
#[path = "typed_dispatch_decal_node.rs"]
mod typed_dispatch_decal_node;
#[path = "typed_dispatch_loaded_refs.rs"]
mod typed_dispatch_loaded_refs;
#[path = "typed_door_lock.rs"]
mod typed_door_lock;
#[path = "typed_extra_data.rs"]
mod typed_extra_data;
#[path = "typed_forms_batch005.rs"]
mod typed_forms_batch005;
#[path = "typed_forms_run_005e.rs"]
mod typed_forms_run_005e;
#[path = "typed_misc.rs"]
mod typed_misc;
#[path = "typed_play_sounds.rs"]
mod typed_play_sounds;
#[path = "typed_scene_bsninode.rs"]
mod typed_scene_bsninode;
#[path = "typed_sky.rs"]
mod typed_sky;
