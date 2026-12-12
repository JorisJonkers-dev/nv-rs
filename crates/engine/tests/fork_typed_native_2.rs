//! Fork-only: the typed test files of the job "typed native code from the sync to 0b057a66, part 2" (.fork/components.toml) as one test binary, each file a
//! module. One binary compiles and links once and runs all its tests in one pool, where a binary per file linked the
//! engine once per file and ran the files one after another. The files are upstream's, unchanged; a file that names
//! `crate::` stays a binary of its own (its `crate` is its own file). Test names gain the file as prefix.
// The files share fixture files (speedtree/, rtti/), each loading its own copy as a module, as its binary did.
#![allow(clippy::duplicate_mod)]
#[path = "typed_ai_steps.rs"]
mod typed_ai_steps;
#[path = "typed_anim_group.rs"]
mod typed_anim_group;
#[path = "typed_archives_files.rs"]
mod typed_archives_files;
#[path = "typed_archives_find.rs"]
mod typed_archives_find;
#[path = "typed_archives_finder.rs"]
mod typed_archives_finder;
#[path = "typed_archives_opening.rs"]
mod typed_archives_opening;
#[path = "typed_archives_search_paths.rs"]
mod typed_archives_search_paths;
#[path = "typed_archives_tasklets.rs"]
mod typed_archives_tasklets;
#[path = "typed_crt_locale.rs"]
mod typed_crt_locale;
#[path = "typed_crt_output.rs"]
mod typed_crt_output;
#[path = "typed_crt_stream.rs"]
mod typed_crt_stream;
#[path = "typed_crt_threads.rs"]
mod typed_crt_threads;
#[path = "typed_facegen_files.rs"]
mod typed_facegen_files;
#[path = "typed_facegen_image.rs"]
mod typed_facegen_image;
#[path = "typed_facegen_iostream.rs"]
mod typed_facegen_iostream;
#[path = "typed_facegen_manager.rs"]
mod typed_facegen_manager;
#[path = "typed_facegen_model.rs"]
mod typed_facegen_model;
#[path = "typed_facegen_morph.rs"]
mod typed_facegen_morph;
#[path = "typed_facegen_record_vectors.rs"]
mod typed_facegen_record_vectors;
#[path = "typed_speedtree_00b1ff50.rs"]
mod typed_speedtree_00b1ff50;
#[path = "typed_speedtree_frond.rs"]
mod typed_speedtree_frond;
#[path = "typed_speedtree_rt2.rs"]
mod typed_speedtree_rt2;
#[path = "typed_speedtree_treeengine.rs"]
mod typed_speedtree_treeengine;
