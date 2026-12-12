// SPDX-License-Identifier: GPL-3.0-only
//! Tests of built xNVSE commands that the crate's own tests (files upstream owns) do not run: each
//! calls the command through its opcode's record, as `EvaluateLine` does, and checks its answer or
//! its effect, so the coverage catalogue can tag it (`.fork/catalogue/covers.d/xnvse_fork.tsv`).
//! Fork-owned files, kept out of upstream's test files (docs/fork/divergence.d/xnvse-command-tests.md).

mod console_tests;
mod flow_tests;
mod forms_tests;
mod invref_tests;
mod math_tests;
