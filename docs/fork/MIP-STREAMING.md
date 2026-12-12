# Mip streaming and the texture budget: decision note (nv-rs#700)

Status: 2026-12-12. Decides how #701, #702, #703 and #250 go on. Read from the translated loader, the device model and
the wgpu layer at `fork` a443faf2, and checked against the exe where noted. No game run: this machine's game
installation is damaged, so every in-game number below is marked as owed.

## 1. What the game's texture loader does, and when

- **Where textures are made.** A texture's renderer data is made by `00e68ef0` (`NiDX9SourceTextureData::Create`'s
  shape, `engine-fallout-unplaced-b` `run_00e673f0.rs`), reached through `00e6dc40`, which holds the renderer's
  source-data lock while it runs (a loading thread for queued textures, main for the rest). With the loader allowed to load straight to
  the renderer, `00e68a80` reads the file and calls `D3DXCreateTextureFromFileInMemory` (or the cube or volume call).
  D3DX makes every texture in `D3DPOOL_MANAGED` (`engine-platform` `d3dx.rs`, its
  `D3DXCreateTextureFromFileInMemory`).
- **The game's own mip skip, at load time.** `00e68a80` drops the top levels of a DXT `.dds` before D3DX sees it:
  it keeps `levels - [0126efc4]` levels, but at least `[0126efc8]` (all when the file has no more than that), moving
  the data on and halving the sides in a new header. The two globals are `iTexMipMapSkip:Display` and
  `iTexMipMapMinimum:Display`, copied at renderer start (`renderer.rs`, `renderer_init_body`, from the settings at
  `011c779c` and `011c7254`; zword: their static initialisers `00f401b0` and `00f401e0`). The pixel-data path
  (`00e68010`) skips `[0126efc0]` levels the same way for converted images. So the original's answer to "too little
  video memory" is a smaller texture at load, chosen once for the run by an INI setting, never a level dropped later.
- **What is bound.** The game binds the whole texture (`SetTexture`); the sampler states it sets per stage include
  `D3DSAMP_MAXMIPLEVEL`, which the wgpu layer already honours as `lod_min_clamp` (`d3d9-wgpu` `state.rs`).
- **SetLOD.** `IDirect3DBaseTexture9::SetLOD` sets the most detailed level a managed texture keeps in video memory and
  answers the previous one; 0 on other pools (Direct3D 9 documentation). The device model implements it
  (`d3d9device.rs`, `texture_set_lod`) and forwards it to a real device; the wgpu layer ignores `Cmd::SetLod`
  (`d3d9-wgpu` `lib.rs`). No translated game function calls it (searched the engine crates for the call and the
  loader for its slot): the game's loader uses the load-time skip instead. Owed: a count of `SetLod` packets in a
  recorded stream of a long modded run, to confirm no extender calls it either.
- **GetAvailableTextureMem.** Not provided until now (device slot 4 unregistered: a call stopped the run). No
  translated game function calls it either.

## 2. What the wgpu layer does with video memory today

- Every texture and buffer is charged to a budget (`budget.rs`: `NV_GPU_BUDGET_MB`, else 80 % of the first DRM card's
  VRAM up to 8 GiB, Linux only; elsewhere none); past it, the object is refused with a `stop:` line and the game goes
  on without it (it draws the stand-in).
- A managed level the game gives whole, in a format the card holds as given, keeps no host copy: `ReadSurface` reads
  it back from the card (docs/fork/LOCAL.md; `NV_D3D9_HOST_COPIES=1` keeps them). So for most textures there are no
  kept bytes to re-upload an evicted level from, which #702 assumed.
- wgpu has no sparse or tiled textures and no per-texture residency: a smaller residency means a new, smaller texture
  and a view whose first level is the game's level `n`.

## 3. What a mip-range clamp changes

A view whose base level is the game's level `n` samples exactly what `D3DSAMP_MAXMIPLEVEL = n` samples: texture
coordinates are normalised, so the picture is the lower level, filtered the same. What it changes besides: the
texture's size as the shaders see it (none of the game's shaders query it; Direct3D 9 shaders cannot), `LockRect` and
`ReadSurface` of the levels above `n` (the model keeps answering them; the layer must still hold their bytes somewhere
or refuse the read), and the bind group (a new view, so the bind-group cache key changes). It is draw-path code: the
view chosen at bind time.

## 4. Options

| # | Option | Gain | Cost and risk |
| --- | --- | --- | --- |
| A | Answer `GetAvailableTextureMem` from the budget (budget less live, whole megabytes, at most `0xFFF00000`) | Extenders and injected renderers that size their loads by it get a number that matches what the layer will accept, instead of a stopped run | None for the game (it does not call it); done in this change (`fork_texture_mem.rs`) |
| B | Under budget pressure, suggest the game's own `iTexMipMapSkip` for the next start (a fixes-preset row, off by default, or a launcher hint) | Uses the original's mechanism: exact game behaviour, DXT files only, nothing in the draw path | Per run, not per texture; a restart; the picture is softer everywhere. A setting the player can already set |
| C | `SetLOD` as a view clamp (#701) | Honours a documented call | No caller known (section 1); bind-path change in `device.rs` (the graphics lanes'); a view per (texture, level) in the bind-group cache |
| D | Drop top levels on the card under pressure, least recently bound first, and re-upload them on use (#702) | Per-texture, automatic, no restart | Needs the dropped levels' bytes: a read-back before the drop (a GPU wait at the worst moment) or host copies again (undoing the on-card read-back's saving); a view change per drop; a stall when a dropped texture comes back near the player. The largest piece of work, in the draw path |
| E | Keep host bytes of default-pool textures the game writes once (#703) | Lets D apply to them | The game's default-pool textures are render targets and dynamic textures, rewritten each frame; little to evict. Only after D |
| F | Per-class budgets and a fallback before refusing (#250) | A refusal becomes a smaller texture | The fallback is D (or B); per-class budgets alone only move the refusal |

## 5. Recommendation

1. **A now** (this change): `GetAvailableTextureMem` answers the layer's budget less what is live, rounded down to a
   megabyte and at most `0xFFF00000` (DXVK's `D3D9DeviceEx::GetAvailableTextureMem` clamps to that and to the megabyte,
   "as per spec"); `NV_D3D9_TEXTURE_MEM_MB` replaces the budget for this answer; with no budget at all (Windows,
   macOS, a card the layer cannot measure) the most a `UINT` holds in whole megabytes, less what is live. That is
   #250's "structured" answer and #701's second half.
2. **Measure before streaming** (#699): video memory by size class and pool per place on the 312-mod list at 1440p.
   Streaming is worth its cost only if a load order that matters runs into the budget (by default 80 % of the card,
   at most 8 GiB). Owed on the Linux bench: no such measurement exists yet.
3. **If the budget binds, B before D.** A budget-driven `iTexMipMapSkip` is the original's own lever and touches
   nothing in the draw path. D is worth building only if B's run-wide softness is not acceptable, and then with host
   copies of the dropped top levels taken at upload time for DXT textures of 1024 or more a side only (they hold most
   of the bytes), not a read-back at eviction.
4. **C (#701's first half) only when a caller appears**: the recorded-stream count above decides; it is the graphics
   lanes' code.
5. **E (#703) after D**, if ever.

## 6. Design: a budget-driven `iTexMipMapSkip` (option B; not built)

Built only if the #699 measurement shows a load order that matters running into the budget. Nothing here changes
what is drawn until a player or the launcher sets the skip.

- **The measurement it rests on (#699, built).** The layer counts every texture it makes by its larger side (up to
  512, 1024, 2048, 4096, over) and by whether the game draws into it (targets, multisampled targets, depth: the
  default pool) or samples it only (`d3d9-wgpu` `budget.rs`, `SIZE_CLASSES`, `of_class`); one info line, `gpu
  textures by size class: ...`, is logged with the textures by format every sixtieth memory post. Time since last
  use (the third column #699 asks for) is counted since: a bind (`SetTexture`) and each present for the textures
  still bound stamp a sampled-only texture's charge with the present's number, and a second line, `gpu sampled
  textures by size class and presents since last bound (under 60/600/3600/more): ...`, gives each class's
  megabytes by presents since the last bind and those never bound (`budget::ages_report`). Measurement only: nothing
  reads the stamps to decide.
- **What the lever is.** `iTexMipMapSkip:Display` (`011c779c`), copied into `[0126efc4]` at renderer start; it applies
  to DXT `.dds` files with more levels than `iTexMipMapMinimum:Display` (`[0126efc8]`), in `00e68a80`. A skip of 1
  quarters a texture's bytes; it is run-wide and chosen once, as in the original.
- **Where the decision is made: before the start, never during a run.** The layer cannot change the skip of
  textures already made, and changing the global mid-run would give textures made before and after different sizes
  for the rest of the run. So the input is the previous run's numbers: at its end (or when the budget refuses its
  first texture) the layer writes the peak of sampled-only texture bytes in the 2048 and 4096 classes and the
  budget beside the player's settings; the launcher (or a fixes-preset row, off by default) reads it before the next
  start.
- **The rule (to settle with the measurement).** If the last run refused a texture for the budget, or its peak of
  sampled-only bytes in classes 2048 and over passed a share of the budget, suggest a skip of 1; never more than 1
  without the player's choice; never on a run with a skip the player set. The share is not fixed here: it comes from
  the #699 table (where the plain game and the 312-mod list sit against 80 % of an 8 and a 12 GiB card).
- **What it does not do.** No per-texture eviction (D), no `SetLOD` (C), no change to the bind path, to the sampler
  states or to a texture's levels as the game sees them; `ReadSurface` and `LockRect` keep their answers, as the skip
  is the game's own and applied before D3DX sees the file.
- **Tests it would carry.** The rule as a pure function of (refused, peak by class, budget, player's skip); the
  written numbers' round trip; that a skip the player set is never changed.

## 7. Sources

- Direct3D 9 documentation: `IDirect3DDevice9::GetAvailableTextureMem` (an estimate, rounded to the nearest MB, for
  gross decisions such as how many mip levels to allocate) and `IDirect3DBaseTexture9::SetLOD` (managed textures only,
  the most detailed level kept in video memory, 0 on other pools), learn.microsoft.com, read 2026-12-12.
- DXVK `src/d3d9/d3d9_device.cpp`, `GetAvailableTextureMem` (clamp to `[0, 0xfff00000]`, megabyte mask) and
  `dxvk.conf` (`d3d9.maxAvailableMemory`, documented 4096 MB), read 2026-12-12 (zlib licence; read, not copied).
- Godot pull request 113429 (texture mip streaming): no sparse textures, whole textures swapped by normal means, a
  feedback buffer of the levels used, a budget that lowers resolution down to a minimum level; no pool management or
  LRU yet. Read 2026-12-12 (partly).
- Unreal Engine's texture streaming overview: the page did not load for this note; not used.
- The exe: `00e68a80`, `00e68010`, `00e68ef0`, the settings `011c779c`/`011c7254` and globals `0126efc0`..`0126efc8`
  (translations in `run_00e673f0.rs` and `renderer.rs`; static initialisers found with zword).
