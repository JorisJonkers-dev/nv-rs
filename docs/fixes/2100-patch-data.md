### Patch data

Data mods come as patch data (the maintainer, 2026-11-01): each author's change, kept as the record, the
field and the value in nv-rs's own table (`crates/host/data/patch_data.tsv`, read by
`crates/host/src/patch_data.rs`), applied to the player's own game files as they load. No game file ships;
each change belongs to a fixes row, so it is switched with that row and is off in vanilla, and each row
names who made the change.

- **No distant water under the Strip** (`NV_STRIP_LOD_WATER`): FalloutNV.esm's world space `0013b308`
  (`TheStripWorldNew`), whose `DATA` is 0x01, gets 0x10, "No LOD Water". The flag is the world space's
  `cFlags` bit 4 (+0x4c), and the exe reads it in one place: `004e4c80`, which makes the distant water
  (a temporary reference of the world's LOD water with a water shader, in a fade node) and turns the water
  system on, returns nothing when the current or the given world space has it. The Strip's distant water
  lies under its ground and is never seen. Applied after `TESWorldSpace::Load` (`00583560`, reached only
  through the form's vtable): the record loads as the original reads it, then the bit is set; a plugin that
  overrides the record later loads it again and gets the bit again. Credit: Aqua Performa's author found
  it (about 20 frames a second on the Strip on their machines); YUP, UPNVSE Plus and Tale of Two Wastelands
  3.3.3b ship the same flag. Not measured in nv-rs: the short route does not reach the Strip.
  VNV's and TBoT's `bForceHighDetailReflections=0` (water reflecting the distant world instead of drawing
  the scene a second time) changes the picture, so it is not part of this row; it is left to the
  maintainer as a preset choice.

Tested: `patch_data.rs`'s `the_table_reads_and_every_row_is_applied`, `the_strip_gets_no_lod_water` and
`the_load_in_both_modes` (the record's flags as loaded in vanilla, 0x11 for the Strip with the row, nothing
for another world space or another record type).

