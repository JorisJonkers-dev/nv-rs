//! The differential tests of the actor classes (claim #1492: batches ai-001 to ai-014, ai-016 and
//! ai-047, `engine_typed::ai`: `Actor`, `ActorMover`, `Character` and `MobileObject`) against their
//! translations, in one test program: each module is one part of a class with its own world, and
//! each test compares several related addresses, under both x87 control words where floats are
//! involved.

use engine as _;

/// Fork: callees these cases stand in that slaterain/nv-rs#1517 types (ai-060 and ai-063 in the ai
/// family, forms-033 in the forms family); both pull requests are open upstream and are stacked here.
/// With #1517's bodies in the families a stand-in over a member would run on one side only and stops
/// the test, so the cases that stand them in name [`AI_STOOD_IN`] and [`FORMS_STOOD_IN`] and reach the
/// stand-ins by address as the translation does; #1517's own cases test the members.
const AI_STOOD_IN_ADDRS: &[u32] = &[
    0x008c_51f0,
    0x008c_dd90,
    0x008c_e180,
    0x008c_fbc0,
    0x009b_4bf0,
];

/// Fork: [`engine_typed::ai::AI`] without [`AI_STOOD_IN_ADDRS`].
static AI_STOOD_IN: engine_core::typed::Family = engine_core::typed::Family {
    name: "ai",
    id: engine_typed::ai::FAMILY,
    past_gate: true,
    threads: engine_core::typed::Threads::Both,
    stage2: false,
    funcs: || {
        (engine_typed::ai::AI.funcs)()
            .into_iter()
            .filter(|(addr, _)| !AI_STOOD_IN_ADDRS.contains(addr))
            .collect()
    },
};

/// Fork: the forms member [`AI_STOOD_IN_ADDRS`]' note names.
const FORMS_STOOD_IN_ADDRS: &[u32] = &[0x005e_3fa0];

/// Fork: [`engine_typed::forms::FORMS`] without [`FORMS_STOOD_IN_ADDRS`].
static FORMS_STOOD_IN: engine_core::typed::Family = engine_core::typed::Family {
    name: "forms",
    id: engine_typed::forms::FAMILY,
    past_gate: true,
    threads: engine_core::typed::Threads::Both,
    stage2: false,
    funcs: || {
        (engine_typed::forms::FORMS.funcs)()
            .into_iter()
            .filter(|(addr, _)| !FORMS_STOOD_IN_ADDRS.contains(addr))
            .collect()
    },
};

#[path = "typed_ai_actor/actor_core_life.rs"]
mod actor_core_life;
#[path = "typed_ai_actor/actor_core_packages.rs"]
mod actor_core_packages;
#[path = "typed_ai_actor/actor_core_values.rs"]
mod actor_core_values;
#[path = "typed_ai_actor/actor_magic.rs"]
mod actor_magic;
#[path = "typed_ai_actor/actor_mover_bodies.rs"]
mod actor_mover_bodies;
#[path = "typed_ai_actor/actor_p2_equip.rs"]
mod actor_p2_equip;
#[path = "typed_ai_actor/actor_p2_frame.rs"]
mod actor_p2_frame;
#[path = "typed_ai_actor/actor_p2_hit.rs"]
mod actor_p2_hit;
#[path = "typed_ai_actor/actor_p2_items.rs"]
mod actor_p2_items;
#[path = "typed_ai_actor/actor_p2_sight.rs"]
mod actor_p2_sight;
#[path = "typed_ai_actor/actor_p2_speed.rs"]
mod actor_p2_speed;
#[path = "typed_ai_actor/actor_p2_trap.rs"]
mod actor_p2_trap;
#[path = "typed_ai_actor/actor_p2_update.rs"]
mod actor_p2_update;
#[path = "typed_ai_actor/actor_p3_animation.rs"]
mod actor_p3_animation;
#[path = "typed_ai_actor/actor_p3_combat.rs"]
mod actor_p3_combat;
#[path = "typed_ai_actor/actor_p3_items.rs"]
mod actor_p3_items;
#[path = "typed_ai_actor/actor_p3_senses.rs"]
mod actor_p3_senses;
#[path = "typed_ai_actor/actor_p3_world.rs"]
mod actor_p3_world;
#[path = "typed_ai_actor/actor_p4_alert.rs"]
mod actor_p4_alert;
#[path = "typed_ai_actor/actor_p4_ammo.rs"]
mod actor_p4_ammo;
#[path = "typed_ai_actor/actor_p4_life_state.rs"]
mod actor_p4_life_state;
#[path = "typed_ai_actor/actor_p4_melee.rs"]
mod actor_p4_melee;
#[path = "typed_ai_actor/actor_p4_packages.rs"]
mod actor_p4_packages;
#[path = "typed_ai_actor/actor_p4_save_buffer.rs"]
mod actor_p4_save_buffer;
#[path = "typed_ai_actor/actor_p4_save_load.rs"]
mod actor_p4_save_load;
#[path = "typed_ai_actor/actor_p5_dialogue.rs"]
mod actor_p5_dialogue;
#[path = "typed_ai_actor/actor_p5_dismember.rs"]
mod actor_p5_dismember;
#[path = "typed_ai_actor/actor_p5_factions.rs"]
mod actor_p5_factions;
#[path = "typed_ai_actor/actor_p5_limbs.rs"]
mod actor_p5_limbs;
#[path = "typed_ai_actor/actor_p5_locomotion.rs"]
mod actor_p5_locomotion;
#[path = "typed_ai_actor/actor_p5_pathing.rs"]
mod actor_p5_pathing;
#[path = "typed_ai_actor/actor_p5_reactions.rs"]
mod actor_p5_reactions;
#[path = "typed_ai_actor/actor_p6.rs"]
mod actor_p6;
#[path = "typed_ai_actor/actor_p6b.rs"]
mod actor_p6b;
#[path = "typed_ai_actor/actor_p7.rs"]
mod actor_p7;
#[path = "typed_ai_actor/character.rs"]
mod character;
#[path = "typed_ai_actor/mobile_object.rs"]
mod mobile_object;
#[path = "typed_ai_actor/mobile_object_dialogue.rs"]
mod mobile_object_dialogue;
