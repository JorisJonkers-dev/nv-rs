# kNVSE: sources

kNVSE Animation Plugin (`kNVSE.dll`, korri123; Nexus newvegas/71336). Its repository states no
licence. Issue: nv-rs#1418. Rules: [README.md](README.md).

## Interface (facts)

Opcode base `0x3920`. The GECK Wiki's category "Functions (kNVSE)" lists 29 commands: ActivateAnim,
AddAnimTextKey, AllowAttack, BlendToAnim, BlendToAnimFromPose, CanFireWeapon, CopyAnimationsToForm,
CrossFadeAnims, DeactivateAnim, ForceFireWeapon, ForcePlayIdle, ForceStopIdle, GetActiveAnims,
GetAnimCurrentTime, GetAnimationAttributes, GetAnimationsByAnimGroup, GetGlobalAnimTime,
GetPlayingAnimBySequenceType, GetPlayingAnimSequencePaths, IsAnimPlayingAlt, IsAnimSequencePlaying,
PlayAnimationPath, SetActorAnimationPath, SetAnimAdditive, SetAnimCurrentTime, SetAnimTextKeys,
SetAnimWeight, SetGlobalAnimTime, SetWeaponAnimationPath.

## Sources

| Source | Address | Saved copy (`docs/sources/`) | Licence | Covers |
|---|---|---|---|---|
| GECK Wiki, "Functions (kNVSE)" and one page per command | https://geckwiki.com/index.php?title=Category:Functions_(kNVSE) | `geckwiki/KNVSE_Plugin.md`, `geckwiki/<Command>.md` | non-commercial | syntax, parameters, results |
| Nexus: description, changelog | https://www.nexusmods.com/newvegas/mods/71336 | `nexusmods-com/kNVSE.md`, `kNVSE_LOGS.md` | all rights reserved | the animation folder rules, features by version |
| Repository README | https://github.com/korri123/kNVSE/blob/master/README.md | `github/korri123_kNVSE_blob_master_README.md.md` | none stated | overview (prose only; never the code) |
| Animation mods that use it | the player's installed mods | | the mods' | the folders, files and commands they rely on |

## Saved on 2026-12-14

From the archive's `docs/sources/TO-FETCH.md` (nv-linux), rows 8 and 9; all are now saved.

- `nexusmods-com/kNVSE_DOCS.md`: the Nexus docs tab, with the animation folder rules (`AnimGroupOverride`,
  per actor, per weapon). It links no articles. Licence: not stated (Nexus), so paraphrase and cite.
- `geckwiki/Category_Functions_(kNVSE).md`: the GECK Wiki's kNVSE function category, where the "KNVSE"
  redirects land. GECK Wiki licence: non-commercial.
- `geckwiki/Engine_Bugs_(Fallout_New_Vegas).md` (its "In kNVSE" section) and
  `geckwiki/Packing_Assets_in_BSA_Tutorial.md` (the KF packing rule), both saved again.
