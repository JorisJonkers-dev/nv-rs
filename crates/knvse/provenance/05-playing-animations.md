<!-- SPDX-License-Identifier: GPL-3.0-only -->
# 05: the commands that read the playing animations (nv-rs#160, #550)

Source: kNVSE by korri123 and contributors, https://github.com/korri123/kNVSE at
0777ffbe91f8d82ce6be7c7587cfcbac8c820657 (version 40), read for behaviour (owner's decision of
2026-12-12, `NOTICE`). File: `nvse_plugin_example/commands_animation.cpp` (`CreateCommands` and
the helpers `GetAnimData`, `IsPlayerInFirstPerson`, `FindActiveAnimationByPath`,
`FindActiveAnimationForActor`); layouts from kNVSE's `nvse/GameProcess.h` (`AnimData`),
`nvse/NiNodes.h` (`NiControllerSequence`, `NiControllerManager`, `NiTextKeyExtraData`,
`TESAnimGroup`, `AnimGroupInfo`) and `nvse/GameObjects.h` (`PlayerCharacter`), checked against
the port's own translations where they meet (`BSAnimGroupSequence::spAnimGroup` is `+0x74`, as
`crates/engine-fallout-cell` has it; kNVSE's header comment says `+0x68`, its size assert 0x78
agrees with `+0x74`).

What was built (`playing.rs`), opcodes `0x3929` plus the place in `CreateCommands`:

- GetPlayingAnimSequencePaths (0x392a), SetAnimCurrentTime (0x3930), IsAnimSequencePlaying
  (0x3932), SetAnimWeight (0x3938), SetGlobalAnimTime (0x3939), GetGlobalAnimTime (0x393a),
  GetAnimCurrentTime (0x393b), IsAnimPlayingAlt (0x3944), GetAnimPathBySequenceType (0x3946),
  GetAnimHandType (0x3947), GetAnimTextKeyTime (0x3948), GetAnimWeight (0x394c), GetActiveAnims
  (0x394e), GetAnimMovementSpeedMult (0x3952), CloneAnimation (0x3953, an empty body at the pin).
- The animation of an actor: its process's (`BaseProcess::GetAnimData`, virtual `+0x1b8`), the
  reference's (`TESObjectREFR::GetAnimation`, virtual `+0x1e4`) or the player's first-person one
  (`+0x690`), by the first-person argument and the player's point of view (`+0x64c`).

What differs:

- kNVSE looks a path up in the manager's sequence map (`+0x50`) with its own template code; the
  port makes a `NiFixedString` of the path (`00438170`, let go with `004381b0`) and asks the
  game's `NiControllerManager::GetSequenceByName` (`0047a520`), which looks up the same map.
- `GetAnimTextKeyTime` compares pooled strings as kNVSE's `NiFixedString` comparison does: the
  key text is pooled with the same constructor.
- Where kNVSE would read through a null pointer (the player's other point of view without an
  animation, `SetAnimCurrentTime` with no first-person animation) or past the 8 sequence slots
  (`IsAnimPlayingAlt` with a group whose type is past them), the port answers as for "none".

In-game check owed: the local game data is damaged, so these were checked by unit tests only.
