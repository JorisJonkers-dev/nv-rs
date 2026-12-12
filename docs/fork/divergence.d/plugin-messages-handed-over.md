### xNVSE's frame, reference, cell and form load messages, handed over to the main thread
- Files: `crates/nvse/src/handover.rs`, `crates/nvse/src/handover_tests.rs`, `crates/nvse/src/plugins.rs`, `crates/nvse/src/tick.rs`, `crates/nvse/src/call_sites.rs`, `crates/nvse/src/lib.rs`, `crates/engine-core/src/extend.rs`, `crates/engine-fallout-misc/src/units/fallout_misc/bgssaveloadgame.rs`, `crates/engine-fallout-misc/src/units/fallout_misc/main.rs`, `crates/engine-fallout-cell/src/units/fallout_shared/tesobjectrefr_p4.rs`
- Upstream approach: upstream sends plugins none of xNVSE's messages `OnFramePresent` (24) and `OnRefSet3D` to `OnNonPersistentFormUnload` (26 to 32); `LoadForm`, `UnloadForm` and `Main::Swap` have no seam there
- Fork approach: the seams send the messages with xNVSE's data (`nvse::handover`); raised on the main thread a message goes out at once, raised on another thread (a loading thread) it is queued with its data and delivered on the main thread at the next main loop tick, because a listener may be plugin code, which runs only on the main thread. The loading screen's present (`DisplayFrameHook<true>`, 0x7147C4) is not wired yet
- Decision: keep
- Reason: plugins that listen to these messages hear them; the hand-over keeps plugin code on one thread
- Evidence: the `handover` tests in `crates/nvse` (one with real threads)
