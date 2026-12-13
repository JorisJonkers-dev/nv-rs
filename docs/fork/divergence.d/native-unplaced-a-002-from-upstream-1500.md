### The first unplaced unit's batch taken from slaterain/nv-rs#1500 before upstream merges it

- Files: the files of `.fork/allowed-divergence.d/native-unplaced-a-002-upstream-1500` and those of the earlier records' lists that #1500 changes too (upstream files), and `.fork/overlay-paths.d/native-unplaced-a-002-upstream-1500` (the files it adds)
- Upstream approach: slaterain/nv-rs#1500 (Simon Gies), open upstream, types batch unplaced-a-002 (97 functions) in the families that cover them (`dispatch` 18, `crt` 7, `magic` 14, `interface` 1, `extra_data` 6, `multibound` 3, `cell_refs` 6, `lockfree` 42), switches about 90 callers to `typed_call!`, adds a `typed_call!` arm for pushed words the callee does not read, and fixes two translations (`004424c0`'s return, `00406d90`'s rounding by the thread's control word)
- Fork approach: taken on top of the earlier imports (author dates kept). None of the 97 has a Tweaks row, an extender seam or a fork fix, so none joins `KEPT_ON_TRANSLATIONS`. The lock-free store keeps the constant its in-place path charges (`0044e370`). Cases of the fork's and the earlier imports' suites that stand in one of the 97 functions, and #1500's cases that stand in a function the fork types, name the family without them and go by address
- Decision: drop the entry and the overlay block when upstream merges slaterain/nv-rs#1500
- Reason: the batch native on the fork
- Evidence: the fork's CI runs every touched suite; the registered members of every family were compared before and after (none lost, 97 gained)
