// SPDX-License-Identifier: GPL-3.0-only
//! The `pipboy_menu` family: `InterfaceManager::IsInPipboyMenu` (`007178a0`,
//! the interface manager unit of `fallout/interface`, the translation in `engine-fallout-interface`), the
//! static that answers whether any of the five Pip-Boy menus is visible. It asks the interface
//! family's `Interface::IsMenuIdVisible` (`00702680`) in the exe's order and stops at the first yes.
//!
//! The family is off by default: it is a research family of one look-alike predicate, not a
//! subsystem, so the switch only turns it on when named.

use engine_core::typed::{Family, FamilyId, Threads};
use engine_core::{entry, AbiFn};

pub mod visible;

/// This family's bit: what each `typed_call!` of it would name.
pub const FAMILY: FamilyId = FamilyId::new(53);

/// `NV_TYPED=pipboy_menu`.
pub static PIPBOY_MENU: Family = Family {
    name: "pipboy_menu",
    id: FAMILY,
    past_gate: false,
    threads: Threads::Main,
    stage2: false,
    funcs,
};

/// The family's functions, by exe address.
#[rustfmt::skip]
fn funcs() -> Vec<(u32, AbiFn)> {
    vec![
        entry!(0x0071_78a0, visible::is_in_pipboy_menu() -> bool),
    ]
}
