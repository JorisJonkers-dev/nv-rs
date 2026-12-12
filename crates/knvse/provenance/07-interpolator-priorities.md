<!-- SPDX-License-Identifier: GPL-3.0-only -->
# 07: the controlled-block priority commands (nv-rs#160, #550)

Source: kNVSE by korri123 and contributors, https://github.com/korri123/kNVSE at
0777ffbe91f8d82ce6be7c7587cfcbac8c820657 (version 40), read for behaviour (owner's decision of
2026-12-12, `NOTICE`). Files: `nvse_plugin_example/commands_animation.cpp` (`CreateCommands`:
GetAnimInterpPriority, SetAnimInterpPriority, CopyAnimPriorities; the helpers
`FindActiveAnimationForRef`, `GetAnimationByPath`, `FindAnimInterp`), `game_types.cpp`
(`NiControllerSequence::GetControlledBlock(const char*)`) and `nvse/NiNodes.h`
(`NiControllerSequence`: `m_uiArraySize +0xc`, `m_pkInterpArray +0x14`, `m_pkIDTagArray +0x18`;
`InterpArrayItem`, 0x10 bytes, `m_ucPriority` a `char` at `+0xd`; `IDTag`, five
`NiFixedString`s, the object's name first).

What was built (`priorities.rs`), opcodes `0x3929` plus the place in `CreateCommands`:

- GetAnimInterpPriority (0x393f): the block's priority read as kNVSE's `char` (signed), -1 for
  none. SetAnimInterpPriority (0x3940): 0 to 255 written, 1. CopyAnimPriorities (0x3943): each
  source block whose object the destination controls (by the name's text) gives its priority;
  the number copied.
- The sequence of a path for a reference: an actor's as step 05 finds it; another reference's
  from the manager that is its scene root's first controller (exactly `NiControllerManager`:
  `GetType`, virtual `+0x8`, against `011f36ac`); with no reference, the KF's own sequence.

Also in this step (`actions.rs`): EraseCurrentAnimAction (0x392f), the actor's process's
current action set to none (`kAnimAction_None`, a 16-bit -1 at `+0x2ec`) and its current
sequence (`+0x2f0`) cleared; 1, or 0 without an actor or a process. kNVSE writes these fields
whatever the process's level is, and so does the port.

What differs:

- kNVSE's `GetAnimationByPath` pins the KF with its own loader (`KFLoader::Pin`) for the
  session; the port loads it through the crate's model cache (`model`, the game's model loader
  `004471c0`), which keeps every KF it loads until kNVSEReset, and takes its sequence with the
  game's `KFModel` getter (`007fa950`).
- The manager's map lookup is the game's `GetSequenceByName` (`0047a520`) with a `NiFixedString`
  of the path, as in step 05.

In-game check owed: the local game data is damaged, so these were checked by unit tests only.
