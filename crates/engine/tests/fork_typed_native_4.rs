//! Fork-only: the test files slaterain/nv-rs#1501 adds, run in the job "typed native code from the sync to 0b057a66, part 2"
//! (.fork/components.toml), as one test binary, each file a module, as fork_typed_native_3 does for #1517's. The files
//! are upstream's. Test names gain the file as prefix.
#![allow(clippy::duplicate_mod)]
#[path = "typed_ai_playercharacter_p3.rs"]
mod typed_ai_playercharacter_p3;
#[path = "typed_ai_playercharacter_p4.rs"]
mod typed_ai_playercharacter_p4;
#[path = "typed_ai_projectile.rs"]
mod typed_ai_projectile;
#[path = "typed_audio.rs"]
mod typed_audio;
#[path = "typed_audio_bsaudio.rs"]
mod typed_audio_bsaudio;
#[path = "typed_audio_bsaudiomanager.rs"]
mod typed_audio_bsaudiomanager;
#[path = "typed_audio_radio.rs"]
mod typed_audio_radio;
#[path = "typed_cell_lands.rs"]
mod typed_cell_lands;
#[path = "typed_cell_tes.rs"]
mod typed_cell_tes;
#[path = "typed_cell_tes_p2.rs"]
mod typed_cell_tes_p2;
#[path = "typed_env.rs"]
mod typed_env;
#[path = "typed_forms_actorvalue.rs"]
mod typed_forms_actorvalue;
#[path = "typed_forms_fallout_shared_002.rs"]
mod typed_forms_fallout_shared_002;
#[path = "typed_forms_shared.rs"]
mod typed_forms_shared;
#[path = "typed_garbage.rs"]
mod typed_garbage;
#[path = "typed_havok_005_char_controller_shape.rs"]
mod typed_havok_005_char_controller_shape;
#[path = "typed_havok_005_character_listener.rs"]
mod typed_havok_005_character_listener;
#[path = "typed_havok_005_character_proxy.rs"]
mod typed_havok_005_character_proxy;
#[path = "typed_havok_005_collision_box.rs"]
mod typed_havok_005_collision_box;
#[path = "typed_havok_005_collision_filter.rs"]
mod typed_havok_005_collision_filter;
#[path = "typed_havok_005_collision_object.rs"]
mod typed_havok_005_collision_object;
#[path = "typed_havok_005_constraint_chain.rs"]
mod typed_havok_005_constraint_chain;
#[path = "typed_havok_005_constraint_manager.rs"]
mod typed_havok_005_constraint_manager;
#[path = "typed_havok_bhk.rs"]
mod typed_havok_bhk;
#[path = "typed_havok_bshavok.rs"]
mod typed_havok_bshavok;
#[path = "typed_havok_character_controller.rs"]
mod typed_havok_character_controller;
#[path = "typed_havok_convex_shapes.rs"]
mod typed_havok_convex_shapes;
#[path = "typed_interface_blackjack.rs"]
mod typed_interface_blackjack;
#[path = "typed_interface_caravan.rs"]
mod typed_interface_caravan;
#[path = "typed_interface_companion_wheel.rs"]
mod typed_interface_companion_wheel;
#[path = "typed_main.rs"]
mod typed_main;
#[path = "typed_misc_arrays.rs"]
mod typed_misc_arrays;
#[path = "typed_save_buffers.rs"]
mod typed_save_buffers;
#[path = "typed_save_game.rs"]
mod typed_save_game;
#[path = "typed_save_manager.rs"]
mod typed_save_manager;
#[path = "typed_save_misc.rs"]
mod typed_save_misc;
#[path = "typed_save_misc2.rs"]
mod typed_save_misc2;
#[path = "typed_save_structs.rs"]
mod typed_save_structs;
#[path = "typed_scripts_commands.rs"]
mod typed_scripts_commands;
#[path = "typed_scripts_conditions.rs"]
mod typed_scripts_conditions;
#[path = "typed_scripts_conditions_p2.rs"]
mod typed_scripts_conditions_p2;
#[path = "typed_scripts_conditions_p2b.rs"]
mod typed_scripts_conditions_p2b;
#[path = "typed_scripts_conditions_p2c.rs"]
mod typed_scripts_conditions_p2c;
#[path = "typed_scripts_quest.rs"]
mod typed_scripts_quest;
#[path = "typed_scripts_tesscript.rs"]
mod typed_scripts_tesscript;
#[path = "typed_scripts_tesscriptcompiler.rs"]
mod typed_scripts_tesscriptcompiler;
#[path = "typed_scripts_water.rs"]
mod typed_scripts_water;
#[path = "typed_task_queue.rs"]
mod typed_task_queue;
