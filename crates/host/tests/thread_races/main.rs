// SPDX-License-Identifier: GPL-3.0-only
//! The thread-race row's tests in one test binary (docs/FIXES.md; docs/fork/TESTING.md, "Unit tests
//! and integration tests"): real OS threads with the row (`row`) and without it (`vanilla`), and the
//! stepped host's slice that ends inside the map lock (`stepped`). Each was a test binary of its own,
//! each linking the whole engine; each test still runs in a process of its own
//! (`in_own_process!`), since the helpers' pool is one per process.

#[macro_use]
#[path = "../../../../scripts/fork/own_process.rs"]
mod own_process;

mod row;
mod stepped;
mod support;
mod vanilla;
