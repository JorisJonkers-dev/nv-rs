<!-- SPDX-License-Identifier: GPL-3.0-only -->
# The memo check

A memo keeps an answer and gives it again while its key is the same. If the key leaves out something the answer
depends on, the memo gives an old answer and nothing else looks wrong. The world-view product's key left out the world
origin, which follows the camera. While the player walked or jumped without turning, parts of objects stayed at their
old place on the screen, then snapped back.

## The check

With the check on, a memo makes its answer again whenever it would give a kept one. If the two differ, that is an
**error** in the log, with the memo, the mesh part when its name can be read, how many words differ and by how much:

```
error: memo check: the world-view product gave an old answer for mesh part "Lamp:0" (transform 2f01a468) (3 of 16 words differ, by up to 12.5; 1 so far). ...
```

The kept answer is still the one used, so the run shows what it shows without the check. Each memo logs its first five
errors, then the 8th, the 16th, the 32nd and so on. The count in the line includes the errors that are not logged.

| Run | The check |
| --- | --- |
| A debug build | on |
| A soak or a sweep (`nv-rs-scene`, and what is built on them) | on |
| A bench | off in an optimised build: it would time the work that a memo saves |
| Any other optimised build, such as a release | off |
| `NV_MEMO_CHECK=1` or `0` | on or off, whatever the rows above say |

`NV_MEMO_CHECK` is not one of the variables that make a run a test (`host::fixes`). A run with it keeps the player's
preset and render thread, and those are what a player's report is about.

| Memo | Where |
| --- | --- |
| world-view product | `engine-typed/src/shader/accumulator.rs` |
| inverse transform | `engine-typed/src/shader/geometry.rs` |
| skinned-draw probe | `engine-typed/src/render/draw.rs` |

The frame values in `geometry.rs` (`FrameValues::make`) need no check: they are made from the words of their key and
from nothing else. **Write a new memo that way when you can.** A key then cannot leave out an input.

## A new memo, or a changed key

1. Make the answer from the key alone. If that is not possible, call `engine_core::memo_check::compare` where the
   kept answer is given, and add the memo to the table above.
2. Add a test that makes the answer once, changes **one** input and asks again, for every input. Without the first call
   the memo is empty: `Diff` makes an engine for each run and a kept answer belongs to one engine. That is why the
   `world_view_constants` cases passed with the fault.
3. Check that the test sees the answer. Some stand-ins write no result, and then every answer is the same. The
   world-view tests use the platform layer's multiply and fold the uploaded registers into a mark.
4. Add a control: spoil the kept answer and check that it is reported (`spoil_kept_products_for_tests`).
5. **Take each input out of the key and see a test fail.** Two of the first tests for this passed with the fault in.

These tests make their own data. They need no game files and run in CI:

| Test | Fails when |
| --- | --- |
| `world_view_constants_follow_each_word_that_changes_after_a_draw` | the product's key leaves out one of its 32 words (compared with the translation) |
| `the_memo_check_finds_no_old_world_view_product` | the same, found by the check |
| `the_kept_inverse_follows_each_word_that_changes_after_a_draw` | the inverse's key leaves out a word of the transform or the camera |
| `the_memo_check_reports_an_old_world_view_product`, `the_memo_check_reports_an_old_inverse` | the check no longer reports an old answer |
| the probe's unit test in `render/draw.rs` | the same, for the probe |
| `a_report_is_an_error_line_in_the_log` (`host`) | the check's errors are no longer errors in the log |
| `a_memo_check_error_fails_a_sweep_in_which_every_place_passed` (`fork-scene`) | an error in the log no longer fails a sweep |
| `a_sweep_plays_as_a_player_does_and_moves_with_the_memo_check_on` (`fork-scene`) | a sweep loses one of the settings below |

Taking the origin out of the product's key, and the camera out of the inverse's, each made a test in this table fail.
The other inputs were not taken out one by one.

## The sweep

An answer that should follow the camera can only be an old one when the camera moves, so a sweep that stands still
cannot find this fault. A sweep now sets these, unless its start names them:

| Setting | Why |
| --- | --- |
| `NV_MEMO_CHECK=1` | the check |
| `NV_SCENE_SWAY=1` | moves the player in a small loop round where it stands, up and down too, without turning; a place with a `path` or a free camera keeps its own |
| `NV_SCENE_REALTIME=1` | the real clock, see below. The virtual clock also steps the threads, which no player has |
| `NV_PRESET=fixes`, `NV_RENDER_THREAD=1` | what a player has. The engine takes a scene run for a test, whose defaults are the vanilla preset and no render thread |

A soak that is not part of a sweep has the check, and none of the other settings.

**The real clock is needed.** With the fault put back, a sweep of a room with the operating lamp in it passed on the
virtual clock: once with the world frozen and once not. On the real clock and with the world frozen, it failed in all
5 runs. The four runs whose errors were counted again each had the same number, 12, and the errors name the lamp's
parts. The fixed build passed all 4 runs of the same sweep. Why the virtual clock hides the fault is not known. Runs
on the real clock are not the same from one to the next, so repeat a failure before you act on it.

Runs of the fixed build with these settings, off screen on macOS on Apple silicon:

| Run | Result |
| --- | --- |
| `sweep-mojave-interiors.toml` | 33 of 33 places, no error lines |
| `sweep-mojave.toml` | 80 of 80 places, no error lines |
| 20 starts at the lamp, 20 frames each | 20 clean |

In the same tests, one start on the real clock stopped in frame 0: the game's crash handler reached
`UnhandledExceptionFilter` (`00fdf17c`), which is not translated. That build had the fault put back, and its world was
not frozen. The cause of the crash is not known, and the fixed build's clean starts do not rule it out.

## Limits

- It finds an old answer from a memo in the table. It does not find wrong answers that are made afresh, faults on the
  graphics side, or faults in animation and skinning.
- `NV_PAR_RENDER=check` prints its differences and does not log them as errors, so they do not fail a soak or a sweep.
