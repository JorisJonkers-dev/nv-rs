//! Fork-only: the engine crate's own test files of the job "typed Havok and the engine's own tests" (.fork/components.toml)
//! as one test binary, each file a module (as the typed jobs' crates/engine/tests/fork_typed_<job>.rs). One binary links
//! the engine once, where a binary per file linked it once per file. The files are unchanged. Stay binaries of their own:
//! par_render, par_bones, par_manager and par_tasks (real game threads in the process), diff_reference_peer (its
//! binary is named by the private integrity record), capture_run_mode (`capture::set_mode` is process-wide) and
//! jip_call_arity (its tests replace the process's panic hook while they probe). Test names gain the file as prefix;
//! scripts/fork/private_run.py runs the gated ones by that prefix.
// The files may share fixture files, each loading its own copy as a module, as its binary did.
#![allow(clippy::duplicate_mod)]
#[path = "backend_gap_diff.rs"]
mod backend_gap_diff;
#[path = "havok_bodies.rs"]
mod havok_bodies;
#[path = "jg_editor_ids_compile.rs"]
mod jg_editor_ids_compile;
#[path = "menu_mouse_move.rs"]
mod menu_mouse_move;
#[path = "menu_tiles.rs"]
mod menu_tiles;
#[path = "node_pool_publication.rs"]
mod node_pool_publication;
#[path = "real_scda.rs"]
mod real_scda;
#[path = "recursive_lock_publication.rs"]
mod recursive_lock_publication;
#[path = "save_changes_map.rs"]
mod save_changes_map;
#[path = "save_maps.rs"]
mod save_maps;
#[path = "scrap_heap_publication.rs"]
mod scrap_heap_publication;
#[path = "stewie_fixes.rs"]
mod stewie_fixes;
#[path = "xnvse_inline_arguments.rs"]
mod xnvse_inline_arguments;
#[path = "xnvse_line_reader.rs"]
mod xnvse_line_reader;
