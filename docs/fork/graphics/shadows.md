# Sun shadows (`shadows`)

Objects cast shadows from the game's sun and moon light in four cascades out to about 140 m
(`crates/d3d9-wgpu/src/sun_shadow.rs`). Not in the original game; Vulkan only.

| Setting | Values | Original | Applies |
| --- | --- | --- | --- |
| `enabled` | true, false | false | at the next start |
| `quality` | `low` (maps of 1024 pixels), `medium` (2048), `high` (4096) | `medium` | at the next start |
| `characters` | true, false: people, creatures and you in third person cast them too | true | at the next start |
| `light_from_sky` | true, false: the light comes from the sun disc and the moon | true | at the next start |

The older keys (`[nv-rs Display] bAmbientOcclusion`, `fAmbientOcclusionStrength`, `bSunShadows`,
`bSunShadowsCharacters`, `bSunLightFromSky` and their `NV_*` variables) still work; a value set in the graphics settings
wins over them.
