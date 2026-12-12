// SPDX-License-Identifier: GPL-3.0-only
//! The window layer's tests that need a display, in one test binary (docs/fork/TESTING.md, "Unit
//! tests and integration tests"): the monitor query and windows on one event loop (`one_loop`), the
//! window after it is made (`window_state`), the borderless full screen (`full_screen`) and the run's
//! own small window (`run_window`). Each was a test binary of its own; winit makes one event loop per
//! process and the display choice is read before it starts, so each test still runs in a process of
//! its own (`in_own_process!`). They skip unless `NV_WINDOW_SMOKE=1` (the Xvfb job,
//! .github/workflows/fork-window-smoke.yml). `macos_window` (no libtest harness) stays separate.

// Every test here is for X11; elsewhere the binary holds no test.
#[cfg(all(unix, not(target_os = "macos")))]
#[macro_use]
#[path = "../../../../scripts/fork/own_process.rs"]
mod own_process;

mod full_screen;
mod one_loop;
mod run_window;
mod window_state;
