### Graphics settings follow the place
- Files: `viewer/src/main.rs` (one call of `host::fork_graphics::note_place` after `host::report_place::note` in the frame loop)
- Upstream approach: upstream has no graphics settings file and no layers by place; its frame loop calls `report_place::note` only for the F12 report (checked in `viewer/src/main.rs` at the base)
- Fork approach: between two of the game's frames the host compares the player's parent cell pointer with the last one; after a change, and only while the overlay is open or the settings have a world space, interior or cell layer, it reads the place (`report_place::read`) and hands it to the overlay's session, which applies the values resolved there when they changed
- Decision: keep; offer nothing (upstream has no graphics settings)
- Reason: ADR-0019's layers by place (`[worldspace.X]`, `[interior]`, `[cell.X]` in `nv-rs-graphics.toml`) were read and resolved but never applied while playing: nothing told the settings where the player was
- Evidence: `host::fork_graphics` tests `the_place_is_read_once_per_cell_and_only_while_it_matters`, `a_place_read_from_the_game_names_its_layers`; `d3d9-wgpu` test `the_values_follow_the_player_from_place_to_place`; `fork-gfx` test `layers_by_place_are_found_in_the_file_the_overrides_and_the_presets`
