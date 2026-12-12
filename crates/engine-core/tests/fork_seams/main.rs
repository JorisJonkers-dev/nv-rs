// SPDX-License-Identifier: GPL-3.0-only
//! The fork's `engine-core` integration tests in one test binary (docs/fork/TESTING.md, "Unit tests
//! and integration tests"): the job seams on helper threads (Havok's step, the late AI tasks, the
//! loader and garbage collector jobs, the scene jobs) and the `bhk` source scan. Each module was a
//! test binary of its own; a test whose helper is one per process runs in a process of its own
//! (`in_own_process!`), so one link serves them all.

#[macro_use]
#[path = "../../../../scripts/fork/own_process.rs"]
mod own_process;

engine_core::assemble!();

mod bhk_seam;
mod bhk_thread_stepped;
mod job_handoff_stress;
mod late_ai_real;
mod late_ai_stepped;
mod loader_job_stepped;
mod scene_jobs_real;
mod scene_jobs_stepped;
