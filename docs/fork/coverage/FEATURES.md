# Coverage catalogue

Generated on fork by tally from `.fork/catalogue` (docs/fork/CATALOGUE.md). Do not edit.

| | Built | Has a test | Tested on some OSes | Tested on all OSes | Not built yet | Needs the game to test | Not needed | Works via the game's code |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| **Total, except Engine functions** | 2133/3073 | 1994 | 1994 | 1965 | 940 | 0 | 0 | 166 |
| **Direct3D 9 on wgpu** | 124/222 | 0 | 0 | 0 | 98 | 0 | 0 | 0 |
| IDirect3DDevice9 methods on wgpu (`d3d9.methods`) | 81/119 | 0 | 0 | 0 | 38 | 0 | 0 | 0 |
| Direct3D 9 render states on wgpu (`d3d9.states`) | 43/103 | 0 | 0 | 0 | 60 | 0 | 0 | 0 |
| **Engine functions** | 69459/69459 | 27 | 27 | 26 | 0 | 0 | 29 | 0 |
| FalloutNV.exe functions (`engine.functions`) | 69459/69459 | 27 | 27 | 26 | 0 | 0 | 29 | 0 |
| **Script extender commands** | 1960/2523 | 1960 | 1960 | 1960 | 563 | 0 | 0 | 0 |
| AnhNVSE commands (`extenders.anh_nvse`) | 46/46 | 46 | 46 | 46 | 0 | 0 | 0 | 0 |
| JIP LN NVSE commands (`extenders.jip_ln`) | 1117/1117 | 1117 | 1117 | 1117 | 0 | 0 | 0 | 0 |
| JohnnyGuitar NVSE commands (`extenders.johnnyguitar`) | 67/412 | 67 | 67 | 67 | 345 | 0 | 0 | 0 |
| kNVSE commands (`extenders.knvse`) | 29/59 | 29 | 29 | 29 | 30 | 0 | 0 | 0 |
| Mod Configuration Menu plugin (MCM Extensions) commands (`extenders.mcm`) | 9/9 | 9 | 9 | 9 | 0 | 0 | 0 | 0 |
| ShowOff xNVSE commands (`extenders.showoff`) | 35/215 | 35 | 35 | 35 | 180 | 0 | 0 | 0 |
| lStewieAl's Tweaks commands (`extenders.stewie_tweaks`) | 0/8 | 0 | 0 | 0 | 8 | 0 | 0 | 0 |
| Tale of Two Wastelands plugin (ttw_nvse) commands (`extenders.ttw_nvse`) | 3/3 | 3 | 3 | 3 | 0 | 0 | 0 | 0 |
| xNVSE commands (`extenders.xnvse`) | 654/654 | 654 | 654 | 654 | 0 | 0 | 0 | 0 |
| **Engine features** | 33/236 | 22 | 22 | 5 | 203 | 0 | 0 | 166 |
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
| Plugin DLLs of mods (plugin host) (`features.plugins`) | 18/20 | 18 | 18 | 1 | 2 | 0 | 0 | 0 |
| Rendering (`features.rendering`) | 2/40 | 0 | 0 | 0 | 38 | 0 | 0 | 38 |
| Scripting (`features.scripting`) | 0/6 | 0 | 0 | 0 | 6 | 0 | 0 | 6 |
| Multi-threading (`features.threading`) | 0/14 | 0 | 0 | 0 | 14 | 0 | 0 | 0 |
| Menus and HUD (`features.ui`) | 1/25 | 0 | 0 | 0 | 24 | 0 | 0 | 24 |
| World (`features.world`) | 0/21 | 0 | 0 | 0 | 21 | 0 | 0 | 21 |
| **Graphics features** | 16/92 | 12 | 12 | 0 | 76 | 0 | 0 | 0 |
| Graphics plan capabilities (`gfx.features`) | 16/92 | 12 | 12 | 0 | 76 | 0 | 0 | 0 |

| Average share | Native | Works via the game's code | Features |
| --- | ---: | ---: | ---: |
| **Engine features** | 18.7% | 81.3% | 172 |
| Actors and animation (`features.actors`) | 29.5% | 70.5% | 19 |
| Audio and dialogue (`features.audio`) | 0.8% | 99.2% | 6 |
| Combat (`features.combat`) | 0.8% | 99.2% | 8 |
| Data, plugins and saves (`features.data`) | 33.4% | 66.6% | 7 |
| Gameplay systems (`features.gameplay`) | 6.2% | 93.8% | 15 |
| Navigation and pathfinding (`features.navigation`) | 91.5% | 8.5% | 9 |
| Physics and collision (`features.physics`) | 2.2% | 97.8% | 6 |
| Platform services (`features.platform`) | 6.9% | 93.1% | 10 |
| Rendering (`features.rendering`) | 22.3% | 77.7% | 40 |
| Scripting (`features.scripting`) | 6.9% | 93.1% | 6 |
| Menus and HUD (`features.ui`) | 12.2% | 87.8% | 25 |
| World (`features.world`) | 8.1% | 91.9% | 21 |
