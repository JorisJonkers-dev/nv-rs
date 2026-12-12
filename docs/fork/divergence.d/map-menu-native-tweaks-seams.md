### Tweaks' map menu seams in the native UpdatePlayingSounds
- Files: `crates/engine-typed/src/interface/map_menu_p3.rs`, `crates/engine/tests/typed_interface.rs`
- Upstream approach: `MapMenu::UpdatePlayingSounds` (`0079a660`) is native since slaterain/nv-rs#1233, without lStewieAl's Tweaks (upstream took the built-in Tweaks out, slaterain/nv-rs#1023)
- Fork approach: the native body carries the two rows the fork's translation has: S0208 (`MAP_KEEPS_RADIO_VOLUME`, `0x79A750`: no radio volume set when no sound is valid) and S0182 (`HOLOTAPE_EMPTY_SUBTITLE`, `0079a868`, `0079aaeb`: no pop of an empty subtitle array). With both rows off the body is upstream's
- Decision: keep while the fork keeps Tweaks built in (record of the sync to `318b0322`, nv-rs#874)
- Reason: with the native family on (its default) the translation's seams would no longer run, and the two rows would silently stop working
- Evidence: `map_menu_update_playing_sounds_tweaks_diff` (the native body against the translation in the map worlds with both rows on); upstream's `map_menu_update_playing_sounds_diff` with them off
