// SPDX-License-Identifier: GPL-3.0-only
//! The differential tests of the `nipsys_objects` family (batch gamebryo-044,
//! `engine_typed::nipsys_objects`) against their translations in `engine-gamebryo`'s
//! `units/niparticle`, in one test program: each module is one class or group of classes with its
//! own world, and compares every registered address of it.

use engine as _;

#[path = "typed_nipsys_objects/color_modifier.rs"]
mod color_modifier;
#[path = "typed_nipsys_objects/controllers.rs"]
mod controllers;
#[path = "typed_nipsys_objects/ctlr_data.rs"]
mod ctlr_data;
#[path = "typed_nipsys_objects/data.rs"]
mod data;
#[path = "typed_nipsys_objects/drag_field_modifier.rs"]
mod drag_field_modifier;
#[path = "typed_nipsys_objects/drag_modifier.rs"]
mod drag_modifier;
#[path = "typed_nipsys_objects/emitters.rs"]
mod emitters;
