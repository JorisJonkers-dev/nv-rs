### JohnnyGuitar sleep/wait click off the kernel lock
- Files: `crates/johnnyguitar/src/commands/fn_event/events.rs` (`sleep_wait_click`), `crates/johnnyguitar/src/commands/fn_event_tests.rs`
- Upstream approach: upstream main's built-in JohnnyGuitar NVSE calls the exe's sleep/wait click handler (`007c0220`) with the kernel lock held. With real threads, a wait that ends closes the menu and waits for background loads that need the lock, so the game froze (slaterain/nv-rs#1003). The fix is slaterain/nv-rs#1510 (pt3r), open upstream
- Fork approach: slaterain/nv-rs#1510 taken unchanged: the handler runs through `without_kernel_lock_mut_if_outermost`, as JIP's menu click does
- Decision: drop when upstream merges slaterain/nv-rs#1510 (its replay then applies as an empty change)
- Reason: a freeze at the end of a sleep or wait with JohnnyGuitar's events on
- Evidence: `fn_event_tests::sleep_wait_click_runs_the_exe_handler_without_the_kernel_lock`
