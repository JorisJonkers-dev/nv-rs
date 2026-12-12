<!-- SPDX-License-Identifier: GPL-3.0-only -->
# 04: the override folders, kNVSE's sets and the seam's choice (nv-rs#160, #550)

Source: kNVSE by korri123 and contributors, https://github.com/korri123/kNVSE at
0777ffbe91f8d82ce6be7c7587cfcbac8c820657 (version 40), read for behaviour (owner's decision of
2026-12-12, `NOTICE`). Files: `file_animations.cpp`, `anim_overrides.cpp`/`.h`,
`actor_overrides.cpp`, `commands_animation.cpp`, `transition_anims.cpp`, `utility_knvse.cpp`.

What replaced step 01's store (`store.rs`, removed):

- `registry.rs`: kNVSE's sets. A batch of files makes one set per group and folder condition;
  files of one set are its random (or `_order_`) variants. Stacks are per point of view,
  identifier (form, mod index, every actor 0xFF) and full group id. Registering a file again
  moves its set on top; another condition replaces the set by a copy (a retired copy reused);
  folder sets keep their first condition.
- `files.rs`: `Data\Meshes\AnimGroupOverride` at xNVSE's DeferredInit: mod folders, form id
  folders (form lists expand), JSON files sorted by priority, archived files of a JSON folder
  before its loose files.
- `seam.rs`: the candidates in kNVSE's order (reference, weapon, base form, race, actor base, their
  mods, every actor); a set plays when enabled, its folder condition holds (male/female from the
  NPC base's flag, human, mod1-3 from the held weapon's mod flags, hurt from
  `Actor::HasCrippledLegs` 008b7b70), it has a file that is no start/stop transition, a file of the
  special idle that plays, and its condition (script, or JSON text compiled once with xNVSE's
  CompileExpression) is true. `matchBaseAnimGroup` on a base group's set answers every variant.
  A file is chosen with the game's random number (00aa5230) or in turn; aim/attack/throw up and
  down groups follow their base's variant. Polling compares the resolved set, not the file.
- `names.rs`: group from a file name via the exe's tables (011977d8 names, 01197798 move types,
  011977a8 hand types) and 005f38d0, else from the loaded file.
- Commands: SetWeaponAnimationPath (0x3921), SetActorAnimationPath (0x3922, now on the registry:
  no per-mod owner, a folder is one batch), kNVSEReset (0x3925).

Differences from kNVSE, decided here:

- kNVSE reads the folders on a thread of its own; the port reads them at DeferredInit itself.
- The user's choices of kNVSE's in-game menu (OverridePrefs: origin order, disabled origins and
  files) are not built: every origin has the same rank, so stacks are in registration order.
- BSA archives placed in the AnimGroupOverride folder are reported, not opened (kNVSE opens them
  itself with ArchiveManager::OpenArchive).
- A JSON folder's archived files come from the game's file finder (FileFinder::BuildFileList),
  which lists loose files too; they are registered again by the loose batch, which only moves
  them up, as kNVSE does with a file both archived and loose.
- A reload set's `_partial` and `_ammo_swap` files are left for the plain reload: which kind of
  reload the actor makes (kNVSE's ReloadKinds) is not tracked yet.
- The seam makes the animation its own BSAnimGroupSequence (AddAnimation's way) instead of taking
  the model's own sequence while unused; the keys played are the same.
- Conditions are asked on the thread that starts the group; kNVSE skips conditional sets on the
  game's background loading threads.
- Condition results are not cached for a frame (kNVSE's ClearResultCaches); a base group is not
  resolved twice.

Added with this step: CopyAnimationsToForm (0x3931, `Overrides::CopyForm` on the registry) and
GetDirectoryFiles (0x394D, the game's file finder 00afe420 with the archive types given, an
xNVSE array of the names). A GetDirectoryFiles path longer than the game's 0x104 buffer answers an
empty array, where kNVSE cuts it to 0x400.
