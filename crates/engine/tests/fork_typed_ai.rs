//! Fork-only (trial #1359): the typed test files of the job "typed AI processes and forms" (.fork/components.toml) as one test binary, each file a
//! module. One binary compiles and links once and runs all its tests in one pool, where a binary per file linked the
//! engine once per file and ran the files one after another. The files are upstream's, unchanged; a file that names
//! `crate::` stays a binary of its own (its `crate` is its own file). Test names gain the file as prefix.
// The files share fixture files (speedtree/, rtti/), each loading its own copy as a module, as its binary did.
#![allow(clippy::duplicate_mod)]
#[path = "typed_004a4020.rs"]
mod typed_004a4020;
#[path = "typed_0086a830.rs"]
mod typed_0086a830;
#[path = "typed_ai_actor_frame.rs"]
mod typed_ai_actor_frame;
#[path = "typed_ai_low_process.rs"]
mod typed_ai_low_process;
#[path = "typed_ai_middle_low_process.rs"]
mod typed_ai_middle_low_process;
#[path = "typed_ai_move.rs"]
mod typed_ai_move;
#[path = "typed_ai_movement.rs"]
mod typed_ai_movement;
#[path = "typed_ai_process.rs"]
mod typed_ai_process;
#[path = "typed_ai_process_lists.rs"]
mod typed_ai_process_lists;
#[path = "typed_ai_step.rs"]
mod typed_ai_step;
#[path = "typed_ai_update.rs"]
mod typed_ai_update;
#[path = "typed_extra_nodes.rs"]
mod typed_extra_nodes;
#[path = "typed_form_array.rs"]
mod typed_form_array;
#[path = "typed_form_map.rs"]
mod typed_form_map;
#[path = "typed_forms.rs"]
mod typed_forms;
#[path = "typed_nimain_data.rs"]
mod typed_nimain_data;
#[path = "typed_nipsys_objects.rs"]
mod typed_nipsys_objects;
#[path = "typed_process_fields.rs"]
mod typed_process_fields;
#[path = "typed_s36e3734a7b8ae1e9.rs"]
mod typed_s36e3734a7b8ae1e9;
#[path = "typed_s680707dea67c970e.rs"]
mod typed_s680707dea67c970e;
