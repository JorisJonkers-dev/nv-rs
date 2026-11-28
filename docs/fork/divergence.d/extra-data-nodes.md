### extra-data-nodes

- Files: `crates/engine-typed/src/extra_data/mod.rs`
- Upstream approach: the extra data node classes (`BSExtraData` subclasses) are handled by their translations.
- Fork approach: the family `extradata` registers typed bodies for the node classes' constructors, destructors, `Compare`, `Copy`, `InitItem` and accessors whose differential case passes (`nodes::registered`); the rest stay on their translations (`nodes::LEFT_ON_TRANSLATIONS`). Since the sync to `7d22c34e` upstream types 116 of the same constructors, destructors and `Compare`s (`extra_data/objects.rs`, slaterain/nv-rs#1226); `funcs` registers the fork's node body only at an address upstream's entries do not take, so upstream's body is the one at the 107 addresses both have.
- Decision: keep while the fork moves families out of guest memory ahead of upstream; drop each fork body whose address upstream also types.
- Reason: nv-rs#952 (parent nv-rs#916).
- Evidence: `crates/engine/tests/typed_extra_nodes.rs`.
