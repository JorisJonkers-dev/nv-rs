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
    0x0048_6a60, // a map base's table freed through form_map::release_table
    0x0048_6dc0, // a string map's table freed through form_map::release_table
    0x0049_6a50, // AnimIdle's detach: an add-on object that is gone passed over (NULL_ANIM_REMOVE_RECURSE, Tweaks' S0181)
    0x004b_9ba0, // NiTMap bucket heads through form_map::bucket
    0x004e_ef00, // a footstep sound once per key (DOUBLE_SOUND)
    0x004f_2640, // the player's regions with no cell at the player's place (NULL_PLAYER_CELL_IMPOSTER_CHECK, Tweaks' S0078)
    0x0054_ee80, // the trees keep the full LOD setting after the local map picture (TREE_FULL_LOD_KEPT)
    0x0056_c8f0, // placeable water's rigid body info through bhk::set
    0x0059_4dc0, // VATS value lines printed only from the console (PRINTS_ONLY_FROM_CONSOLE)
    0x0059_4e40, // the same
    0x005c_bf80, // Lock 0 stores level 0 and Tweaks' console line (LOCK_COMMAND)
    0x0060_caf0, // TESQuest::SetFailed asks JohnnyGuitar's quest-failed seam (0x60CB5A) before the name
    0x0063_6020, // the setting's lower moon path (sun::moon_tilt_bits)
    0x006b_6580, // the navmesh info map's forms through form_array::slot
    0x006b_8490, // a teleport door's destination without the call (NAV_MESH_TELEPORT_DOOR)
    0x006c_0dc0, // obstacles for ordinary doors only (NAV_MESH_OBSTACLE_DOORS_ONLY)
    0x006c_0f10, // the same
    0x006c_1060, // the same
    0x006f_36d0, // a null teleport door skipped (RARE_NULL_TELEPORT_DOOR)
    0x006f_cfa0, // missing LOD data warned of (LOD_DATA_MISSING_WARNING)
    0x0071_9ef0, // a list box item without a form named empty (LIST_BOX_NULL_NAME)
    0x0071_d0a0, // the console line printed while loading (stewie_print_ungated)
    0x0078_4710, // a worn item stays equipped after a mod (ITEM_MOD_MENU_KEEPS_EQUIPPED)
    0x0079_9690, // the map moved with the pad's X button
    0x0079_a610, // the pad's map selection centred (MAP_PAD_SELECTION_CENTRED)
    0x0079_b8e0, // the quest list keeps its scroll (MAP_QUEST_KEEPS_SCROLL)
    0x0079_e0a0, // companion labels clip (MAP_COMPANION_LABEL_CLIPS)
    0x007b_6120, // a broken item's stat lines by its type (REPAIR_MENU_BROKEN_ITEM_TYPE)
    0x007b_7d80, // repair services keep the scroll, DR and DT reset (REPAIR_SERVICES_KEEPS_SCROLL)
    0x007b_7f70, // DR and DT reset after a vendor repair (VENDOR_REPAIR_RESETS_DR_DT)
    0x007b_82c0, // the same
    0x007b_8f70, // the roulette bets freed on close, no double free of the bet list
    0x007b_9020, // the same
    0x007b_94c0, // the zero bet's text (ROULETTE_ZERO_BET_TEXT)
    0x007b_9c40, // the same
    0x007b_be20, // invalid casino chips, the zero bet's text (CASINO_INVALID_CHIPS)
    0x007b_d2a0, // a bet freed on use, the cut bet value, zero wins (ROULETTE_*)
    0x007d_a2c0, // the extra misc stat rows
    0x007e_0b20, // chem durations with perks (PIPBOY_CHEM_DURATION_PERKS)
    0x0084_5550, // the changes map's bucket count (CHANGES_MAP_BUCKETS)
    0x0084_eb80, // a created reference with no cell saved (SAVING_NULL_CELL)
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
    0x009b_90b0, // the cut limb's depth, a null hit location node (COMBAT_MISSILE_DEPTH_SETTINGS)
    0x009b_a550, // havok constraint info through bhk::set
    0x009b_a570, // the same
    0x009b_a5c0, // the same
    0x009b_a5f0, // the same
    0x009b_a610, // the same
    0x009b_a630, // the same
    0x009b_a660, // the missile's depth settings (COMBAT_MISSILE_DEPTH_SETTINGS)
    0x009b_ab20, // the same
    0x009b_abe0, // the same
    0x009b_af50, // the muzzle flash's model refresh asks JohnnyGuitar's DisabledMuzzleFlashLights seam (0x9BAFED)
    // slaterain/nv-rs#1501's members whose translations hold the fork's extender seams (the typed
    // bodies have no `e.site` there) or that overridable.tsv lists:
    0x0048_fb50, // ~Animation: kNVSE forgets its sequences (extend.rs, K-2)
    0x0048_ffd0, // the animation's set-up: the same
    0x0049_48c0, // Animation::StartGroup: kNVSE's animation-path overrides (K-1)
    0x0084_95d0, // BGSSaveLoadGame::LoadForm: xNVSE's OnNonPersistentFormLoad (I-8)
    0x0084_9730, // BGSSaveLoadGame::UnloadForm: its ...Unload message (I-8)
    0x0060_c9c0, // the quest's enabled bit: JohnnyGuitar's quest start and stop event (0x60CA24)
    0x0060_ca30, // the quest completed: JohnnyGuitar's HandleQuestComplete (0x60CA78)
    0x0072_d770, // BarterMenu::DoClick: JohnnyGuitar's barter filter (0x72DA1C, 0x72DACA)
    0x0072_dc30, // the barter lists' refill: the same (0x72E1BE, 0x72E207)
    0x0087_5110, // the frame's second draw: JohnnyGuitar's viewmodel frustum (0x8752F2)
    0x0082_fb70, // the music's frame decision: JohnnyGuitar's combat music and media location (0x82FC0B, 0x82FC95)
    0x0053_4ad0, // TESObjectLAND::Load: JohnnyGuitar's land remap (0x534BA8)
    0x0053_5b90, // TESObjectLAND::LoadVertices: the same (0x535C2D)
    0x0053_5d00, // TESObjectLAND::LoadVerticesIntoArrays: the same (0x535D75 to 0x535FD6)
    0x0083_00c0, // overridable: nv-rs radio song lengths
    0x0083_0b30, // the same
    0x0087_05d0, // overridable: nv-rs scripts after the AI tasks
    // slaterain/nv-rs#1501's members whose translations carry lStewieAl's Tweaks rows or the fork's
    // own changes:
    0x0045_95e0, // TES::LoadGame: a grid slot past the game's grids read as no cell (UGRIDS_LOAD_NULL_CELL)
    0x0073_06d0, // BarterMenu::DoIdle: the DR tile without a DT (INVENTORY_STAT_ALPHAS)
    0x0073_08e0, // the item list's destructor: the host's fix for the repair menu's target registers here
    0x0073_0950, // the barter list emptied: the repair menu's target kept (REPAIR_TARGET_KEPT)
    0x0073_1d70, // BlackJackMenu::InitCasinoData: the shoe one card short (BLACKJACK_SHOE_COUNT)
    0x0073_3630, // BlackJackMenu::Create: invalid casino records removed (CASINO_INVALID_CHIPS)
    0x0073_9090, // blackjack deals one card a deal (BLACKJACK_ONE_CARD_A_DEAL)
    0x0073_99d0, // the same after a shuffle
    0x0074_cc70, // the caravan winnings paid once (CARAVAN_SINGLE_PAYOUT)
    0x0084_6820, // the save's screenshot: a custom save name shown as the location (CUSTOM_SAVE_NAME_SHOWN)
    0x0086_e650, // the frame's update: the loader's queue and the scene's step on the real threads (nv-rs#950)
    0x0086_f6a0, // Main::UpdateNonRenderSafeAITasks: the frame tail's order and the hitch log's marks
    0x0086_ff70, // the frame's draw: the interface's start (nv-rs#609) and xNVSE's present seam (0x87055E)
    0x0087_0610, // Tweaks' queued console lines printed
    0x0087_2430, // the plugin list's unreadable file and unmatched lines named (nv-rs#1318)
    0x0096_7b70, // the implant GRX and books on hotkeys (HOTKEY_GRX_AND_BOOKS)
    0x009b_bef0, // the weapon's mod flags kept on the projectile (PROJECTILE_WEAPON_MOD_FLAGS)
    0x009b_ca60, // a throw's strength clamped (THROW_STRENGTH_CLAMPED)
    0x009b_f370, // a non-hitscan projectile's splash (NON_HITSCAN_PROJECTILE_SPLASH)
    0x009b_f5a0, // Projectile::AddImpact: the beam's hits counted with the ammunition row
    0x009c_39e0, // mines asleep with detection off (ToggleDetectCommandAffectsMines)
    0x009c_52f0, // a disarmed mine's light after a load (MINE_DISARMED_LIGHT_LOADING)
    0x00ae_c530, // BSWin32GameSound::Prepare: a sound effect with no buffer passed over (NULL_AUDIO, Tweaks' S0155)
    0x00c6_d7e0, // the stair bit of the touched part (STAIR_MATERIAL)
    0x00c6_e980, // the same
    0x00c6_eb00, // the same
];

/// A family's entries without [`KEPT_ON_TRANSLATIONS`].
pub fn registered(entries: Vec<(u32, AbiFn)>) -> Vec<(u32, AbiFn)> {
    entries
        .into_iter()
        .filter(|(addr, _)| !KEPT_ON_TRANSLATIONS.contains(addr))
        .collect()
}
