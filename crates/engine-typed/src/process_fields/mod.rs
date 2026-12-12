// SPDX-License-Identifier: GPL-3.0-only
//! The `process_fields` family (`NV_TYPED=process_fields`): the actor process classes
//! (`BaseProcess` > `LowProcess` > `MiddleLowProcess` > `MiddleHighProcess` > `HighProcess`, Xbox
//! PDB) from the Xbox PDB source unit `highprocess` and the AI task manager's tasklet data classes
//! from the unit `aitaskmanager`, translated in `engine-fallout-ai`'s `highprocess.rs` and
//! `aitaskmanager.rs`.
//!
//! - [`high_process`]: the one-field accessors, the flag byte of `LowProcess`, the combat timer,
//!   the run-once package, the detection state and event save, load and resolve, and the actor
//!   pathing queue's try-lock.
//! - [`constructor`]: `HighProcess`'s constructor.
//! - [`ai_task_manager`]: the tasklet data constructors and destructors, and the count, end and mob
//!   messages around one AI pass.
//! - [`task_queue`]: one tasklet's message loop, the task ring, the worker threads, and the message
//!   queue with its pool.
//!
//! **Native.** The exe's order of work. A float field goes through the x87 as the exe moves it
//! (`fld`, then `fstp` or the return in ST0), so a signalling NaN comes out quiet; a field the exe
//! copies as a whole word (the radiation deltas, the iron sights byte with the byte after it) is
//! copied as a word. Calls to typed functions go through `typed_call!`; the save buffer, the
//! message queue and the other untyped callees stay `e.call`.
//!
//! **Extenders.** No extender hooks or patches these addresses (`engine-core/data/overridable.tsv`).
//!
//! **Which thread.** Main and the AI threads run these: [`Threads::Both`].
//!
//! The family is off by default: the fork types these functions ahead of upstream (the native
//! batches `ai-036` and `ai-015`), and a fork family stays off until its gate, so
//! `NV_TYPED=process_fields` turns it on.

use engine_core::ptr::Ptr;
use engine_core::typed::{Family, FamilyId, Threads};
use engine_core::{entry, AbiFn};

pub mod ai_task_manager;
pub mod constructor;
pub mod high_process;
pub mod task_queue;

/// This family's bit: what each `typed_call!` of it names. Id 200, the first of the fork's
/// numbers (`engine_core::typed::FORK_FAMILIES_FROM`), which upstream's families never take.
pub const FAMILY: FamilyId = FamilyId::new(200);

/// `NV_TYPED=process_fields`.
pub static PROCESS_FIELDS: Family = Family {
    name: "process_fields",
    id: FAMILY,
    past_gate: false,
    threads: Threads::Both,
    stage2: false,
    funcs,
};

/// The family's functions, by exe address.
#[rustfmt::skip]
fn funcs() -> Vec<(u32, AbiFn)> {
    vec![
        entry!(0x0040_7800, high_process::set_saved_acquire_object(Ptr, Ptr)),
        entry!(0x0050_2c90, high_process::set_package_evaluate_hour(Ptr, i32)),
        entry!(0x0050_5e50, high_process::set_last_idle_played(Ptr, Ptr)),
        entry!(0x0050_75f0, high_process::set_death_time(Ptr, f32)),
        entry!(0x0051_f510, high_process::dialog_target(Ptr) -> Ptr),
        entry!(0x0051_f530, high_process::set_dialog_target(Ptr, Ptr)),
        entry!(0x0051_f550, high_process::head_node(Ptr) -> Ptr),
        entry!(0x0052_1630, high_process::last_hit_data(Ptr) -> Ptr),
        entry!(0x0052_1650, high_process::set_iron_sights_word(Ptr, u32)),
        entry!(0x0052_1670, high_process::set_movement_animations(Ptr, u32)),
        entry!(0x0052_1690, high_process::set_items_to_equip_or_unequip(Ptr, Ptr)),
        entry!(0x0052_16b0, high_process::set_radiation_delta(Ptr, u32)),
        entry!(0x0052_16d0, high_process::set_radiation_magic_delta(Ptr, u32)),
        entry!(0x0052_16f0, high_process::set_radiation_water_delta(Ptr, u32)),
        entry!(0x0052_1710, high_process::set_head_anims(Ptr, Ptr)),
        entry!(0x0052_24a0, high_process::face_node(Ptr) -> Ptr),
        entry!(0x005a_29b0, high_process::last_idle_played(Ptr) -> Ptr),
        entry!(0x005a_8060, high_process::set_number_of_items_activated(Ptr, i32)),
        entry!(0x005c_8a30, high_process::set_bs_bound(Ptr, Ptr)),
        entry!(0x005f_7590, high_process::current_ammo(Ptr) -> Ptr),
        entry!(0x005f_8bd0, high_process::set_commanding_actor(Ptr, Ptr)),
        entry!(0x005f_9b50, high_process::commanding_actor(Ptr) -> Ptr),
        entry!(0x0062_14b0, high_process::current_process_idle(Ptr) -> Ptr),
        entry!(0x0062_86d0, high_process::number_of_items_activated(Ptr) -> i32),
        entry!(0x0064_5c40, high_process::script_refraction_power(Ptr) -> f32),
        entry!(0x0064_9b80, high_process::is_summoned_creature(Ptr) -> u8),
        entry!(0x0065_46c0, high_process::set_idle_done_once(Ptr, u8)),
        entry!(0x0067_3400, high_process::set_second_generic_location(Ptr, Ptr)),
        entry!(0x007a_c9d0, high_process::set_weapon_enchantment_visuals(Ptr, Ptr)),
        entry!(0x0081_2870, high_process::essential_down_timer(Ptr) -> f32),
        entry!(0x008d_7e60, high_process::has_flag(Ptr, u8) -> bool),
        entry!(0x008d_7de0, high_process::set_current_action_complete(Ptr, u8)),
        entry!(0x008d_7e40, high_process::current_action_complete(Ptr) -> bool),
        entry!(0x008d_7e80, high_process::is_a_follower(Ptr) -> bool),
        entry!(0x008d_7ea0, high_process::set_follower(Ptr, u8)),
        entry!(0x008d_7ec0, high_process::is_aggressor(Ptr) -> bool),
        entry!(0x008d_7f00, high_process::set_essential_down_timer(Ptr, f32)),
        entry!(0x008d_7fc0, high_process::is_target_activated(Ptr) -> bool),
        entry!(0x008d_7fe0, high_process::set_target_activated(Ptr, u8)),
        entry!(0x008d_8000, high_process::is_package_done_once(Ptr) -> bool),
        entry!(0x008d_8020, high_process::set_package_done_once(Ptr, u8)),
        entry!(0x008d_8040, high_process::set_generic_location(Ptr, Ptr)),
        entry!(0x008d_8060, high_process::locked_location(Ptr) -> bool),
        entry!(0x008d_8080, high_process::set_locked_location(Ptr, u8)),
        entry!(0x008d_80a0, high_process::alert(Ptr) -> bool),
        entry!(0x008d_80c0, high_process::set_alert(Ptr, u8)),
        entry!(0x008d_8100, high_process::active_effect_list(Ptr) -> Ptr),
        entry!(0x008d_8120, high_process::current_spell(Ptr) -> Ptr),
        entry!(0x008d_8140, high_process::set_current_spell(Ptr, Ptr)),
        entry!(0x008d_8160, high_process::desired_target(Ptr) -> Ptr),
        entry!(0x008d_8180, high_process::set_desired_target(Ptr, Ptr)),
        entry!(0x008d_81a0, high_process::should_check_magic_node(Ptr) -> u8),
        entry!(0x008d_81c0, high_process::set_should_check_magic_node(Ptr, u8)),
        entry!(0x008d_8200, high_process::is_current_weapon_thrown(Ptr) -> u8),
        entry!(0x008d_8220, high_process::is_current_weapon_grenade(Ptr) -> u8),
        entry!(0x008d_8270, high_process::is_heavy_body_armor_worn(Ptr) -> u8),
        entry!(0x008d_82b0, high_process::is_power_armor_helmet_worn(Ptr) -> u8),
        entry!(0x008d_8330, high_process::aim_looking(Ptr) -> f32),
        entry!(0x008d_8380, high_process::set_shots_to_fire(Ptr, u8)),
        entry!(0x008d_83a0, high_process::shots_to_fire(Ptr) -> u8),
        entry!(0x008d_7dc0, high_process::set_item_being_used(Ptr, Ptr)),
        entry!(0x008d_7f20, high_process::set_combat_delay_timer(Ptr, f32)),
        entry!(0x008d_7f40, high_process::start_combat_timer(Ptr, f32)),
        entry!(0x008d_7f60, high_process::check_combat_delay_timer(Ptr) -> bool),
        entry!(0x008d_7f80, high_process::combat_timer_ran_out(Ptr) -> bool),
        entry!(0x008d_8240, high_process::is_current_weapon_grenade_or_mine(Ptr) -> u8),
        entry!(0x008d_8350, high_process::add_gun_drift(Ptr, f32)),
        entry!(0x008d_8400, high_process::set_run_once_procedure_index(Ptr, u32)),
        entry!(0x008d_8440, high_process::add_to_run_once_procedure_index(Ptr, u32)),
        entry!(0x008d_8460, high_process::run_once_package_instance_data(Ptr) -> Ptr),
        entry!(0x008d_84a0, high_process::set_char_controller(Ptr, Ptr)),
        entry!(0x008d_8500, high_process::set_acquire_object(Ptr, Ptr)),
        entry!(0x008d_8560, high_process::set_knock_state(Ptr, u8)),
        entry!(0x008d_8580, high_process::current_package_spell(Ptr) -> Ptr),
        entry!(0x008d_85a0, high_process::set_current_package_spell(Ptr, Ptr)),
        entry!(0x008d_85c0, high_process::set_last_bound_weapon(Ptr, Ptr)),
        entry!(0x008d_8600, high_process::should_refresh_magic_shader_effects(Ptr) -> u8),
        entry!(0x008d_8620, high_process::set_alpha_mult(Ptr, f32)),
        entry!(0x008d_8640, high_process::set_script_refraction_power(Ptr, f32)),
        entry!(0x008d_8660, high_process::idle_done_once(Ptr) -> u8),
        entry!(0x008d_8680, high_process::clear_face_animation_data(Ptr)),
        entry!(0x008d_86a0, high_process::set_refresh_flare_flags(Ptr)),
        entry!(0x008d_86c0, high_process::pickpocketed(Ptr) -> u8),
        entry!(0x008d_86e0, high_process::set_pickpocketed(Ptr, u8)),
        entry!(0x008d_8700, high_process::set_force_next_update(Ptr, u8)),
        entry!(0x006e_c0d0, high_process::actor_pathing_queue_try_push(Ptr, Ptr) -> bool),
        entry!(0x006e_c390, high_process::actor_pathing_queue_try_pop(Ptr, Ptr) -> bool),
        entry!(0x008d_6fc0, high_process::assign_detection_state(Ptr, Ptr)),
        entry!(0x008d_7070, high_process::save_detection_state(Ptr, Ptr)),
        entry!(0x008d_7140, high_process::load_detection_state(Ptr, Ptr)),
        entry!(0x008d_7220, high_process::resolve_detection_actor(Ptr)),
        entry!(0x008d_7270, high_process::save_detection_event(Ptr, Ptr)),
        entry!(0x008d_72e0, high_process::load_detection_event(Ptr, Ptr)),
        entry!(0x008d_7340, high_process::resolve_detection_event_reference(Ptr)),
        entry!(0x008d_73b0, high_process::save_detection_object(Ptr, Ptr)),
        entry!(0x008d_7420, high_process::load_detection_object(Ptr, Ptr)),
        entry!(0x008d_74a0, high_process::resolve_detection_object_reference(Ptr)),
        entry!(0x008d_7510, constructor::high_process_new(Ptr) -> Ptr),
        entry!(0x008c_8190, ai_task_manager::end_message(Ptr) -> Ptr),
        entry!(0x008c_82e0, ai_task_manager::mobile_object_tasklet_data_new(Ptr, u32) -> Ptr),
        entry!(0x008c_8370, ai_task_manager::mobile_object_tasklet_data_delete(Ptr, u32) -> Ptr),
        entry!(0x008c_83a0, ai_task_manager::drop_tasklet(Ptr)),
        entry!(0x008c_82a0, ai_task_manager::detection_task_data_new(Ptr, u32) -> Ptr),
        entry!(0x008c_8400, ai_task_manager::detection_task_data_delete(Ptr, u32) -> Ptr),
        entry!(0x008c_8430, ai_task_manager::drop_detection_task_data(Ptr)),
        entry!(0x008c_8450, ai_task_manager::detection_task_data_count(Ptr, u32)),
        entry!(0x008c_8490, ai_task_manager::detection_task_data_end(Ptr, u32)),
        entry!(0x008c_84c0, ai_task_manager::detection_task_data_mob(Ptr, Ptr)),
        entry!(0x008c_8830, ai_task_manager::animation_task_data_new(Ptr, u32) -> Ptr),
        entry!(0x008c_8860, ai_task_manager::animation_task_data_delete(Ptr, u32) -> Ptr),
        entry!(0x008c_8890, ai_task_manager::drop_animation_task_data(Ptr)),
        entry!(0x008c_88b0, ai_task_manager::animation_task_data_count(Ptr, u32)),
        entry!(0x008c_88e0, ai_task_manager::animation_task_data_end(Ptr, u32)),
        entry!(0x008c_8910, ai_task_manager::animation_task_data_mob(Ptr, Ptr)),
        entry!(0x008c_89a0, ai_task_manager::actor_update_task_data_new(Ptr, u32) -> Ptr),
        entry!(0x008c_89d0, ai_task_manager::actor_update_task_data_delete(Ptr, u32) -> Ptr),
        entry!(0x008c_8a00, ai_task_manager::drop_actor_update_task_data(Ptr)),
        entry!(0x008c_8a20, ai_task_manager::actor_update_task_data_count(Ptr, u32)),
        entry!(0x008c_8a50, ai_task_manager::actor_update_task_data_end(Ptr, u32)),
        entry!(0x008c_8a70, ai_task_manager::actor_update_task_data_mob(Ptr, Ptr)),
        entry!(0x008c_8ae0, ai_task_manager::package_update_task_data_new(Ptr, u32) -> Ptr),
        entry!(0x008c_8b20, ai_task_manager::package_update_task_data_delete(Ptr, u32) -> Ptr),
        entry!(0x008c_8b50, ai_task_manager::drop_package_update_task_data(Ptr)),
        entry!(0x008c_8b70, ai_task_manager::package_update_task_data_count(Ptr, u32)),
        entry!(0x008c_8bb0, ai_task_manager::set_byte_5f8(Ptr, u8)),
        entry!(0x008c_8be0, ai_task_manager::package_update_task_data_mob(Ptr, Ptr)),
        entry!(0x008c_8ff0, ai_task_manager::package_update_task_data_end(Ptr, u32)),
        entry!(0x008c_9020, ai_task_manager::actors_script_task_data_new(Ptr, u32) -> Ptr),
        entry!(0x008c_9050, ai_task_manager::actors_script_task_data_delete(Ptr, u32) -> Ptr),
        entry!(0x008c_9080, ai_task_manager::drop_actors_script_task_data(Ptr)),
        entry!(0x008c_90a0, ai_task_manager::actors_script_task_data_count(Ptr, u32)),
        entry!(0x008c_90e0, ai_task_manager::actors_script_task_data_end(Ptr, u32)),
        entry!(0x008c_9110, ai_task_manager::actors_script_task_data_mob(Ptr, Ptr)),
        entry!(0x008c_9170, ai_task_manager::movement_task_data_new(Ptr, u32) -> Ptr),
        entry!(0x008c_91a0, ai_task_manager::movement_task_data_delete(Ptr, u32) -> Ptr),
        entry!(0x008c_91d0, ai_task_manager::drop_movement_task_data(Ptr)),
        entry!(0x008c_91f0, ai_task_manager::movement_task_data_count(Ptr, u32)),
        entry!(0x008c_9300, ai_task_manager::movement_task_data_end(Ptr, u32)),
        entry!(0x008c_9220, ai_task_manager::movement_task_data_mob(Ptr, Ptr)),
        entry!(0x008c_9330, task_queue::manager_new(Ptr) -> Ptr),
        entry!(0x008c_9430, task_queue::manager_drop(Ptr)),
        entry!(0x008c_94e0, task_queue::manager_process(Ptr)),
        entry!(0x008c_a070, task_queue::manager_process_parallel(Ptr)),
        entry!(0x008c_81c0, task_queue::dispatch_message(Ptr, Ptr, u32) -> bool),
        entry!(0x008c_8130, task_queue::process(Ptr)),
        entry!(0x008c_8240, task_queue::run_to_completion(Ptr, u32)),
        entry!(0x008c_9a20, task_queue::count_message(Ptr, u32) -> Ptr),
        entry!(0x008c_9a50, task_queue::mob_message(Ptr, u32) -> Ptr),
        entry!(0x008c_9a80, task_queue::enqueue(Ptr, u32)),
        entry!(0x008c_9cf0, task_queue::dequeue(Ptr) -> u32),
        entry!(0x008c_9bd0, task_queue::thread_new(Ptr, u32) -> Ptr),
        entry!(0x008c_9ae0, task_queue::add_thread(Ptr, u32)),
        entry!(0x008c_9c70, task_queue::thread_proc(Ptr) -> u32),
        entry!(0x008c_9d70, task_queue::on_startup(Ptr)),
        entry!(0x008c_9e40, task_queue::on_shutdown(Ptr)),
        entry!(0x008c_9ec0, task_queue::thread_delete(Ptr, u32) -> Ptr),
        entry!(0x008c_9ef0, task_queue::thread_drop(Ptr)),
        entry!(0x008c_9f70, task_queue::release_all(Ptr)),
        entry!(0x008c_9fb0, task_queue::release_start(Ptr)),
        entry!(0x008c_9fd0, task_queue::signal_all(Ptr)),
        entry!(0x008c_a010, task_queue::push_message(Ptr, Ptr)),
        entry!(0x008c_a040, task_queue::push_end_message(Ptr)),
        entry!(0x008c_a2e0, task_queue::release_thread(Ptr, u32)),
        entry!(0x008c_a300, task_queue::finish_parallel(Ptr)),
        entry!(0x008c_a330, task_queue::signal_thread(Ptr, u32)),
        entry!(0x008c_a350, task_queue::pool_drop(Ptr)),
        entry!(0x008c_a3c0, task_queue::pool_base_drop(Ptr)),
        entry!(0x008c_a3e0, task_queue::pool_base_delete(Ptr, u32) -> Ptr),
        entry!(0x008c_a410, task_queue::pool_delete(Ptr, u32) -> Ptr),
        entry!(0x008c_a440, task_queue::common_queue_new(Ptr, Ptr) -> Ptr),
        entry!(0x008c_a480, task_queue::common_queue_drop(Ptr)),
        entry!(0x008c_a500, task_queue::queue_drop(Ptr)),
        entry!(0x008c_a520, task_queue::queue_base_drop(Ptr)),
        entry!(0x008c_a540, task_queue::queue_delete(Ptr, u32) -> Ptr),
        entry!(0x008c_a570, task_queue::queue_base_delete(Ptr, u32) -> Ptr),
        entry!(0x008c_a5a0, task_queue::try_push(Ptr, Ptr) -> bool),
        entry!(0x008c_a620, task_queue::try_pop(Ptr, Ptr) -> bool),
        entry!(0x008c_a680, task_queue::pool_new(Ptr) -> Ptr),
        entry!(0x008c_a710, task_queue::common_queue_delete(Ptr, u32) -> Ptr),
        entry!(0x008c_a740, task_queue::queue_new(Ptr) -> Ptr),
        entry!(0x008c_a770, task_queue::pool_release(Ptr, Ptr)),
        entry!(0x008c_a7a0, task_queue::queue_base_new(Ptr) -> Ptr),
        entry!(0x008c_a7c0, task_queue::pool_allocate(Ptr, Ptr, Ptr) -> bool),
        entry!(0x008c_a800, task_queue::pool_base_new(Ptr) -> Ptr),
        entry!(0x008c_a830, task_queue::pool_link(Ptr, u32, Ptr)),
        entry!(0x008c_a8d0, task_queue::pool_push(Ptr, Ptr)),
        entry!(0x008c_a940, task_queue::pool_pop(Ptr, Ptr) -> bool),
        entry!(0x008c_a9e0, task_queue::construct_copy(Ptr, Ptr) -> Ptr),
    ]
}
