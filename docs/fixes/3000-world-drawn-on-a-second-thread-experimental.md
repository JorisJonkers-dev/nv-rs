### World drawn on a second thread (experimental)

Step 2 of the plan (`measure/scope-1111/PLAN.md`, piece 8). **Experimental and off in every preset**: `fixes` and
`vanilla` both leave it off (`fixes::OFF_IN_EVERY_PRESET`); only `NV_DRAW_THREAD=1` or `Fallout.ini`'s
`[nv-rs Fixes] bWorldDrawThread=1` turns it on. The launcher's Settings has no row for it (its "Drawing thread" is the render
thread, `bRenderThread`). `NV_DRAW_THREAD=poison` is a spelling of the variable only (the `Fallout.ini` line takes 0
or 1, like every row): the thread with the value packet's POISON check, for tests and the gate.

- **What it does.** The world pass (`00873200`) cuts at the world draw's first half: the draw family copies what the
  draw reads into its value packet on main, the device's command stream is cut (`engine_platform::d3d9draw`), and
  both halves are posted to the `nv-draw` helper (`engine::real_threads::post_draw`). Main goes on with the rest of
  the frame and joins the job at the next `Main::OnIdle` (`0086e650`), before the controls are read; the device then
  replays the drawing side's commands at the cut, in the serial order.
- **Early joins**, at the entries of: `008746d0`, `00874920`, `00b63a90`, `00875e40`, `006426a0`, `00875110` (the
  world accumulator's later users; `00875110`'s screens and overlay accumulate into it, and indoors with no sky, no
  water and no refraction step no earlier join comes before them); a save (`008503b0`) and a load (`00847df0`); `MemoryLevelManager::FreeReleasedObjects`
  (`00878250`: `PurgeCellBuffers` from a script or the console, fast travel, cell clearing), `00453dc0`,
  `PositionPlayer` (`0093c200`), `FastTravel` (`0093cdf0`), `ClearCellsIfTargetNotLoaded` (`0093d500`), and the light
  processing (`00b5fd60`, `00b5d300`) that rebuilds a light's object lists; a second draw sequence (the dispatcher
  `008706b0`, `Main::RenderMenuBackground` `00871dc0`: queued menu opens in the frame's tail, the save's screenshot);
  and the draw sequence's wind-down `00876850`, which resets the world accumulator's lists. A device reset joins in
  the platform.
- **The world is drawn on main** (as today) in V.A.T.S., when the interface is drawn between the halves, while the
  navmesh is drawn (`ToggleNavMesh`), while the loading menu is up, from a save's or a load's start to the next frame,
  when a family the draw runs in is not direct, when an extender hooks a function the draw calls, with POISON on real
  threads (a log line), and whenever the helper takes no job.
- **Needs** real threads with the render thread (`bRenderThread=1`) in play; with real threads and no render thread
  it stays off with a log line. Stepped threads (`NV_THREADS=stepped`) are its check form: the job runs when main
  waits for it, after the frame's tail, so a stepped run with it on must give the serial command stream byte for
  byte (the late gate, `measure/draw-thread/late-gate.sh`).
- **The renderer's per-draw words are each side's own** (2026-11-16). Main draws its own scenes after the post (the
  world pass's two extra passes, `00b6c0d0`) while the drawing side draws, and both write the renderer's words that a
  draw sets before it reads them: the drawn geometry's property state and effects (+0xc, +0x10), the camera set-up's
  matrices and vectors (`00e6c780`: view, projection, view-projection and inverse view, the camera's right and up, the
  near plane and depth range, the eye at `011f474c`), the world matrix and the model-space directions (`00e6fbb0`) and
  the drawn bound. Shared, the first posted frame stopped: main's finish (`00b66570`) cleared +0xc between the
  particles' `00a80610` and the points draw `00e70140` on the helper, which read through it (address 0). The cut now
  takes these words as own state (`draw::statics::RENDERER_BLOCKS`, `CAMERA_EYE`); `00e6c780` is typed in the draw
  family so its writes go through the own accessors.
- **Off**, the world pass's two calls and each join point cost one load and a branch; nothing is registered.
- **Not working yet**: the draw family's packet hand-off is in, and since 2026-11-16 the geometry family, which the
  draw runs in, is on by default too, so with this row on a frame would be posted. The first posted frame stopped the
  run twice: in the accumulator's finish `00b66570` (fixed by the renderer's own per-draw words, above) and, in
  interiors, in the light rows `00b7cb00` (nv-rs#812: the type 0xca and 0xd1 set-ups called the translations of
  `00b7c850` and `00b7cb00`, which read main's rendered pass `011f91e0` on the drawing helper; both are typed in the
  draw family since, reading the packet, `crates/engine/tests/draw_light_rows.rs`). The interior picture still has to
  match the serial one (nv-rs#811, not yet run with the game after the fix). Until it does the host refuses the row ("not working yet: the first posted frame stops the run": a `Fallout.ini`
  `bWorldDrawThread=1` included) and the world is drawn on main, unless `NV_DRAW_THREAD_CHECK=1` (a test's variable)
  names the drawing thread's own check work. The host's choice
  decides the draw family's value packet (`capture::set_mode`): a refused row turns it off, the `Fallout.ini` line
  turns it on, and `poison` with real threads is on without the scribble.
- **What it could gain as built: little.** The same draw sequence uses the world accumulator after the world draw
  (the sun's occlusion query `006426a0` in every exterior with a sky, the scope pass, shadows, the water redraw) and
  resets it at its end, so the join is never later than the end of the draw sequence and, outdoors, falls inside the
  world pass: about nothing outdoors, up to `00875110`'s entry indoors. Every 600 posts the log prints the posts,
  the joins by join point and the joins inside the same world pass, then a line with main's waits at each join
  point, the jobs' own run times and the packet's close at the joins (count, total and longest, in ms; a job counts
  only when it drew to its end). The corrected plan (the rest of the draw
  sequence on the drawing side) is `measure/draw-thread/PLAN-B.md`.
- **Why the sun query (`006426a0`) keeps its join** (nv-rs#938). Dropping it would let main run the query while the
  drawing side draws, and the two would write the same live state. What each side owns while a world draw is posted:
  - *The drawing side's own* (taken into the packet at the cut, main's writes after the cut win at the join,
    `capture::end`): the shader statics (`011fa000` to `011ffe40`), the rendering pass and accumulators
    (`011f91e0`, `011f95ec`), the current pass (`0126f74c`), the renderer's per-draw words (+0xc, +0x634 to +0x674,
    +0x684, +0x688, +0x940 to +0xa80), the camera eye (`011f474c`), the render-state cache and the accumulator's
    camera (+8). The query's camera hand-over (`004e9bb0`, the renderer's `SetCameraData`) and its render-pass
    draw write only these, as the extra passes' do.
  - *Not in the packet, live in guest memory, written by both*: the shaders' counted pointers +0x28, +0x30 and +0x34
    of the shader objects. The draw's pass begin (`00b7af80`, `draw::setups::select_pass`) sets them through
    `00a5f860` and `00c663d0`, and the query's set-up (`00b7a870(9, 0)`) assigns +0x30 and +0x34 of shaders 1,
    0xe, 0xf and 0xd from +0x84 and +0x88 and writes their state blocks and the shader-model pass. A counted pointer
    assigned from two threads loses a reference count, and the pointers the pass leaves differ from the serial
    order's (the query's last).
  - *Main's alone*: the accumulator's sun-query slots (+0x40, +0x48 to +0x84), the query objects, the scope timer's
    thread block, the stack `RenderPass`, the sun object's +0x98 (the geometry's world scale, which the draw reads
    through the packet's copy).
  The shader objects' counted pointers are why the join stays; moving them into the packet (or running the query on
  the drawing side after the second half, which needs a third segment in the device's cut) is what would let it go.
  They are not the only shared state, and neither way alone removes the join (read for nv-rs#938, 2026-11-27):
  - *The constant entries' enabled bytes.* The draw's pass begin switches the 22 vertex (`011febd8`) and 22 pixel
    (`011fec30`) constant entries on or off by pass type (`draw::setups::enable_entries`, +8 of each entry, live in
    guest memory), and the sun query's set-up reaches the same bytes through `00b7a870` to `00c02ce0` and `00c02f70`
    (the tables' objects, byte +8, from the pass's enable words). The table holds pointers, the entries are heap
    objects outside the own blocks. Run beside each other the query turns entries off or on that the draw's current
    pass reads back (`entry_is_enabled`, the fog and colour set-ups) and uploads.
  - *The pass objects.* `00b7a870(9, 0)` writes the state block (+0x30) and the 0xa8 state of the pass object the pass
    table holds for pass type 9 and gives its stages' texture objects a state (`00e7de90`); the draw's pass begins
    write the stage textures (+8) and the switch words (+0x20) of the same table's objects.
  - *The extra passes (`00b6c0d0`) share all of it*, since they run the same pass begins; the join before them stays
    for the same reason.
  So option A is not the shader objects' +0x28 to +0x38 alone: the entries' bytes, the stage and switch words and the
  pass objects' state blocks all go into the packet as own blocks, with own-aware accessors in every typed pass begin
  (the own accessors in `draw::own` already take the draw's writes; main's untyped writers `00c02ce0`, `00c02f70`,
  `00b71a10`, `00e7de90`, `00a5f860` and `00c663d0` would each need to say what they wrote, as `capture::note_write`
  does, so that the join keeps main's value where main wrote after the cut). Option B (the query after the world
  segment in a third device segment) leaves the extra passes' join in place, so the join counter would still show it.
  Neither is done; the work is nv-rs#992.
  The extra passes (`00b6c0d0`) share this state (nv-rs#990). They run the same pass begins (`select_pass`, through
  the batch renderer) on the shader objects the shader table holds once per class, so a world draw posted while they
  run and an extra pass can begin one shader object with different pass types: both set its +0x28 (and decrement and
  increment the counts of +0x30 and +0x34) live in guest memory, in no packet or own block. Run beside each other
  that loses a count; with stepped threads (the reference) the posted draw runs at the join, after the extra
  passes, so the shader keeps the draw's pointers where the serial order leaves the extra pass's. So `00b6c0d0`
  joins a posted world draw first (`draw::drivers::scene_draw`, join point `00b6c0d0`, and the translation's own
  entry), pinned by `scene_draw_joins_a_posted_world_draw_first`. The cost: the frame's secondary scenes no longer
  overlap the draw; the join goes when the counted pointers are in the packet (with the sun query's, #938).
  Until then the counter's `same_pass` is non-zero in an exterior with a sky.
  **Step one of nv-rs#992 (the joins stay; the shared state is only partly in the packet).** The pass begins' shared state is now in the packet as own blocks, taken by
  `statics::take_pass_state` after the statics when the cut takes the own state: the enabled byte (+8) and the switch word
  (+0x20) of the 22 vertex (`011febd8`) and 22 pixel (`011fec30`) constant entries, and +0x28 to +0x38 of each shader
  object in the shader table (`011f9548`), with +0x28, +0x30 and +0x34 marked counted and their objects held until the
  join. The accessors (`own::set_entry_enabled`, `entry_is_enabled`, `set_switch_word`, `constant_map`, `assign_counted`,
  `set_counted`, `copy_counted`) read and write them through the packet; the drawing side leaves the counts to the
  join, which moves them in the serial order. Main's untyped writers say what they wrote
  (`engine_core::own_view::note_write`, answered by `capture::note_write` only for an address a packet owns):
  `00c02f70` and `00c02ce0` (the entries' byte), `00a5f860` and `00c663d0` (the counted pointer, also when it is a
  no-op), so the join keeps main's value where main wrote last, also an equal one. Still outside the packet, which is
  why `006426a0` and `00b6c0d0` keep their joins: the pass objects' stage textures (+8), sampler words and state blocks
  (`00b71a10` and `00e7de90` write them untyped, as does `00b7a870`'s write of pass 9's state block +0x30 and 0xa8
  state; `render::pass`, `shader::textures` and `shader::accumulator` write stage +8 by guest address), and the Group
  C entries. This step changes no join and no output; it is the precondition for removing them.
  **Step two of nv-rs#992 (the pass objects and Group C are own blocks; the joins of `006426a0` and `00b6c0d0` are gone).**
  The census of what the pass begins still shared with main, taken by grepping the offsets, the accessor names and
  the addresses over the typed code (`draw/`, `shader/`, `render/`) and the untyped translations the draw reaches
  (`00c0bae0` to `00c0bcf0`, `00bbc610`, `00bbdcd0`, `00bbdda0`, `00bb9640`, `00b7a870`, `00b71a10`, `00e7de90`,
  `00e7f430`), with the readers step one left in guest memory:

  | Field | Readers (draw side) | Writers | Conversion |
  | --- | --- | --- | --- |
  | Group C constant entries' byte +8 and switch word +0x20: the lighting 3.0 lists, alpha test, ambient, pass end, eye, bone and light-data entries (the pointers at `01201080` to `012010ec`), the pass flags' nine (`011ff4a0`), the no-lighting shader's +0x170, +0x174, +0x178 | `lighting30::entry_on`, `own::entry_is_enabled`, `skin::bone_matrices`, `lighting30` bone lights | `own::set_entry_enabled` (`setups::enable_entries`, `apply_mask`, `group_c::pass_flags`, ambient and pass end, `lighting30` colour, alpha test and switches, `no_lighting::setup_fog`, `light_fog`), `own::set_entry_word` (light data count), `set_switch_word`, `shader_global` (sub-texture count); main: the same typed code, `00c02ce0`, `00c02f70` (noted since step one) | `statics::take_pass_state` takes them (`take_entry`); `own::set_entry_word` writes through the packet; `skin` and `lighting30` read the bone switch through `own::entry_is_enabled` |
  | The shader objects' counted maps +0x30, +0x34 (taken in step one) | `geometry_constants_with` (`shader/geometry.rs`, read in guest), `lighting30::setup_switches`, `lighting30` bone lights, `skin::bone_matrices` (read in guest in step one) | `select_pass`, `own::assign_counted`, `copy_counted`; `00c663d0`, `00a5f860` (noted) | the three readers go through `own::constant_map` (this changes the stepped draw thread's stream, below) |
  | The sun query's set-up of pass type 9 (`00b64bf0`, `bsshaderaccumulator.rs`) and the late passes' set-up (`00b64020`) | read the shader's counted maps +0x34, +0x30 after `00b7a870` (in guest memory before this fix) | `00b7a870` (`select_pass`'s counted-map writes, noted) | read through `engine_core::own_view::own_read` (`the_sun_query_calls_the_counted_maps_the_set_up_made`, red with the guest read) |
  | Stage objects (`NiD3DTextureStage`) +0 to +0xc (filter mode, stage number, texture) and +0x60 (the speed tree's count) of every stage of every pass in the pass table `011fdff8` | `render::stage::bind`, `apply`, `send_sampler_commands`, `sampler_state_changed`, `render::pass::bind_pass_stages`, `bind_masked_stages`, `own::stage_texture` | `shader::textures::set_stage_texture`, `own::set_stage_texture` (`setups`, `group_c`, `water`, `sky`, `tall_grass`, `speedtree`), `lighting30::set_entry`, `shader::accumulator` (+8), `render::pass::geometry_pass`, `state::set_filter_mode`, `speedtree` count; untyped: `00c0bae0`, `00c0bb20`, `00c0bb50`, `00c0bba0`, `00c0bbd0`, `00c0bc00`, `00c0bc90`, `00c0bcf0`, `00bbc610`, `00bbdcd0`, `00bbdda0` and the lighting 3.0 helper at `00c048b0`'s stage setter | `statics::take_pass_objects` takes the words (the rest of the stage, +0x10 to +0x64, is written only when the stage is made); readers and writers go through `capture::own_at`, `set_own_at`, `own_get`, `own_set`; the untyped writers through `engine_core::own_view::own_write` |
  | Stage state caches (the object at stage +0x10, 0xb8 bytes: the two stage-state banks, the sampler banks C and D, their set bytes and counts) | `state::cached_stage_state`, `apply_stage_states`, `apply_sampler_states`, `apply_states` (through `bind`), `sampler_state_changed` | `leaf::set_state_slot` (`00e8_90c0`, a leaf of the core, behind `set_address_modes` and `set_filter_mode`, `00e7de90`, `00e7def0`); untyped `00bb9640`, `00e7de90` by address | the whole cache is an own block; `leaf::set_state_slot` reads and writes through `own_view::own_read` and `own_write`, the hook the draw family installs when a packet first opens |
  | Render state blocks (the object at pass +0x30: header of five words; entries of four: state, value, previous, next) and the pointer at pass +0x30 | `passes::pass_states`, `set_pass_states`, `restore_pass_states` | `00b7a870` (`set_state`, `00b71a10`, `00e7f430`: the sun query's set-up of pass type 9, and a pass's first set-up, which makes the block), all by address, on main | the pointer, the header and the entries of the second list are own blocks, the readers go through `own_at`; the draw never writes them, so the join keeps main's |
  | The camera the draw last started with (`011f917c`) | `speedtree::camera_rows` (`packet::last_camera`) | the world draw's first half and the secondary scenes' draw (`drivers::start`, `packet::note_camera`), the translation of `00b6c0d0` | an own global (`statics::LAST_CAMERA_BLOCK`); the accessors go through the packet; the translation notes its write. Found by a real-threads run, not by the stepped gate: with the joins gone the extra passes replaced the camera under the draw (49 962 reads of a camera the cut had not taken in 600 frames, none after) |
  | Pass objects' count +0x18, stage array +0x24, constants +0x44, +0x5c, mask +0x4c | `bind_pass_stages`, `bind_masked_stages`, `setups`, `lighting30`, `group_c`, every stage lookup | none after the pass is made | left in guest memory: nothing writes them while a draw is posted |
  | Stage fields +0x10 to +0x64 other than the above (transform flags, source, matrix, `bHasTransform`, `bEnabled`) | `render::stage::send_transform`, `bind_pass_stages` | none after the stage is made | left in guest memory |

  Counts: the sampler banks' counts in the stage state cache (+0x64, +0x88, +0xac) are kept by `set_state_slot` alone and
  read by nobody; run beside each other main and the draw each add one to the same count, and the join (byte by byte, main's
  when main changed it) keeps one, not two. No render and no constant depends on it.

  The own blocks of the pass objects are taken sorted by address, once each, and only for the passes the draw can begin: those
  its lists' shaders' pass choices make current (`statics::candidate_passes`). The pass table `011fdff8` is not a table of
  the pass for each type in every shader: the shadow light shader's pass choices (`00b7af80`, `00b7ad00`) read it by type,
  lighting 3.0's (`00c0abd0`) at a place of its own for the type (`lighting30::pass_case`), and the sky, leaf and tall
  grass shaders' (`00b884e0`, `00bb1b20`, `00baa3f0`) read words of their own object, so the set is the table's pass for each
  listed type, lighting 3.0's place for it, and those three classes' own pass words. Each candidate is checked to be a pass (a
  mapped, aligned object with a stage count within 16 and a mapped stage array and state block): the `0x11` that
  `00b78a40`'s tests keep in the table, and an unmapped word, are left in guest memory. No two blocks overlap: a block reached
  twice (a stage two passes share) is taken once, a partial overlap is a fault (asserted). Water, no-lighting and the branch
  shader keep what they begin in guest memory (as before this step). The first version took all 700 passes: 447 KB and
  several thousand blocks a cut, the stepped job 1.7 ms and the join 1.4 ms more a frame; with the lists' types 62 KB a
  cut, 0.3 ms and 0.5 ms (`NV_DRAW_THREAD`'s waits line, 1200 frames); the stream is the same bytes either way. A
  stage, a stage state cache and a pass's block pointer read or written in place (`e.mem.u32(stage + 8)`, `cache + 0xa4`,
  `pass + 0x30`) fail `own_state_is_read_and_written_only_through_the_packet`. `+0x18`, `+0x24` and `+0x4c` of a pass
  are written by no translation after the pass is made (`00b71a10` writes +0x30 only), so they stay in guest memory.

  Gate (recorded runs of `nv-rs-dev scene bench --suite quick`, 1500 frames, `NV_REPEATABLE`, `NV_SOUND=out`; a fixed
  environment, argv and working directory for every run, since the game's heap addresses move with them; the baseline is
  origin/fork at the merge of #996, built from its own worktree): control, the baseline twice with no switches, with
  `NV_DRAW_THREAD=1` and with `NV_DRAW_THREAD=1 NV_DRAW_DETACH=1` (stepped, `NV_DRAW_THREAD_CHECK=1`): byte-identical.
  Group C entries, the stage objects, state caches and state blocks: no switches, `NV_DRAW_DETACH=1`, the stepped draw
  thread and the stepped draw thread with detach: byte-identical to the baseline (522 625 873 bytes without the
  draw thread, 522 608 863 with it; 1201 posts). The three readers step one left in guest memory (the shader objects'
  counted maps in `geometry_constants_with`, `lighting30` and `skin`) make the stepped draw thread's stream differ from the
  baseline's from command 29920 on: the baseline binds a texture at command 29920 that the serial stream does not, and sends bone
  constants (registers 100 to 111 of draw 1863, frame 147) unlike the serial run's, where the corrected stream's draw has the
  serial run's; this commit is separate, and the later gates are against it. With the draw thread's POISON
  (`NV_DRAW_THREAD=poison`: the packet's guest bytes scribbled while the draw runs) the baseline stops at its first posted
  draw with a read through the scribbled counted map (`6e6e6e6e`); with the readers fixed 1500 frames run through with no
  stop and, after the ambient entry's enabled byte (`own::fog_ambient`, written in guest memory) was set through the
  packet, none of the packet's bytes written past it (`written 0`, from 2402); the poisoned stream is the unpoisoned one.
  Removing the two joins: the stepped draw thread's stream has more commands (7704 `SetTextureStageState`, 7704
  `SetSamplerState`, 2766 `SetRenderState`: main's setters, run beside a posted draw, send values their cache already holds,
  `capture::beside`), and the device state at each of the 826 179 draws is the same as before (`record_compare --digests`).
  The join counter after the removal: `posted 1201, joined 1200 (0 inside the same world pass)`, the joins by point
  `00b63a90` (the refraction normals' accumulation, `bsshaderaccumulator`), after the world pass has ended; 6000 frames of
  the suite: `posted 5401, joined 5400 (0 inside the same world pass)`. The sun query (`006426a0`, `00b64bf0`) runs every
  frame of the suite (the recording holds its queries, 5136 `QueryIssue`), so its former race is in the recorded runs
  above; the water is not: the suite's views have no water in them (`bench-water.toml`, below).

  Water scene (`docs/fork/scenes/bench-water.toml`: Lake Mead's Boulder Beach looking at the morning sun, the Colorado at
  Cottonwood Cove, Hoover Dam's river; 1500 frames, same recorded-run set-up). Control (baseline twice, no switches):
  byte-identical. Branch against baseline: no switches and `NV_DRAW_DETACH=1` byte-identical (424 522 815 bytes). The
  stepped draw thread cannot be compared with the baseline's here: the baseline's draw thread stops at its first posted draw
  in this scene (`read of unmapped memory at 00000020`, in its second half's image space effects, with the join of
  `00b6c0d0` in place and with it put back on this branch; the first post, frame 121), so no stream exists to compare. On
  this branch the stepped draw thread runs all 1201 posts (424 664 311 bytes), the same with and without detach
  (byte-identical), the join counter `joined 1200 (0 inside the same world pass)`. Against the serial run its stream has
  1314 draws (one a frame) whose device state is not in the serial run's, at the same draw index with the same draw
  command (the suite's: 2): in the first, 9 render states and the shader pair differ. Not explained by this change: the
  baseline cannot run the scene, and the same difference stays with the two joins put back. What the scene shows about
  the second half: it runs the image space effects there, and POISON (`NV_DRAW_THREAD=poison`) stops at the first post in
  it, both on the baseline (a read of a scribbled word through `00b6b6c0`'s held targets, `bad959d8`) and on this branch
  (the same read); those untyped translations (`run_00b6b330`, `run_00b6adb0`, `run_00c04030`: the held targets'
  stack `011fa020`, the renderer's mode words +0x200 to +0x208, the image space shader's constant maps) read own
  state in guest memory, and the renderer's target group (+0x888) is no own block: tried here and not kept, since making
  them own made the unpoisoned stepped draw thread stop at its first post too (the image space effect reads the renderer's
  target group after main's secondary passes changed it). Real threads (`NV_THREADS=real NV_RENDER_THREAD=1
  NV_DRAW_THREAD=1`): the scene stops at its first post (frame 121, the draw side never answers: a 15-minute hang until the
  bench's timeout); the suite's real run is below. These are limits of the draw thread's second half in scenes with water,
  not of the two joins.

  Water frames draw on main (nv-rs#1002). What stopped the stepped draw thread at the water scene's first post (frame 121)
  was found by reading the image space shader's constant maps (`00c043f0`, in the second half's reflection copy `00b97550`):
  it takes the rendering pass from `011f91e0` in guest memory, where the packet owns that word (the draw's own copy is the
  packet's), so it read the pass record main had left, a geometry pointer (`314e66e8`) already freed (`read of unmapped
  memory at 314e6708`, the geometry's +0x20; POISON: the scribble `bad959d8`). Typing that one slot through
  `packet::rendering_geometry` and `packet::current_pass` lets the unpoisoned stepped run through; but POISON then stops in
  the held targets (`00b6b6c0`, `011fa020`), and under real threads main's own target set-up (`00874b50`, before the join at
  `00875110`) writes the renderer's mode and group words (+0x200, +0x208) the reflection copy's image space effect uses.
  So a frame whose second half copies the reflection (`+0x38` set, a pass of the types 0x288..0x2ce listed) is not handed
  to the drawing thread: `cut::cut_for_thread` answers `None` and it draws on main (counted in `serial`), and POISON's
  serial cut of it opens no packet. Typing the image space chain and giving each side its own target state is the later
  work (a frame with water in view draws serially until then; the draw thread's overlap is lost there). Boulder Beach's
  600 frames: serial and `NV_DRAW_DETACH=1` byte-identical (589 970 826 bytes, the fork's), the stepped draw thread
  (590 143 941 bytes) and POISON (the same bytes) run to the end, `record_compare --digests` against serial: the same
  device state at each of 579 248 draws; real threads (`NV_RENDER_THREAD=1`) run to the end, `posted 601, joined 600`,
  `serial 680`, `misses 0`. Test: `a_reflection_copy_frame_is_not_handed_to_the_drawing_thread`.

  Real threads (`NV_THREADS=real NV_RENDER_THREAD=1 NV_DRAW_THREAD=1`, not repeatable: two runs of 600 posts each, 200 frames a place): no stop, `misses 0`, `written 0`; the baseline's runs have `misses 0` too.

  Tests: `the_cut_takes_the_pass_objects_and_group_c_entries`, `the_last_camera_is_the_draws_own_while_the_extra_passes_start`, `the_draw_reads_the_pass_objects_as_cut_while_main_begins_the_same_pass`
  (a posted draw and main begin the same pass: main writes first, the draw reads what the cut saw, the join leaves the
  serial order; with `take_pass_objects` left out the second fails, the draw reading main's texture),
  `the_pass_objects_are_those_the_listed_passes_begin_and_a_non_pointer_entry_is_left_alone` (the `0x11` and unmapped table words),
  `a_pass_the_listed_shader_holds_is_taken_though_no_table_entry_names_it`, `the_sun_query_calls_the_counted_maps_the_set_up_made`, and for the joins
  `scene_draw_does_not_join_a_posted_world_draw`, `these_entries_do_not_join_the_drawing_thread` (`006426a0`).
