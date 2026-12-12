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

/// A test's shape applied in its `Diff::new(..)` chain, so each test reads
/// `Diff::new(entry!(..)).then(shape).run().assert_same()`.
pub(crate) trait Then {
    /// `shape(self)`.
    fn then(
        self,
        shape: impl FnOnce(engine_core::typed::diff::Diff) -> engine_core::typed::diff::Diff,
    ) -> engine_core::typed::diff::Diff;
}

impl Then for engine_core::typed::diff::Diff {
    fn then(
        self,
        shape: impl FnOnce(engine_core::typed::diff::Diff) -> engine_core::typed::diff::Diff,
    ) -> engine_core::typed::diff::Diff {
        shape(self)
    }
}
