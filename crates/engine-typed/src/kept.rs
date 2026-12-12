// SPDX-License-Identifier: GPL-3.0-only
//! Fork: the exe functions whose typed bodies stay unregistered, so the game runs the fork's
//! translations of them (`.fork/allowed-divergence.d/typed-bypass-kept`).
//!
//! Upstream typed these functions in families that are on by default, but the fork's translations
//! carry changes the typed bodies lack: lStewieAl's Tweaks built in (which upstream took out,
//! slaterain/nv-rs#1023), reads of form maps and arrays the forms family moved (nv-rs#951) and the
//! havok setters. A registered typed body would bypass them in the game. Each typed body keeps its
//! differential case, which runs it against the translation; its family's other members reach it
//! by address.

use engine_core::AbiFn;

/// The addresses, each with the fork change its translation carries.
pub const KEPT_ON_TRANSLATIONS: &[u32] = &[
    0x0041_6be0, // a map marker's reputation from its index (MAP_MARKER_REPUTATION_INDEX)
    0x0047_0200, // a string map's insert through the moved form map's table and count
    0x0048_6dc0, // a string map's table freed through form_map::release_table
    0x004b_9ba0, // NiTMap bucket heads through form_map::bucket
    0x0054_ee80, // the trees keep the full LOD setting after the local map picture (TREE_FULL_LOD_KEPT)
    0x0056_c8f0, // placeable water's rigid body info through bhk::set
    0x006b_6580, // the navmesh info map's forms through form_array::slot
    0x006b_8490, // a teleport door's destination without the call (NAV_MESH_TELEPORT_DOOR)
    0x006c_0dc0, // obstacles for ordinary doors only (NAV_MESH_OBSTACLE_DOORS_ONLY)
    0x006c_0f10, // the same
    0x006c_1060, // the same
    0x006f_36d0, // a null teleport door skipped (RARE_NULL_TELEPORT_DOOR)
    0x006f_cfa0, // missing LOD data warned of (LOD_DATA_MISSING_WARNING)
    0x0071_9ef0, // a list box item without a form named empty (LIST_BOX_NULL_NAME)
    0x0079_9690, // the map moved with the pad's X button
    0x0079_a610, // the pad's map selection centred (MAP_PAD_SELECTION_CENTRED)
    0x0079_b8e0, // the quest list keeps its scroll (MAP_QUEST_KEEPS_SCROLL)
    0x0079_e0a0, // companion labels clip (MAP_COMPANION_LABEL_CLIPS)
    0x007d_a2c0, // the extra misc stat rows
    0x007e_0b20, // chem durations with perks (PIPBOY_CHEM_DURATION_PERKS)
    0x0087_dcb0, // follower barks dropped with the actor (FOLLOWER_BARK_USE_AFTER_FREE)
    0x0088_8b50, // NPC beams and spin weapon sounds (NPC_CONTINUOUS_BEAM, SPIN_WEAPON_SOUND)
    0x0088_b660, // AP regeneration with no weapon counts fists (AP_REGEN_NO_WEAPON_FISTS)
    0x0088_c830, // ammunition with no process, the Pip-Boy reset, power armour in god mode
    0x0089_1360, // unplayable explosives damaged and dropped (HIDDEN_FRAGS)
    0x0089_3a40, // god mode attacks without ammunition, a jam clears forced fire
    0x0089_5110, // the reload loop with no weapon, no landing sound without a surface (nv-rs#455)
    0x0089_a760, // combat hit sound cooldown, the explosion push direction
    0x0089_d900, // no second experience award after kill, the kill challenge's weapon
    0x008a_1a70, // the disintegrations statistic at the stages' start (DISINTEGRATIONS_STAT)
    0x008a_2ed0, // the heading target's distance test used (HEADING_TARGET_DISTANCE)
    0x008a_62b0, // no leg cripple sound in god mode (GODMODE_NO_LEG_CRIPPLE_SOUND)
    0x008a_89a0, // an ammunition entry gone, the follower no-ammo topic with rechargers
    0x008a_d970, // the search package keeps its target (PACKAGE_TARGET_LEAK)
    0x008b_43a0, // explosion gibbing with bloody mess (BLOODY_MESS_EXPLOSION_GIBBING)
    0x008b_52a0, // a limb piece with no limb node (DISMEMBER_NULL_LIMB)
    0x008b_9830, // crippled limb animations update (CRIPPLED_LIMB_ANIMS)
    0x008b_9ea0, // an Endurance drop restores no health (ENDURANCE_HEALTH_RESTORE)
    0x008b_a600, // death animations, NPC reloads and the null-weapon reload loop
    0x008b_cdf0, // the player's leg IK kept in first person (RAGDOLL_CONTROLLER_UPDATE)
    0x008b_fa40, // stealing with no owner (HANDLE_STEALING_CRASH)
    0x0093_5d90, // a speaker with no 3D (DIALOG_SPEECH_NULL_CHECK)
    0x0093_e860, // opposite movement keys cancel (OPPOSITE_KEYS_CANCEL)
];

/// A family's entries without [`KEPT_ON_TRANSLATIONS`].
pub fn registered(entries: Vec<(u32, AbiFn)>) -> Vec<(u32, AbiFn)> {
    entries
        .into_iter()
        .filter(|(addr, _)| !KEPT_ON_TRANSLATIONS.contains(addr))
        .collect()
}
