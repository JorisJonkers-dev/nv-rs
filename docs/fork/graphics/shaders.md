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
setting turns `loose` on too (owner's decision, 2026-12-12). Not checked yet: whether the pack's files are installed
(their names are not in the plugin's source; owed). Off by default and under every preset; applies
from the next start. In the graphics atlas it is the capability "Far-view behaviour" (`far-behave`).

| Setting | Values | Original | Applies |
| --- | --- | --- | --- |
| `loose` | `false`, `true` | `false` | next start |
| `reversed_depth` | `false`, `true`; turns `loose` on | `false` | next start |
