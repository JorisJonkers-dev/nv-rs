// SPDX-License-Identifier: GPL-3.0-only
use super::*;

fn v(names: &[&str]) -> Vec<Vec<u8>> {
    names.iter().map(|n| n.as_bytes().to_vec()).collect()
}

#[test]
fn the_stem_is_between_the_last_separator_and_the_last_dot() {
    assert_eq!(stem(b"a\\_male\\Idle_Order_1.kf"), b"Idle_Order_1");
    assert_eq!(stem(b"a/b/c.d.kf"), b"c.d");
    assert_eq!(stem(b"nofolder.kf"), b"", "no separator");
    assert_eq!(stem(b"a\\noext"), b"", "no dot");
    assert_eq!(extension(b"a\\b.KF"), b".KF");
    assert_eq!(extension(b"a\\b"), b"");
}

/// `pa`, a move type, then `mt` or a hand type come off before the group name is looked up; the
/// name is cut at its first `_` and space and found without case.
#[test]
fn a_file_name_says_its_group() {
    let groups = v(&["Idle", "DynamicIdle", "SpecialIdle", "Forward"]);
    let moves = v(&["Sneak", "Swim", "Fly"]);
    let hands = v(&["H2H", "1HM", "2HM", "1HP"]);
    let id =
        |name: &str| simple_group_id(base_group_name(name.as_bytes(), &moves, &hands), &groups);
    assert_eq!(id("1HPforward"), 3);
    assert_eq!(id("pa1HPForward_order_2"), 3);
    assert_eq!(id("Sneakmtidle"), 0);
    assert_eq!(id("idle variant"), 0);
    assert_eq!(
        id("1hpforward"),
        group::INVALID,
        "the hand type is compared with case"
    );
    assert_eq!(id("jump"), group::INVALID);
}

#[test]
fn custom_groups_base_paths_and_folder_conditions() {
    assert_eq!(custom_group(b"x\\_male\\idle__wave.kf"), b"wave");
    assert_eq!(custom_group(b"x\\_male\\idle__.kf"), b"");
    assert_eq!(base_path(b"x\\_1stPerson\\a.kf"), b"x\\_1stPerson");
    assert_eq!(base_path(b"x\\_male\\a.kf"), b"x\\_male");
    assert_eq!(base_path(b"x\\a.kf"), b"");
    assert_eq!(
        folder_condition(b"x\\_male\\mod2\\a.kf"),
        FolderCondition::Mod2
    );
    assert_eq!(
        folder_condition(b"x\\_male\\female\\a.kf"),
        FolderCondition::Female
    );
    assert_eq!(folder_condition(b"x\\_male\\a.kf"), FolderCondition::None);
}

#[test]
fn start_and_stop_files_are_transitions_of_gaits_and_aim_is_only() {
    assert_eq!(
        transition(b"x\\_male\\forward_start.kf", 0x0303),
        Transition::Start
    );
    assert_eq!(
        transition(b"x\\_male\\aimis_stop.kf", 0x0414),
        Transition::Stop
    );
    assert_eq!(
        transition(b"x\\_male\\equip_start.kf", 0x0418),
        Transition::None
    );
}

/// `strtoul` base 16 over the whole text.
#[test]
fn form_ids_are_read_as_strtoul_reads_them() {
    assert_eq!(hex_to_int(b"00ABC"), 0xabc);
    assert_eq!(hex_to_int(b"0x10"), 0x10);
    assert_eq!(hex_to_int(b" 1f"), 0x1f);
    assert_eq!(hex_to_int(b"12g"), u32::MAX, "not the whole text");
    assert_eq!(hex_to_int(b"zz"), u32::MAX);
    assert_eq!(hex_to_int(b""), 0, "an empty text is read whole");
    assert_eq!(hex_to_int(b"1ffffffff"), u32::MAX, "past 32 bits");
}
