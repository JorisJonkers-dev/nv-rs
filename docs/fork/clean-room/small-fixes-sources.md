# The fixes learned from other plugins: sources

Own versions under ADR-0023 section 4. Issue: nv-rs#1417. Rules: [README.md](README.md).

| Fix (row) | Plugin | Sources | Licence | Saved copy (`docs/sources/`) |
|---|---|---|---|---|
| V.A.T.S. waits only for the camera (`NV_VATS_LAG`) | VATS Lag Fix (lStewieAl), Nexus newvegas/84823 | the Viva New Vegas and Best of Times guides: hit chances in V.A.T.S. can take one to two seconds to show | not stated | `viva-new-vegas/bugfix.html.md`, `best-of-times/essentials.html.md` |
| Causes keep no witness lists (`NV_ACTOR_CAUSE`) | ActorCause Save Bloat Fix (lStewieAl), Nexus newvegas/80666 | the same guides: saves grow through actors detecting the player; the fix makes them 15 to 30 % smaller | not stated | the same |
| Radio song lengths (`NV_RADIO_LENGTHS`) | Psycho (acidpointer) | design notes in its repository: `docs/radio_music_transition_contract.md`, `docs/radio_scan_hitch_evidence.md` | none stated (prose only; never the code) | read on GitHub |
| Thread races, the editor-marker pass (`NV_THREAD_RACES`) | Psycho | `docs/model_postprocess_serialization_engine_fix.md` in its repository | none stated (prose only) | read on GitHub |

## Saved on 2026-12-14

From the archive's `docs/sources/TO-FETCH.md` (nv-linux), rows 4 to 7; all are now saved. Licence of each:
not stated (Nexus), so paraphrase and cite.

- VATS Lag Fix: `nexusmods-com/VATS_Lag_Fix.md`, `VATS_Lag_Fix_LOGS.md`, `VATS_Lag_Fix_POSTS.md`.
- ActorCause Save Bloat Fix: `nexusmods-com/ActorCause_Save_Bloat_Fix.md`, `ActorCause_Save_Bloat_Fix_LOGS.md`,
  `ActorCause_Save_Bloat_Fix_POSTS.md`.
- The Fallout 4 port: `nexusmods-com/ActorCause_Save_Bloat_Fix_Fallout_4.md`. Mod 91565 is now the
  "Mentats - F4SE" collection; its description has an ActorCause Save Bloat Fix section.
- ActorCause Save Debloater: `nexusmods-com/ActorCause_Save_Debloater.md`, `ActorCause_Save_Debloater_POSTS.md`.
