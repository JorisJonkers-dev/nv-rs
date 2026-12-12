//! Fork-only: host's test files that need the player's game files (every test `#[ignore]`d, run by the private run,
//! scripts/fork/private_run.py) as one test binary, each file a module. Public CI builds them but runs none of their
//! tests; one binary links the host and the engine once instead of three times. The files are unchanged. Test names gain
//! the file as prefix; the private run selects a file's tests by that prefix.
#[path = "live_movement_capture.rs"]
mod live_movement_capture;
#[path = "live_player_move.rs"]
mod live_player_move;
#[path = "static_initializers.rs"]
mod static_initializers;
