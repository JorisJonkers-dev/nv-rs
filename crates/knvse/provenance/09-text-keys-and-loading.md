<!-- SPDX-License-Identifier: GPL-3.0-only -->
# 09: the text-key edits and the commands that load an animation (nv-rs#160, #550)

Source: kNVSE by korri123 and contributors, https://github.com/korri123/kNVSE at
0777ffbe91f8d82ce6be7c7587cfcbac8c820657 (version 40), read for behaviour (owner's decision of
2026-12-12, `NOTICE`). Files: `nvse_plugin_example/commands_animation.cpp` (`CreateCommands`'
AddAnimTextKey, RemoveAnimTextKey, SetAnimDestFrame, SetAnimCycleType, LoadAnimation; the three
`FindOrLoadAnim` overloads), `actor_overrides.cpp` (`Overrides::Load`), `nvse/nvse/NiNodes.h`
(`NiTextKeyExtraData::AddKey`, `RemoveKey`, `SetOrAddKey`, `FindFirstByName`; `NiFixedArray`'s
assignment and `DeleteAll`; `NiControllerSequence::m_eCycleType`, `MAX_CYCLE_TYPES`) and
`nvse/nvse/Utilities.h` (`GameHeapAlloc`, `GameHeapFree`, `GameHeapAllocArray`,
`GameHeapFreeArray`: the game's heap `011f6238` with `00aa3e40` and `00aa4060`, a count word
before the items).

What was built, opcodes `0x3929` plus the place in `CreateCommands`:

- `text_keys.rs`: AddAnimTextKey (0x3941), RemoveAnimTextKey (0x3942). A key array is replaced by
  a new heap block; the kept keys' strings move over, a dropped key's string is let go
  (`004381b0`), a new key's string is made from its text (`00438170`), the old block is freed.
- `loading.rs`: SetAnimDestFrame (0x3945), SetAnimCycleType (0x3950), LoadAnimation (0x3956),
  and `find_or_load` (the `FindOrLoadAnim` overloads).
- `seam.rs`: `load` (`Overrides::Load`: a file that failed for the animation is not tried again;
  a sequence the engine took out of the manager is added back with no name, or not answered).
  The seam's own play path goes through the same cache, so it re-adds such a sequence too.

Kept as kNVSE has them:

- RemoveKey keeps the keys from the index on (`std::views::drop(index)`): it drops the first
  `index` keys, not the key at the index.
- LoadAnimation extracts its second argument into the unused `frequency`, so `bFirstPerson`
  stays false: an actor's sequence is always loaded into its process animation.
- SetAnimCycleType lets cycle type 3 (`MAX_CYCLE_TYPES`) through.

What differs:

- SetAnimDestFrame reads the sequence's text keys unchecked in kNVSE; a sequence without keys
  does nothing and answers 0 here.
- `Overrides::Load` runs `AnimFixes::FixWrongAKeyInRespectEndKey` on a new sequence when the
  setting `bFixWrongAKeyInRespectEndKeyAnim` is on; that fix is not built (its setting's `built`
  is false), so the port does not run it.
- `SetAnimTextKeys` needs the game to parse the new keys again (it rebuilds the group); it is
  left for the next step with the other text-key handlers.

In-game check owed: the local game data is damaged, so these were checked by unit tests only.
