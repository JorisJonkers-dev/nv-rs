### forms-array-moved

- Files: `crates/engine-core/src/typed/mod.rs`, `crates/engine-typed/src/forms/mod.rs`, `crates/engine-typed/src/lib.rs`, `crates/engine-typed/src/forms/tesform.rs`, `crates/engine-fallout-pathfinding/src/units/fallout_shared_pathfinding/navmeshinfomap.rs`, `docs/ENGINE_CRATE.md`, `crates/engine-typed/src/scene/mod.rs`, `crates/engine-typed/src/scene/containers.rs`, `crates/engine/tests/typed_scene_containers.rs`
- Upstream approach: the form registry array (`011c54c4`) is a guest `NiTLargeArray` handled by the translations of the large-array bodies; the forms family is stage 1 only.
- Fork approach: a family of its own, `formarray`, has a stage-2 form for that one array (`formarray:dual`, `formarray:moved`, `formarray:freed`): its element block lives in the slab, the object stays a K1 stub, and the large-array bodies it shares (`004705e0`, `004701d0`, `00470110`, `00470140`, `00486b80`, `0061bd20`, `00863db0`, `00864240`, `00864280`) are typed in the family. The nav mesh count reads the array's slot through `form_array::slot`. Since the sync to `0b057a66` upstream's `scene` family types `00470110`, `00470140` and `00486b80` too; the fork leaves them to `formarray`, and the scene's deleting destructor and the form list's add and removal call them by address.
- Decision: keep while the fork moves families out of guest memory ahead of upstream.
- Reason: nv-rs#951 (parent nv-rs#916), first step.
- Evidence: `crates/engine/tests/typed_form_array.rs`.
- Family number: 55 since the sync to `66660ef1` (it was 48, which upstream's `game_update` family takes, slaterain/nv-rs#1265; a fork-only family keeps to the numbers above 54 so that upstream's next ones do not clash).
