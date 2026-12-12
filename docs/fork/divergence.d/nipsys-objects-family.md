### nipsys-objects-family

- Files: `crates/engine-typed/src/lib.rs`
- Upstream approach: the `NiParticle` object functions of native batch `gamebryo-044` (the particle system classes' class records, clones, comparisons, binary load and save, viewer strings, and the drag, drag field and colour modifiers' updates) stay translations; no upstream issue or open pull request claimed the batch on 2026-12-12.
- Fork approach: the fork-only family `nipsys_objects` (id 208, off by default) types them; `lib.rs` declares the module and lists the family (the families array grows by one).
- Decision: drop each fork body, and the family when it is empty, once upstream types the same addresses, as with the fork's other research families.
- Reason: the fork's porting lane types functions no upstream batch claims yet.
- Evidence: `crates/engine/tests/typed_nipsys_objects.rs`.
