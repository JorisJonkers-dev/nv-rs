<!-- SPDX-License-Identifier: GPL-3.0-only -->
# 06: the settings and the scene-root sequence commands (nv-rs#160, #550)

Source: kNVSE by korri123 and contributors, https://github.com/korri123/kNVSE at
0777ffbe91f8d82ce6be7c7587cfcbac8c820657 (version 40), read for behaviour (owner's decision of
2026-12-12, `NOTICE`). Files: `nvse_plugin_example/settings.h` and `settings.cpp` (the release
table `s_settings`, `Find`, `ShortName`, `Clamp`, `GetNumber`, `SetNumber`, `SetText`,
`ResetToDefault`, `IsRequirementMet`, `NeedsRestart`, the reading part of `Load`),
`SimpleINILibrary.h` (`GetValue`, `GetLongValue`, `GetDoubleValue`: what a value must look like),
`commands_animation.cpp` (`CreateCommands`: GetkNVSESetting, SetkNVSESetting,
kNVSEToggleSetting, PlayAnimSequenceEx, SetAnimSequenceFrequencyAlt), `nvse/NiTypes.cpp`
(`NiObjectNET::GetController`), `game_types.h` (`BSUtilities::GetObjectByName`, `004aae30`),
`commands_animation.h` (`ActivateSequence`, `0047aab0`) and `nvse/NiNodes.h`
(`NiControllerSequence::m_fFrequency`, `+0x28`).

What was built, opcodes `0x3929` plus the place in `CreateCommands`:

- `settings.rs`: the 34 settings of the release table (section, key, type, default, range, when
  a change applies, the settings each requires), stored per engine; `kNVSE.ini` read at the
  built-in's install as kNVSE reads it at its load (at the first use of a setting when the game's
  file calls are not there). GetkNVSESetting (0x3958), SetkNVSESetting (0x3959), kNVSEToggleSetting
  (0x395a).
- `sequences.rs`: PlayAnimSequenceEx (0x3954) and SetAnimSequenceFrequencyAlt (0x3955) on the
  manager of the reference's scene root (`Get3D`, virtual `+0x1d0`) or of a named node below it.

Settings whose feature is not built (every one at this step): iConsoleLogLevel, iErrorLogLevel
(kNVSE's log), bBlendSmoothing, fBlendSmoothness, bFixSpineBlendBug, bFixWeaponHandBlend,
bKeepLeftHandOnWeapon, bFixBlendFromPose, bFixWeaponParentSwitch, bEaseWeaponHolster,
bFixGaitSwitch, bFixMovementMorphKeys, bFixOverlappingBlends, bMovementTransitions,
bAimTransitions, bFixAttackISTransition, bFixBlendSamePriority,
bFixEndKeyTimeShorterThanStopTime, bFixWrongAKeyInRespectEndKeyAnim, bFixWrongPrnKey,
bFixWrongAnimName, bFixMissingPrnKey, bFixReloadStartAllowReloadTweak, bFixWeaponStance,
bFixShortGaitBlend, sLegacyAnimTimePaths (read by `HandleExtraOperations`), bFixLoopingReloads,
bFixModReloadAnims, bFixNPCLoopingReloads, bFixAccumRootBlend, bFixAimUpDownVariants,
bFixIdleStrafing, bFixBlendAnimMultipliers, bJamAfterShot. Each is registered and stored, the
commands read and change it as kNVSE does, and `Setting::built` is false for each: a changed
value changes nothing else until its feature is built.

What differs:

- kNVSE's `Load` runs as the plugin loads and writes the keys a file lacks (with their comments)
  back to it and deletes removed keys. The port reads the file at the first use of a setting
  (nothing reads one before) and never writes it; the commands do not save in kNVSE either
  (`Save` runs from its menu). The menu labels, summaries and INI comments are kNVSE's prose and
  are not carried.
- `GetDoubleValue` reads with `strtod`; the port with Rust's float parser, which does not take
  C's hexadecimal floats (`0x1p3`).
- kNVSE's `GetController` takes the first controller whose type is exactly
  `NiControllerManager`; the game's own (`00a5c570`) takes a derived type too, so the port walks
  the controllers itself (`NiObjectNET +0xc`, next `+0x30`, `GetType` virtual `+0x8`, the RTTI
  record `011f36ac`).
- `GetSequenceByName(text)`: the port makes a `NiFixedString` of the text and asks the game's
  `0047a520`, as step 05 does.

In-game check owed: the local game data is damaged, so these were checked by unit tests only.
