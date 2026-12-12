// SPDX-License-Identifier: GPL-3.0-only
//! The differential test of the `pipboy_menu` family's one predicate against its translation
//! (`InterfaceManager::IsInPipboyMenu`, `007178a0`): any of five menus visible. The visibility
//! getter `00702680` is a stand-in on both sides that answers yes for the menus the case picks
//! (none, each one alone, two of them, all, and an answer with only high bits set), so a typed
//! version that asked in another order, stopped late or took a wrong id would differ in its calls.
//! The interface family's own suite covers the getter, so it goes by address here.

use engine as _;
use engine_core::prelude::*;
use engine_core::typed::diff::{Case, Diff, Input};
use engine_typed::pipboy_menu::{self, visible};

const VISIBLE: u32 = 0x0070_2680;
/// Where the stand-in reads the set of menus that answer yes.
const MASK_AT: u32 = 0x0300_0000;

/// The menus' bit in the case's mask: `0x3eb`, `0x3ea`, `0x40b`, `0x425`, `0x3ff`, bits 0 to 4.
const MASKS: &[u32] = &[0, 1, 2, 4, 8, 16, 3, 24, 31, 0x20];

/// `007178a0`: whether any Pip-Boy menu is visible.
#[test]
fn is_in_pipboy_menu() {
    Diff::new(entry!(0x0071_78a0, visible::is_in_pipboy_menu() -> bool))
        .family(&pipboy_menu::PIPBOY_MENU)
        .goes_by_address(&[VISIBLE])
        .inputs(&[Input::Of(MASKS)])
        .setup(|e, case: &Case| {
            e.map(MASK_AT, 0x1000);
            e.mem.set_u32(MASK_AT, case.word(0));
            e.register(VISIBLE, |e, a| {
                let bit = match a[0] {
                    0x3eb => 0,
                    0x3ea => 1,
                    0x40b => 2,
                    0x425 => 3,
                    0x3ff => 4,
                    _ => 5,
                };
                let yes = e.mem.u32(MASK_AT) >> bit & 1;
                Ret {
                    eax: if yes == 1 { 0x0100 } else { 0 },
                    ..Ret::default()
                }
            });
            vec![]
        })
        .run()
        .assert_same();
}
