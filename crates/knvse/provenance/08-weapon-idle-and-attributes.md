<!-- SPDX-License-Identifier: GPL-3.0-only -->
# 08: the weapon and idle commands, and the attribute arrays (nv-rs#160, #550)

Source: kNVSE by korri123 and contributors, https://github.com/korri123/kNVSE at
0777ffbe91f8d82ce6be7c7587cfcbac8c820657 (version 40), read for behaviour (owner's decision of
2026-12-12, `NOTICE`). Files: `nvse_plugin_example/commands_animation.cpp` (`GetAnimDataForPov`,
`Cmd_ForceStopIdle_Execute`, `Cmd_CreateIdleAnimForm_Execute`, `Cmd_EjectWeapon_Execute`,
`CreateAnimationObjectArray`, `GetAnimMult`, `GetAnimDataForAnim`, `GetNearestGroupID`,
`FindCustomAnimations`, and `CreateCommands`' ForceFireWeapon, GetPlayingAnimBySequenceType,
GetAnimationAttributes, GetAnimationsByAnimGroup), `commands_animation.h` (the parameter lists,
`GameFuncs::HandleQueuedAnimFlags` `008ba600`, `GameFuncs::GetNearestGroupID` `00495740`),
`main.cpp` (`GetAnimTime`, `RegisterCommands`' order), `game_types.cpp` (`Actor::FireWeapon`,
`Actor::EjectFromWeapon`, `Actor::GetWeaponForm`, `AnimData::GetNextAttackGroupID`,
`TESObjectWEAP::IsMeleeWeapon`, `GetActorRealAnimGroup`, `TESAnimGroup::GetGroupInfo`),
`utility.h` (`New`), `anim_overrides.cpp` (`SavedAnims::IsFileEnabled`), `actor_overrides.cpp`
(`Overrides::Find`), and the layouts in `nvse/nvse/GameProcess.h` (`BaseProcess` virtuals
`GetWeaponInfo` `+0x148`, `SetQueuedIdleFlag` `+0x614`; `AnimData` speeds `+0x10c` to `+0x11c`,
`mapAnimSequenceBase` `+0xdc`; `AnimSequenceBase`), `GameObjects.h` (`Actor +0x110`, `+0x190`
the mover, `ActorMover::GetMovementFlags` virtual `+0x20`), `GameForms.h` (`TESIdleForm`,
`TESObjectWEAP` `+0xf4`, `+0x11d`), `GameAPI.cpp` (`FormHeap_Allocate` `00401000`) and `NiNodes.h`
(`NiControllerSequence`, `AnimGroupInfo`, the group ids). The sequence offsets were checked
against `crates/engine-typed` (`NiControllerSequence`, 0x74 bytes); `TESIdleForm`'s size (0x54)
and constructor (`005fe040`) against the data handler's form table in `engine-fallout-forms`;
`+0x135` (weapon out) against `MiddleHighProcess::GetWeaponDrawn` in `engine-typed`.

What was built:

- `actions.rs`: ForceStopIdle (0x3924), CreateIdleAnimForm (0x3927), EjectWeapon (0x3928),
  ForceFireWeapon (0x392d).
- `attributes.rs`: GetPlayingAnimBySequenceType (0x3929), GetAnimationAttributes (0x392b),
  GetAnimationsByAnimGroup (0x392c); `seam.rs` gains `override_files` (`Overrides::Find` from an
  animation, for a command).

What differs:

- kNVSE reads the process and the animation unchecked in `Actor::FireWeapon`,
  `Actor::GetWeaponForm` and `GetActorRealAnimGroup`, and the first-person animation in
  `GetAnimDataForAnim`: an actor without them would crash the game. The port does nothing there
  (ForceFireWeapon answers 0) or takes the missing value as none (no weapon out, no movement
  flags).
- `TESAnimGroup::GetGroupInfo` indexes the 245-entry table with the base group unchecked; the
  port adds the table's keys only for a base group inside it (the game makes no other).
- A single sequence base or a list node without a sequence gives an empty name (kNVSE reads it
  unchecked).
- `SavedAnims::IsFileEnabled` reads the user's per-file choices from kNVSE's menu; the port has
  no such menu, so every file counts.

In-game check owed: the local game data is damaged, so these were checked by unit tests only.
