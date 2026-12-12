### The splat multiply keeps MULPS's NaNs on every processor
- Files: `crates/engine-fallout-env/src/units/unplaced/run_006271b0.rs`
- Upstream approach: the translation of `00627920` (`hkVector4::mul4` by an `hkSimdReal`, `MULPS`) multiplies the four lanes with the host's `*`. On x86-64 that is `MULSS` and gives the exe's NaNs; on aarch64 `0 * inf` gives `0x7fc00000` where `MULPS` gives the default NaN `0xffc00000`, and a signalling NaN wins over a quiet one in either operand
- Fork approach: the lanes go through `engine_core::sse::mulps(factor, value)`, the operand order the typed `area_bound::scale_by` uses, so the translation gives `MULPS`'s NaN on every processor
- Decision: keep; drop when upstream's translation uses `sse::mulps` (or another way to the SSE NaN rules)
- Reason: the splat multiply scales velocities and impulses the game stores (thrown bodies under trees, projectiles, telekinesis); a positive NaN on ARM is a different value from the game's, and the translation is the fallback and the comparison target of the typed function
- Evidence: on macOS arm64, `typed_trees`'s `area_bound_scale_by`, `contacts_update` and `contacts_update_rounding` differed (translation `0x7fc00000`, typed `0xffc00000`); they pass with this change, and the unit test `splat_multiply_gives_the_sse_nans` fails without it on aarch64
