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

## Still needed (ask the owner)

Listed in the archive's `docs/sources/TO-FETCH.md` (nv-linux), rows 8 and 9.

- The Nexus documentation and articles tabs, if any: https://www.nexusmods.com/newvegas/mods/71336?tab=docs.
