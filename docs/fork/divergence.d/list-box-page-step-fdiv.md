### The list box page step divides as the x87's FDIV on every processor
- Files: `crates/engine-fallout-interface/src/units/fallout_interface/menumanager.rs`
- Upstream approach: the translation's `list_box_page_step` (`ListBox<T>::GetHighlightTarget`'s page step) divides the container's height by its `"_scroll_delta"` with the host's `/`. On x86-64 `0 / 0` gives the indefinite `0xffc00000`, as the exe's `FDIV` does; on aarch64 it gives `0x7fc00000`
- Fork approach: the division is `engine_core::x87::x87_div`, as the same file's scroll delta already is, so `0 / 0` gives the indefinite on every processor
- Decision: keep; drop when upstream's translation divides through the x87 helpers
- Reason: the step goes to `004bd510` and `_ftol2`; a positive NaN on ARM is a different value from the game's, and the translation is the fallback and the comparison target of the typed function
- Evidence: on macOS arm64, `typed_interface`'s seven `list_box_*_get_highlight_target` Diffs differed (translation `0x7fc00000`, typed `0xffc00000`); they pass with this change, and the unit test `list_box_page_step_of_zero_over_zero_is_the_indefinite` fails without it on aarch64
