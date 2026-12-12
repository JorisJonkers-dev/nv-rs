// SPDX-License-Identifier: GPL-3.0-only
//! The differential tests of the `nimain_data` family (batch gamebryo-038,
//! `engine_typed::nimain_data`) against their translations in `engine-gamebryo`'s `units/nimain`, in
//! one test program: each module is one class or source unit with its own world, and compares every
//! registered address of it.

use engine as _;

#[path = "typed_nimain_data/extra_data.rs"]
mod extra_data;
#[path = "typed_nimain_data/misc.rs"]
mod misc;
#[path = "typed_nimain_data/properties.rs"]
mod properties;
#[path = "typed_nimain_data/tri_shape.rs"]
mod tri_shape;
#[path = "typed_nimain_data/tri_strips.rs"]
mod tri_strips;
#[path = "typed_nimain_data/viewer_strings.rs"]
mod viewer_strings;
