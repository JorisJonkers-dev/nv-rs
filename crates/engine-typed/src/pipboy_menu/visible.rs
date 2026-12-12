// SPDX-License-Identifier: GPL-3.0-only
//! The function at `007178a0`: whether a Pip-Boy menu is visible.

use crate::interface::interface_cpp::interface_is_menu_id_visible;
use crate::interface::FAMILY as INTERFACE;
use engine_core::{typed_call, Engine};

/// The menus the Pip-Boy shows, in the order the exe asks.
const MENUS: [i32; 5] = [0x3eb, 0x3ea, 0x40b, 0x425, 0x3ff];

// Typed from 007178a0
/// True when any of the menus `0x3eb`, `0x3ea`, `0x40b`, `0x425` and `0x3ff` is visible
/// (`Interface::IsMenuIdVisible(id, 0)`), asked in that order and no further than the first yes.
pub fn is_in_pipboy_menu(e: &mut Engine) -> bool {
    for id in MENUS {
        let visible = typed_call!(
            INTERFACE,
            0x0070_2680,
            interface_is_menu_id_visible(e, id, 0)
        );
        if visible != 0 {
            return true;
        }
    }
    false
}
