// SPDX-License-Identifier: GPL-3.0-only
//! Fork-only: the test files the upstream pull requests taken after slaterain/nv-rs#1501 add (#1507 on), run in the
//! job "typed native code from the sync to 0b057a66, part 2" (.fork/components.toml), as one test binary, each file a
//! module, as fork_typed_native_4 does for #1501's. The files are upstream's. Test names gain the file as prefix.
#![allow(clippy::duplicate_mod)]
#[path = "typed_ai_combat_threat_map.rs"]
mod typed_ai_combat_threat_map;
#[path = "typed_ai_combat_utilities.rs"]
mod typed_ai_combat_utilities;
#[path = "typed_animation_idles.rs"]
// Its world names five addresses no case of this binary reads.
#[allow(dead_code)]
mod typed_animation_idles;
#[path = "typed_forms_region.rs"]
mod typed_forms_region;
#[path = "typed_forms_shared_a.rs"]
mod typed_forms_shared_a;
#[path = "typed_forms_shared_b.rs"]
mod typed_forms_shared_b;
#[path = "typed_forms_shared_c.rs"]
mod typed_forms_shared_c;
#[path = "typed_game_sound.rs"]
mod typed_game_sound;
