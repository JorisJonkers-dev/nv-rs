//! Fork-only: the typed test files of the job "typed runtime: process, cells, HUD, facegen and save" (.fork/components.toml) as one test binary, each file a
//! module. One binary compiles and links once and runs all its tests in one pool, where a binary per file linked the
//! engine once per file and ran the files one after another. The files are upstream's, unchanged; a file that names
//! `crate::` stays a binary of its own (its `crate` is its own file), and so does typed_lockfree, which runs one of its
//! tests again in a child process by its exact name, and the files the coverage catalogue tags (.fork/catalogue/covers.d):
//! tally reads their results by file and test name from the test log. Test names gain the file as prefix.
// The files share fixture files (speedtree/, rtti/), each loading its own copy as a module, as its binary did.
#![allow(clippy::duplicate_mod)]
#[path = "typed_after_draw.rs"]
mod typed_after_draw;
#[path = "typed_facegen.rs"]
mod typed_facegen;
#[path = "typed_facegen_pass.rs"]
mod typed_facegen_pass;
#[path = "typed_facegen_sizes.rs"]
mod typed_facegen_sizes;
#[path = "typed_hud.rs"]
mod typed_hud;
#[path = "typed_hud_idle.rs"]
mod typed_hud_idle;
#[path = "typed_leaves.rs"]
mod typed_leaves;
#[path = "typed_process.rs"]
mod typed_process;
#[path = "typed_save.rs"]
mod typed_save;
#[path = "typed_script_lines.rs"]
mod typed_script_lines;
#[path = "typed_script_params.rs"]
mod typed_script_params;
#[path = "typed_script_run.rs"]
mod typed_script_run;
#[path = "typed_scripts.rs"]
mod typed_scripts;
