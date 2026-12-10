### facegen-lock-thread-races

- Files: `crates/engine-typed/src/facegen/manager.rs`, `crates/engine/tests/typed_facegen_manager.rs`
- Upstream approach: the face-gen family (slaterain/nv-rs#1490) types the face generation lock's take (`00652140`), try (`00652160`) and release (`00652190`), and the manager's bodies `typed_call!` them.
- Fork approach: the fork's thread races fix (nv-rs#414, in the fixes preset) registers its own functions at those three addresses (`crates/engine-core/data/overridable.tsv`). A family on by default may not hold an overridable address, because the fix's registration turns the family's direct calls off for the run (`no_family_past_its_gate_holds_an_overridable_address`). So the family holds no body for the three, and the manager calls the lock by address.
- Decision: keep while the thread races fix replaces the face generation lock.
- Reason: nv-rs#414; found by the sync to `0b057a66`.
- Evidence: `no_family_past_its_gate_holds_an_overridable_address`, `overridable_addresses_are_called_by_address`, `crates/engine/tests/typed_facegen_manager.rs`.
