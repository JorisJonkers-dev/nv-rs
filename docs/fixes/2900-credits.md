## Credits

Written with the fix plugins' knowledge; no code is translated from them in these fixes.

- **New Vegas Tick Fix (NVTF)**, carxt, lStewieAl and jazzisparis, LGPL-2.1: `BSTimer`'s fixed
  step from the measured frame and the survey of what goes wrong at high frame rates.
- **ITR NVSE** (Into the Rough contributors, MIT): `SlowMotionPhysicsFix`, read for what slow motion does
  to physics.
- **TEMPO** (Fallout 3): scaling the grab's per-frame pull by the frame's time times 60, at most 4.
- **Mod Limit Fix 7** and **Cell Offset Generator 1.08**, WallSoGB (Mod Limit Fix first by iranrmrf),
  GPL-3.0: which file calls to take off the C runtime and the IO thread, and that the IO thread can go.
- **JohnnyGuitar NVSE** (its contributors, LGPL-2.1): the full archive offset range, which places read an
  archive file's offset word and that its 32nd bit is free on PC.
- **Viva New Vegas** (ModdingLinked, MIT): the guide's frame-rate rules, which these numbers were checked
  against.
- **Cell Offset Generator**, WallSoGB, GPL-3.0: offset tables for every plugin and the engine's master-only
  checks (`CellOffsetGenerator.cpp`), the idea of the cell offsets row; its tables are built another way here
  and none of its code is used.
- **lStewieAl's Tweaks, VATS Lag Fix and ActorCause Save Bloat Fix**: the thread races' first three
  places, the V.A.T.S. wait that ends with the camera, and the causes' witness lists; and every row of
  "lStewieAl's Tweaks" above, built from its source (10.05) and the exe. **Viva New Vegas' "VNV INI"**
  for Tweaks (ModdingLinked, MIT): the settings' default values.
- **Psycho** (acidpointer): the editor-marker pass's lock and the radio's two music fixes.
- **Aqua Performa**'s author, **YUP** (Yukichigai Unofficial Patch), **UPNVSE Plus** and **Tale of Two
  Wastelands**: "No LOD Water" on the Strip, as patch data.

