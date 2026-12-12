//! Fork-only: the typed test files of the job "typed draw, render, scene queries, game update and setup" (.fork/components.toml) as one test binary, each file a
//! module. One binary compiles and links once and runs all its tests in one pool, where a binary per file linked the
//! engine once per file and ran the files one after another. The files are upstream's, unchanged; a file that names
//! `crate::` stays a binary of its own (its `crate` is its own file). Test names gain the file as prefix.
// The files share fixture files (speedtree/, rtti/), each loading its own copy as a module, as its binary did.
#![allow(clippy::duplicate_mod)]
#[path = "typed_collision.rs"]
mod typed_collision;
#[path = "typed_dispatch.rs"]
mod typed_dispatch;
#[path = "typed_draw.rs"]
mod typed_draw;
#[path = "typed_fade.rs"]
mod typed_fade;
#[path = "typed_game_update.rs"]
mod typed_game_update;
#[path = "typed_render.rs"]
mod typed_render;
#[path = "typed_speedtree.rs"]
mod typed_speedtree;
#[path = "typed_speedtree_runs.rs"]
mod typed_speedtree_runs;
#[path = "typed_speedtree_spline.rs"]
mod typed_speedtree_spline;
