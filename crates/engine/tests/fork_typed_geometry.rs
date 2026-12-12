//! Fork-only: the typed test files of the job "typed geometry, animation and the CRT" (.fork/components.toml) as one test binary, each file a
//! module. One binary compiles and links once and runs all its tests in one pool, where a binary per file linked the
//! engine once per file and ran the files one after another. The files are upstream's, unchanged; a file that names
//! `crate::` stays a binary of its own (its `crate` is its own file). Test names gain the file as prefix.
// The files share fixture files (speedtree/, rtti/), each loading its own copy as a module, as its binary did.
#![allow(clippy::duplicate_mod)]
#[path = "typed_anim_accum.rs"]
mod typed_anim_accum;
#[path = "typed_anim_keys.rs"]
mod typed_anim_keys;
#[path = "typed_anim_values.rs"]
mod typed_anim_values;
#[path = "typed_animation.rs"]
mod typed_animation;
#[path = "typed_crt.rs"]
mod typed_crt;
#[path = "typed_navmesh_edges.rs"]
mod typed_navmesh_edges;
