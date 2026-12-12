# Textures (`textures`)

`anisotropy` (nv-rs#829, `d3d9_wgpu::state::forced_anisotropy`): the game asks for anisotropic filtering on its
mipmapped textures at the level of `iMaxAnisotropy` in `[Display]` of `FalloutPrefs.ini` (the game reads it from that
file only, not from `Fallout.ini`): 8 when the file does not set it and at the launcher's High, 15 at Ultra, and 1 at
Low and Medium, where ground, roads and walls blur at grazing angles. A level forces anisotropic filtering, at that
level or the game's own when it asks for more, on every sampler that filters a mipmapped texture linearly as it shrinks
it; point sampling, render targets read without mipmaps and depth stay as the game set them. It is what DXVK's
`d3d9.samplerAnisotropy` offers. Measured at 2560x1440 on four grazing views (pull request): x16 against the game's 8
changes under 0.1 % of the pixels; against the game's 1, 0.8 to 3.4 % (gratings, fences and far roof edges sharpen).

`precise_targets` (nv-rs#830, `d3d9_wgpu::format::precise`): the game draws its scene, its image-space passes and its
menus into 8-bit colour render targets (`A8R8G8B8`, `X8R8G8B8`) unless its own HDR is on. Each pass that reads one and
writes the next rounds to 1/255, so smooth gradients (the night sky, fog, dark rooms) show steps. With the setting on, such
targets are made with 16 bits per channel, normalised (`Rgba16Unorm`); the game still sees its own format, read-backs
(`GetRenderTargetData`, the shot paths) give its 8-bit bytes (rounded to the nearest step), and the back buffers stay
8-bit (`dither` below keeps them in 16 bits). Normalised rather than float on purpose: every write and blend is clamped to 0..1 as in the 8-bit target. A first
build with 16-bit float targets turned the daytime sky white with the game's HDR off, because the bloom path brightens
the scene and scales it down again later and an 8-bit target clamps in between. With the game's HDR on (its default) the
scene targets are already float and the setting changes little (under 0.2 % of the pixels at the views measured); it
matters with HDR off. Needs 16-bit normalised formats on the card (the setting is ignored, with a log line, without them).
Costs twice the video memory of those targets. Read when the game makes its targets, so it applies from the next start.

`precise_depth` (nv-rs#831, `d3d9_wgpu::format::deep`): the game makes its depth surfaces `D24S8` (and `D24X8`, and
`INTZ` where it reads depth). wgpu's `Depth24Plus` formats behind them are 32-bit float on some cards (most AMD cards,
Apple) and true 24-bit on others, so far land, roads and LOD seams can z-fight differently by card. With the setting on,
those formats are made `Depth32Float` and `Depth32FloatStencil8` on every card, as DXVK's `d3d9.useD32forD24` does; the
game still sees its own format. The depth bias keeps the scale the layer uses for 32-bit float depth (2^23 steps per
unit, as DXVK does). This is the depth precision part of the plan's far-view behaviour (atlas `far-behave`); the reversed
depth of LOD Flicker Fix (nv-rs#533) is not built. Needs 32-bit float depth with stencil on the card (ignored, with a log
line, without it). Costs the depth surfaces' extra bytes (up to twice) where the card had true 24-bit depth; nothing
where it was float already. Applies from the next start.

`dither` (nv-rs#830, `d3d9_wgpu::dither`): the bands that stay with `precise_targets` come from the last step, where the
game's final pass (its HDR tone map, or the image-space passes) writes the frame into the 8-bit back buffer. With the
setting on, the back buffers are kept in 16 bits per channel too (the game still sees its own format), and at `Present` one
pass turns that frame into the 8-bit one shown: each channel becomes `floor((v * 255 + offset) / 65535)`, with an offset
in `0..65535` that is a fixed scramble of the pixel's place. A value between two 8-bit steps then shows as a fine grain of
the two neighbouring steps whose average is the true value, instead of one hard band; a value already on an 8-bit step
(menus, the HUD, flat colours) is shown exactly as before, at every pixel. The offsets depend only on the pixel, never on
the frame, so pictures repeat run to run and a still view does not shimmer. The window's frame, `NV_SHOT` captures and the
scene tool's pictures take the dithered frame; `GetRenderTargetData` of the back buffer gives the game its 8-bit bytes
rounded to the nearest step, as with `precise_targets`. Needs 16-bit normalised formats (ignored, with a log line, without
them). Costs one full-screen pass per frame and twice the back buffer's video memory. Applies from the next start.

| Setting | Values | Original | Applies |
| --- | --- | --- | --- |
| `anisotropy` | `game` (the game's sampler states), `x2`, `x4`, `x8`, `x16` | `game` (`modern`: `x16`) | live |
| `precise_targets` | `false`, `true` | `false` (`modern`: `false`) | next start |
| `precise_depth` | `false`, `true` | `false` (`modern`: `false`) | next start |
| `dither` | `false`, `true` | `false` (`modern`: `true`) | next start |
