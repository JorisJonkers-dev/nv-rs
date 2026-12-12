### The face skip's kept reshapes by run
- Files: `crates/engine-core/src/units/platform.rs` (`on_run_end`), `crates/engine-typed/src/facegen/apply.rs` (`skip::KEPT`, `forget_run`)
- Upstream approach: the kept reshapes of at most eight runs; the ninth run to reshape a face drops the oldest run's, whether that run still goes on or not
- Fork approach: a run's kept reshapes stay until its kernel is freed (`on_run_end`), with no limit on runs; a run whose kernel lives for good (real threads, the game) keeps its own as before
- Decision: keep; offer upstream
- Reason: in a test binary other tests' engines are runs too, so a long test's run lost its kept arrays in the middle and the next pass reshaped a face the test expected skipped (`typed_facegen_pass::facegen_skip_gives_the_same_vertices`, nv-rs#1265)
- Evidence: `facegen::apply::skip::tests::a_runs_kept_reshapes_last_as_long_as_the_run`
