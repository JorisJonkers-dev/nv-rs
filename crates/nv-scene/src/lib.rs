// SPDX-License-Identifier: GPL-3.0-only
//! Scene capture (nv-rs#479): go to a named place in a frozen world and write one frame as a
//! picture. This crate is the pure part: the place file and the request the engine reads at start.
//! The engine's side is `fork-scene-run`; both are described in `docs/fork/SCENE.md`.

pub mod bench;
pub mod diff;
pub mod guard;
pub mod json_lite;
pub mod matrix;
pub mod places;
pub mod png;
pub mod replay;
pub mod request;
pub mod routes;
pub mod smoke;
pub mod stage;
pub mod tool;

pub use places::{aim, cell_of, look_pass_pose, look_pose, path_point, Camera, Place, PlaceFile};
pub use request::Request;
pub use routes::{Route, RouteEnd};
