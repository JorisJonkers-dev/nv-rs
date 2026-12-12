//! Fork-only: the typed test files of the job "typed native code from the sync to 0b057a66, part 1" (.fork/components.toml) as one test binary, each file a
//! module. One binary compiles and links once and runs all its tests in one pool, where a binary per file linked the
//! engine once per file and ran the files one after another. The files are upstream's, unchanged; a file that names
//! `crate::` stays a binary of its own (its `crate` is its own file). Test names gain the file as prefix.
// The files share fixture files (speedtree/, rtti/), each loading its own copy as a module, as its binary did.
#![allow(clippy::duplicate_mod)]
#[path = "typed_archives_file_queries.rs"]
mod typed_archives_file_queries;
#[path = "typed_archives_registry.rs"]
mod typed_archives_registry;
#[path = "typed_crt_lowio.rs"]
mod typed_crt_lowio;
#[path = "typed_crt_nisystem.rs"]
mod typed_crt_nisystem;
#[path = "typed_crt_platform.rs"]
mod typed_crt_platform;
#[path = "typed_facegen_animation.rs"]
mod typed_facegen_animation;
#[path = "typed_facegen_controls.rs"]
mod typed_facegen_controls;
#[path = "typed_facegen_keyframe.rs"]
mod typed_facegen_keyframe;
#[path = "typed_facegen_mesh_vectors.rs"]
mod typed_facegen_mesh_vectors;
#[path = "typed_facegen_model_files.rs"]
mod typed_facegen_model_files;
#[path = "typed_facegen_ninode.rs"]
mod typed_facegen_ninode;
#[path = "typed_facegen_streambuf.rs"]
mod typed_facegen_streambuf;
#[path = "typed_facegen_text.rs"]
mod typed_facegen_text;
#[path = "typed_facegen_vectors.rs"]
mod typed_facegen_vectors;
#[path = "typed_forms_unplaced_members.rs"]
mod typed_forms_unplaced_members;
#[path = "typed_game_update_tes_helpers.rs"]
mod typed_game_update_tes_helpers;
#[path = "typed_game_update_tes_settings.rs"]
mod typed_game_update_tes_settings;
#[path = "typed_scene_containers.rs"]
mod typed_scene_containers;
#[path = "typed_scene_string_maps.rs"]
mod typed_scene_string_maps;
#[path = "typed_speedtree_00b23f10.rs"]
mod typed_speedtree_00b23f10;
#[path = "typed_speedtree_parts1.rs"]
mod typed_speedtree_parts1;
#[path = "typed_speedtree_parts2.rs"]
mod typed_speedtree_parts2;
#[path = "typed_speedtree_rt1.rs"]
mod typed_speedtree_rt1;
