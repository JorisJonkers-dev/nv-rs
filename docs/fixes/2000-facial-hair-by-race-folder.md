### Facial hair by race folder

The maintainer asked for this for a plugin that adds a playable race with its own refitted beards.

**What the original does.** The character menu (`RaceSexMenu`) builds its facial hair list once, in
`_Create` (`007acb60`). It adds an entry for every head part in the data handler's list whose playable
bit is set; `005e7a60` tests only that bit. Nothing in a head part names a race, so every race is offered
every playable part, and a plugin cannot change that.

When the race or sex changes in the menu (`DoClick`, `007adce0`), the game applies the race's first face
preset (`ChooseDefaultPreset`). `00603790` empties the player's head parts and copies the preset's. The
game then marks the hair and eye lists to be built again (`007b1ca0`), but never the facial hair list.
The list has no "none" entry: clicking the worn part again takes it off.

**What the row does.** It acts only for a race that brought its own facial hair. That means a race whose
head model for the chosen sex lies in a directory of its own, with at least one playable head part under
that directory (subdirectories included). For example, a head at `Characters\AlexsCan\Head.nif` and a beard
at `Characters\AlexsCan\FacialHair\Beard.nif`.

A directory of its own is any directory except these, and except any directory that holds one of them
(`characters\` itself, or the top):

- `characters\head\`, where every race's head lives in FalloutNV.esm, its DLCs and the add-on packs;
- `characters\hair\`, where every head part and hair lives;
- `characters\_male\`, where the bodies live.

Such a race owns its head's directory and is offered exactly the parts under it. Every other race is
offered every playable part except those under a directory some race owns. "Every other race" covers:

- a race of the game's;
- a race that keeps a head of its own but no parts there;
- the other sex of a race that changed only one of its heads;
- a plugin that moves the game's races' heads into a folder of its own.

When owned directories nest (two races in one mod's folder), a part goes with the longest directory it
lies under.

A part with no model of its own is built from other parts: the game's `BeardMix` parts are made of the
parts their `HNAM` chunks name. Such a part is handled this way:

- If it combines one race's parts, and every other part it combines lies in the game's directories, it
  is that race's.
- If it combines parts of two races, or a race's part with another plugin's, no race is offered it.
- Otherwise it is offered as in the original.

Paths are compared ignoring case and treating either slash the same, and a leading `meshes\` is allowed.
Nothing is needed in the plugin. **A race's parts are kept to it only when they sit under its head's own
directory.** Parts anywhere else (in `Characters\Hair\MyRace\`, for example) are offered to every race,
as in the original. So the row never offers a race less than the original would, unless that race
brought parts of its own.

`_Create` builds the list this way (`race_sex_menu_create_contents_facial_hair_by_race`). After a click
that changes the race or sex (`race_sex_menu_do_click_facial_hair_by_race`), the row does three things:

- If the parts offered for the new choice differ from the list's, it empties the list (`007b45b0`) and
  adds the new entries.
- It takes off any worn playable part that the new choice is not offered, and redraws the head
  (`007b1e70` with reset and apply, as after a facial hair click). The worn part can be the race's
  preset's beard. Eyebrows and other parts that are not playable stay; the list never shows them.
- If either happened, it marks the worn part's entry (`007b40d0`).

The filtered `_Create` also takes off a worn part the race is not offered: in the barber or the surgeon,
a saved character can wear another race's beard. So does the face preset slider (option `0x18`,
`SliderRelease`, `007b4b50`), right after the preset's head parts are copied (`00603790`) and before that
branch's own redraw and list marks: a race's presets often wear the game's beards. Without this the
filtered list would leave such a part on the head with no entry to take it off; in the original every
playable part has an entry. These are all the places the menu writes the character's head parts: the race
and sex click, the preset slider (dragged, or stepped with its arrows, `007b4930`), the facial hair click
(which adds only a listed part), and `Randomize` (`00601830`), which changes only the face shape and
leaves the head parts alone.

`Create` (`007ac730`) calls `_Create` by address now, and the slider's arrows (`007b4930`) call
`SliderRelease` by address, so the row applies there. `ChooseDefaultPreset` still calls `SliderRelease`
itself; it runs only from the race and sex click, whose own take-off follows it.

For the game's own data no race owns a directory. The list is the original's, entry for entry, and a race
or sex click leaves the list, its marked entry and the worn parts exactly as the original does. In the
original game a plugin's parts still appear for every race: this is an nv-rs fix, not something the
plugin can do there.

Tested in `racesexmenu.rs`:

- `the_games_own_paths_belong_to_no_race`: every head and head part model path of the game's records.
- `the_games_own_data_keeps_the_original_list`
- `a_click_with_the_games_own_data_leaves_the_list_alone`
- `a_race_with_its_own_parts_is_offered_only_them`
- `a_game_race_no_longer_sees_another_races_parts`
- `only_the_chosen_sexs_head_counts`
- `a_race_whose_head_folder_holds_no_parts_keeps_the_games_list`
- `parts_outside_the_heads_directory_stay_as_the_original`
- `nested_race_directories_keep_their_own_parts`
- `a_part_with_no_model_follows_the_parts_it_combines`
- `a_part_that_is_not_playable_is_never_offered`
- `a_race_change_builds_the_list_again`
- `a_sex_change_builds_the_list_for_the_new_sex`
- `a_race_change_takes_off_a_part_the_race_is_not_offered`
- `create_takes_off_a_worn_part_the_race_is_not_offered`
- `a_face_preset_takes_off_a_part_the_race_is_not_offered`
- `the_worn_list_is_walked_past_a_node_with_no_part`
- `a_mix_with_a_race_below_a_game_directory_is_nobodys`
- `a_model_path_gives_its_directory`

