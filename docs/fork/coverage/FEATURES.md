# Coverage catalogue

Generated on fork by tally from `.fork/catalogue` (docs/fork/CATALOGUE.md). Do not edit.

| | Built | Has a test | Tested on some OSes | Tested on all OSes | Not built yet | Needs the game to test | Not needed | Works via the game's code |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| **Total, except Engine functions** | 2483/3076 | 2242 | 2242 | 2209 | 593 | 0 | 0 | 159 |
| **Direct3D 9 on wgpu** | 124/222 | 0 | 0 | 0 | 98 | 0 | 0 | 0 |
| IDirect3DDevice9 methods on wgpu (`d3d9.methods`) | 81/119 | 0 | 0 | 0 | 38 | 0 | 0 | 0 |
| Direct3D 9 render states on wgpu (`d3d9.states`) | 43/103 | 0 | 0 | 0 | 60 | 0 | 0 | 0 |
| **Engine functions** | 69459/69459 | 27 | 27 | 26 | 0 | 0 | 29 | 0 |
| FalloutNV.exe functions (`engine.functions`) | 69459/69459 | 27 | 27 | 26 | 0 | 0 | 29 | 0 |
| **Script extender commands** | 2297/2523 | 2203 | 2203 | 2203 | 226 | 0 | 0 | 0 |
| AnhNVSE commands (`extenders.anh_nvse`) | 46/46 | 46 | 46 | 46 | 0 | 0 | 0 | 0 |
| JIP LN NVSE commands (`extenders.jip_ln`) | 1117/1117 | 1117 | 1117 | 1117 | 0 | 0 | 0 | 0 |
| JohnnyGuitar NVSE commands (`extenders.johnnyguitar`) | 375/412 | 281 | 281 | 281 | 37 | 0 | 0 | 0 |
| kNVSE commands (`extenders.knvse`) | 58/59 | 58 | 58 | 58 | 1 | 0 | 0 | 0 |
| Mod Configuration Menu plugin (MCM Extensions) commands (`extenders.mcm`) | 9/9 | 9 | 9 | 9 | 0 | 0 | 0 | 0 |
| ShowOff xNVSE commands (`extenders.showoff`) | 35/215 | 35 | 35 | 35 | 180 | 0 | 0 | 0 |
| lStewieAl's Tweaks commands (`extenders.stewie_tweaks`) | 0/8 | 0 | 0 | 0 | 8 | 0 | 0 | 0 |
| Tale of Two Wastelands plugin (ttw_nvse) commands (`extenders.ttw_nvse`) | 3/3 | 3 | 3 | 3 | 0 | 0 | 0 | 0 |
| xNVSE commands (`extenders.xnvse`) | 654/654 | 654 | 654 | 654 | 0 | 0 | 0 | 0 |
| **Engine features** | 43/239 | 25 | 25 | 6 | 196 | 0 | 0 | 159 |
| Actors and animation (`features.actors`) | 0/19 | 0 | 0 | 0 | 19 | 0 | 0 | 19 |
| Audio and dialogue (`features.audio`) | 0/6 | 0 | 0 | 0 | 6 | 0 | 0 | 6 |
| Rendering backend (wgpu and Vulkan) (`features.backend`) | 7/17 | 4 | 4 | 4 | 10 | 0 | 0 | 0 |
| 64-bit readiness (`features.bit64`) | 2/11 | 0 | 0 | 0 | 9 | 0 | 0 | 0 |
| Combat (`features.combat`) | 0/8 | 0 | 0 | 0 | 8 | 0 | 0 | 8 |
| Data, plugins and saves (`features.data`) | 0/7 | 0 | 0 | 0 | 7 | 0 | 0 | 7 |
| Direct3D 9 roll-ups (`features.direct3d`) | 0/2 | 0 | 0 | 0 | 2 | 0 | 0 | 0 |
| Gameplay systems (`features.gameplay`) | 0/15 | 0 | 0 | 0 | 15 | 0 | 0 | 15 |
| Navigation and pathfinding (`features.navigation`) | 3/9 | 0 | 0 | 0 | 6 | 0 | 0 | 6 |
| Physics and collision (`features.physics`) | 0/6 | 0 | 0 | 0 | 6 | 0 | 0 | 6 |
| Platform services (`features.platform`) | 0/10 | 0 | 0 | 0 | 10 | 0 | 0 | 10 |
| Plugin DLLs of mods (plugin host) (`features.plugins`) | 21/23 | 21 | 21 | 2 | 2 | 0 | 0 | 0 |
| Rendering (`features.rendering`) | 5/40 | 0 | 0 | 0 | 35 | 0 | 0 | 35 |
| Scripting (`features.scripting`) | 2/6 | 0 | 0 | 0 | 4 | 0 | 0 | 4 |
| Multi-threading (`features.threading`) | 0/14 | 0 | 0 | 0 | 14 | 0 | 0 | 0 |
| Menus and HUD (`features.ui`) | 2/25 | 0 | 0 | 0 | 23 | 0 | 0 | 23 |
| World (`features.world`) | 1/21 | 0 | 0 | 0 | 20 | 0 | 0 | 20 |
| **Graphics features** | 19/92 | 14 | 14 | 0 | 73 | 0 | 0 | 0 |
| Graphics plan capabilities (`gfx.features`) | 19/92 | 14 | 14 | 0 | 73 | 0 | 0 | 0 |

| Average share | Native | Works via the game's code | Features |
| --- | ---: | ---: | ---: |
| **Engine features** | 28.8% | 71.2% | 172 |
| Actors and animation (`features.actors`) | 38.2% | 61.8% | 19 |
| Audio and dialogue (`features.audio`) | 8.9% | 91.1% | 6 |
| Combat (`features.combat`) | 1.2% | 98.8% | 8 |
| Data, plugins and saves (`features.data`) | 36.7% | 63.3% | 7 |
| Gameplay systems (`features.gameplay`) | 23.2% | 76.8% | 15 |
| Navigation and pathfinding (`features.navigation`) | 91.5% | 8.5% | 9 |
| Physics and collision (`features.physics`) | 10.1% | 89.9% | 6 |
| Platform services (`features.platform`) | 7.8% | 92.2% | 10 |
| Rendering (`features.rendering`) | 33.7% | 66.3% | 40 |
| Scripting (`features.scripting`) | 41.3% | 58.7% | 6 |
| Menus and HUD (`features.ui`) | 25.2% | 74.8% | 25 |
| World (`features.world`) | 17.5% | 82.5% | 21 |
