### Virtual pad event node opened
- Files: `crates/engine-platform/src/xinput/linux/tests.rs` (`Virtual::make`)
- Upstream approach: upstream main's Linux pad tests wait until the virtual pad's `/dev/input/eventN` node exists. The kernel makes it `root:root 0600` and udev opens it to the user a little later, so three tests that open it at once fail for a user without root. The fix is slaterain/nv-rs#1468 (pt3r), open upstream
- Fork approach: slaterain/nv-rs#1468 taken unchanged: the tests wait until the node can be opened
- Decision: drop when upstream merges slaterain/nv-rs#1468 (its replay then applies as an empty change)
- Reason: `a_resync_reads_the_device_as_it_is`, `dropped_events_are_read_again_from_the_device` and `a_press_and_release_after_a_drop_read_released` fail on a Linux machine where `/dev/uinput` is given through a `uaccess` rule
- Evidence: slaterain/nv-rs#1468 (the node's mode and ACL at `make` and five tries later; 13 of 16 tests before, 16 after)
