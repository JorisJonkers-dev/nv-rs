// SPDX-License-Identifier: GPL-3.0-only
//! The differential tests of the `nimain_data` family (batch gamebryo-038,
//! `engine_typed::nimain_data`) against their translations in `engine-gamebryo`'s `units/nimain`, in
//! one test program: each module is one class or source unit with its own world, and compares every
//! registered address of it.

use engine as _;

#[path = "typed_nimain_data/misc.rs"]
mod misc;
#[path = "typed_nimain_data/viewer_strings.rs"]
mod viewer_strings;
