# Shaders (`shaders`)

The game makes each of its shaders by name (`SLS2001.vso`, `WATER033.pso`) from its shader package
(`Data\Shaders\shaderpackageNNN.sdp`) in `BSShader::CompileVertexShaderHLSL` (`00be0fe0`) and
`CompilePixelShaderHLSL` (`00be1750`). Shader packs (the Vanilla Plus shaders, LOD Flicker Fix, Blood Decal Fix) ship
compiled replacements under the same names in `Data\Shaders\Loose\` and need the NVSE plugin Shader Loader, which puts
that folder first. The engine loads no plugin DLL (ADR-0018).

`loose` (nv-rs#524, `engine_core::loose_shaders`): with it on, those two functions first open
`Data\Shaders\Loose\<name>` through the game's own file finder (loose files, archives and load order as the game sees
them); a good file is read whole and makes the shader, and the package, the time checks and the HLSL compile are skipped.
A missing or unreadable file leaves the game's steps, so with no loose shaders installed nothing changes. That is Shader
Loader's order (its `CreateShader`). The bytes go to the device as the package's do, so a pack's shader is converted and
cached as any game shader. What Shader Loader also offers other plugins (its exports, the image-space messages NVR uses)
is not here. Read when the shaders are made, so it applies from the next start. Off by default and under every preset:
turn it on for a mod that needs Shader Loader.

`reversed_depth` (nv-rs#533, `engine_core::reversed_depth`): the game's projection puts the near plane at depth 0 and the
far plane at 1, so a 24-bit depth buffer has most of its steps near the camera, and far land, far objects and the LOD's
overlapping shapes fight over the few left: far terrain flickers. The NVSE plugin LOD Flicker Fix (GPL-3.0, read and
reimplemented) turns the range round; with the setting on the engine makes the plugin's five changes itself: the
renderer's depth clear value 0 instead of 1 (`00e6b990`), the shader manager's depth bias +0.00002 instead of the exe's
-0.00002 (`00b4f710`), each depth function turned round in `NiDX9RenderState::SetRenderState` (`00e88780`: less and
greater, less-equal and greater-equal trade places), and the projection's depth terms in the camera set-up (`00e6c780`,
perspective and orthographic: the far plane at 0, the near plane at 1). The port's own steps that read the scene's depth
(ambient occlusion, the sun shadows' screen pass) read it back in the game's range. Like the plugin it needs Shader
Loader: the LOD Flicker Fix pack's loose shaders draw the sky and other far shapes at the reversed far plane, so the
setting turns `loose` on too (owner's decision, 2026-12-12). The game's own shaders under the reversed range draw a broken
picture (nv-rs#1331: fog over most of an exterior, near objects washed out), so the start checks that every one of the
pack's 242 shaders (LOD Flicker Fix - NVSE 1.2.1, Nexus mod 91705; `host::fork_graphics::lod_flicker_fix`) is in the data
folder's `Shaders\Loose`, names compared without case: with any missing the setting (and `depth_resolve`) is left out
and one log line names the missing ones. The whole pack there with reversed depth off is said too (it draws wrongly
the other way round). Loose files only: a pack packed into an archive is not seen by this check. Off by default and under every preset; applies
from the next start. In the graphics atlas it is the capability "Far-view behaviour" (`far-behave`).

| Setting | Values | Original | Applies |
| --- | --- | --- | --- |
| `loose` | `false`, `true` | `false` | next start |
| `reversed_depth` | `false`, `true`; turns `loose` on | `false` | next start |
| `depth_resolve` | `false`, `true`; taken only with `reversed_depth` | `false` | next start |

`depth_resolve` (nv-rs#520, `engine_core::depth_resolve`) is the engine half of the NVSE plugin Depth Resolve 1.3.0
(pr0bability, GPL-3.0, Nexus mod 93991; its DLL is read, not loaded, and translated; credit and licence in
[crates/engine-core/NOTICE-depth-resolve](../../../crates/engine-core/NOTICE-depth-resolve); its shaders need Shader Loader and the reversed depth's LOD Flicker Fix
pack, which `reversed_depth` turns on). The plugin makes the game's depth readable: the scene's depth is copied into an
`INTZ` texture through RESZ (the layer's copy, "Readable depth" in [GRAPHICS.md](../GRAPHICS.md)) and the passes that
read depth take it from there. Each change below is read from the plugin's `NVSEPlugin_Load` and `MessageHandler` and
made where the plugin makes it:
- the `INTZ` texture (`BSShaderManagerEx::GetINTZDepthTexture`): a 1-level `INTZ` depth-stencil texture in the default
  pool at the screen's size, made at xNVSE's deferred start, let go before a device reset and made again after it (the
  renderer's reset functions, `0086bae0`); the `NiTexture` around it has the plugin's slots (its RTTI `BSD3DTexture`, the
  width and height of its data) and its data the plugin's RTTI `BSD3DTextureData`;
- the depth texture answer `00b54090` gives that texture;
- the copy (`BSShaderAccumulatorEx::ResolveDepth`, its RESZ path): the texture at sampler 0, one point drawn with the
  plugin's render states, then the point size set to the RESZ request and back;
- the accumulator's order: both calls of `00b65c60` (`00b6657d`, `00b665ac`) go to the plugin's finish
  (`FinishAccumulating_Standard_PostResolveDepth`), which copies the depth (with a water reflection target) before the
  alpha geometry, draws the alpha group the end of `00b65ae0` no longer draws (seven `nop`s at `00b65c43` and
  `00b65c4c`), runs `00b65c60`'s own steps (the camera handed to the renderer at `011c73b4`) and copies the depth again
  before the reflection copy goes back; its post-depth effect list is empty (nothing in the port adds to it);
- the depth-of-field depth pass `00875e40` only ends the targets (`00b6b790`);
- the depth of field's parameters (vtable `010bc410`): after `00bd66c0`, constant 2 of its first parameter again from
  the world camera, `(-1e8, near, far - near, near * far)`; before `00bd6a30`, the depth texture's holder (element 4)
  emptied, as it is no rendered texture to return;
- the water pass's first-person block of the world draw (`00870bd0`: the `jne` at `00870eb3` becomes `jmp 00870ee8`,
  so the block with `008746d0` and `00874b50` does not run and its stage flag stays clear).

Not made: the plugin's start check (RESZ or NVAPI, else it stops the game; the port's layer answers RESZ always) and its
NVAPI copy path; the accumulator's `je` at `00b64057` is not one of the plugin's patches. Both the translated draw and
the typed draw family (`first_half`, `second_half`) make the accumulator's change. Off by default and under every
preset; taken only with `reversed_depth` (one log line says so otherwise); applies from the next start. In the graphics
atlas it is the capability "Readable depth" (`depth-read`). Not yet seen in a game run (issue #1329).
