<!-- SPDX-License-Identifier: GPL-3.0-only -->
# 10: SetAnimTextKeys, the play and blend commands, additive sequences and custom group scripts (nv-rs#160, #550)

Source: kNVSE by korri123 and contributors, https://github.com/korri123/kNVSE at
0777ffbe91f8d82ce6be7c7587cfcbac8c820657 (version 40), read for behaviour (owner's decision of
2026-12-12, `NOTICE`). Each module names the kNVSE functions it translates; the files are:

- `nvse_plugin_example/commands_animation.cpp`: the registered ForcePlayIdle, PlayAnimationPath
  and PlayGroupAlt; the commands `CreateCommands` builds for SetAnimTextKeys, ActivateAnim,
  DeactivateAnim, CrossFadeAnims, BlendToAnimFromPose, BlendToAnim, QueueNextAnim, IsAnimQueued,
  SetAnimAdditive, IsAnimAdditive, SetAnimAdditiveInterpsWeightMult, RegisterCustomAnimGroup,
  ThisAnim and ThisAnimDir; `QueueScriptAnimOperation`, `HandleExtraOperations`,
  `AnimTime::~AnimTime`, `HandleOnAnimDataDelete`, `GetDefaultBlendTime`,
  `GetDefaultBlendOutTime`, `GetIniFloat`.
- `anim_switch.cpp` / `.h`: `AnimSwitch` (one open switch per animated node, numbered from 1 and
  never 0, renewed when the Animation's time moves), `Ease`, `SequenceExtraData` (kept only for a
  sequence whose owner has a target), the spinner and `CoverEaseIns` (an ease-out that makes way
  ends with the switch's last ease-in, its spinner kept).
- `additive_anims.cpp`, `blend_smoothing.h`: `AdditiveManager::InitAdditiveSequence`,
  `IsAdditiveSequence`, `RemoveAdditiveTransformsFlags`, `SetAdditiveInterpWeightMult`,
  `GetAdditiveInterpMetadata`, `kAdditiveInterpMetadata`.
- `main.cpp`: `HandleCustomTextKeys`, `IsPlaying`, `RunCustomAnimGroupScripts`,
  `SetThisAnimScriptPath`, `IsActorInvalid`, `g_customAnimGroups`.
- `hooks.cpp`, `hooks.h`: `GetQueuedAnim` (the queued sequence replaces the game's at its
  group's next start), `GetAnimByGroupID` (SetAnimAdditive's default reference pose),
  `GetDefaultBlendTime()`, `GetDefaultAnimMult()`.
- `nihooks.cpp`: `BSAnimGroupSequence::GetEaseInTime`, `GetEaseOutTime`,
  `NiControllerSequence::Activate`'s arguments.
- `nvse/nvse/NiNodes.h`, `GameProcess.h`, `GameObjects.h`, `GameForms.h`: the layouts and virtual
  slots used (sequence interpolator array and id tags, blend interpolator flags, AnimData's time
  and `nBip01`, `TESAnimGroup`'s blend frames, the process's `SetQueuedIdleForm`).

What was built:

- `queue.rs`: `QueueScriptAnimOperation`. A command that changes an actor's sequences runs at
  once for the player on the main thread or while the AI threads do not run (`008c7aa0`); else
  the command answers 1 and the change runs after xNVSE's `MainGameLoop`, the actor looked up
  again by its form id then.
- `switch.rs`: `AnimSwitch` and `SequenceExtraData` as the script commands reach them; the data
  goes with the Animation that held it.
- `extra.rs`: `HandleExtraOperations` for what the port has: a play is tracked while its folder
  has custom group files (`<name>__<group>.kf`), and while a script owns it to its end. Each frame
  outside the menus the registered scripts run for the play with `ThisAnim` set to its path; a
  play ends when its actor is gone, dead or without 3D, its sequence stopped or lost its section,
  or a script's play reached its end key, and then its clean-up scripts run and a script's play
  is eased out (`~AnimTime`). RegisterCustomAnimGroup (0x393c), ThisAnim (0x394a), ThisAnimDir
  (0x394b).
- `play.rs`: ForcePlayIdle (0x3920), PlayAnimationPath (0x3923), PlayGroupAlt (0x3926),
  ActivateAnim (0x3933), DeactivateAnim (0x3934), CrossFadeAnims (0x3935), BlendToAnimFromPose
  (0x3936), BlendToAnim (0x3937), QueueNextAnim (0x393d), IsAnimQueued (0x393e). The queued
  sequence is taken at the engine's `StartGroup` seam (`seam.rs`).
- `additive.rs`: SetAnimAdditive (0x3949), IsAnimAdditive (0x394f),
  SetAnimAdditiveInterpsWeightMult (0x3951).
- `text_keys.rs`: SetAnimTextKeys (0x392e). The sequence must not be playing and the two arrays
  must be the same size. The new keys replace the old; a sequence with a group has it parsed
  again by `TESAnimGroup::Init` (`005f3a20`) with the sequence named after its group for the
  call, as kNVSE does, and takes the new group; if the game refuses, the old keys and group stay.

Kept as kNVSE has them:

- PlayGroupAlt reads the group (a 16-bit argument) into an `int` it never set; the port passes
  the 16 bits with the rest zero, the only value the game can tell apart.
- SetAnimAdditive casts the reference to an actor without checking it; the port refuses a
  reference that is no actor.
- SetAnimAdditiveInterpsWeightMult reads its point of view as an `int` that is -1 when not given.
- The operation lambdas use the actor they look up again without checking it was found; the port
  drops an operation whose actor is gone.
- ForcePlayIdle, PlayGroupAlt and BlendToAnim run at once, not through the queue.

What differs:

- kNVSE replaces `NiControllerSequence::Deactivate` and the interpolator attach with its own
  (`nihooks.cpp`); the port calls the game's.
- `sequence_by_full_group` (`attributes.rs`) asks the override sets' files in their order and the
  first that loads wins; kNVSE goes through `LoadNext`'s variant order there.

Not built (so a command that relies on them behaves as with the feature off):

- CanFireWeapon and the allow-attack state it reads (`hooks.cpp`' attack-key hook,
  `AimTransitions`).
- The text-key features `HandleExtraOperations` reads through `TextKeys`: script lines and calls,
  sounds, ammo, burst, spawn and allow-attack keys, `respectEndKey`, `interruptLoop`, the looping
  reload pause fix, the legacy time of `sLegacyAnimTimePaths`, and the additive overlays an
  override set plays (`AdditiveManager::PlayManagedAdditiveAnim`). `noBlend` is read for the
  blend times only.
- The additive blend: `AttachInterpolatorsAdditive` (with `AddReferencePoseTransforms`) and
  `ApplyAdditiveTransforms`. A sequence marked additive plays as any other.
- kNVSE's own switches (`EaseOut`, `EaseIn`, `TakeOver`), `BlendTransitions`, `PoseBlendFixes`,
  the blend curves, and `ApplyFootIK` after PlayAnimationPath.
- No kNVSE.ini setting's `built` flag changes: each feature behind one is among the above.

In-game check owed: checked by unit tests only; the in-game row is on nv-rs#1329.
