// SPDX-License-Identifier: GPL-3.0-only
//! The LOD Flicker Fix pack's shaders (nv-rs#1331): `shaders.reversed_depth` turns the depth range round,
//! which only the pack's replacement shaders expect. The game's own shaders under the reversed range
//! draw a broken picture (fog over most of an exterior, near objects washed out), so the setting is
//! taken only when every shader of the pack is among the loose shaders, and one log line names what
//! is missing otherwise.
//!
//! The names are the files under `Shaders/Loose/` of the pack as published (LOD Flicker Fix - NVSE,
//! Nexus Mods New Vegas mod 91705, version 1.2.1; its plugin's source, pr0bability/fnv-lod-flicker-fix,
//! holds no shaders). Read from an installed copy of that archive; only the names are used.

use std::collections::BTreeSet;
use std::path::Path;

/// Every shader the pack installs under `Data\\Shaders\\Loose\\`.
pub const SHADERS: &[&str] = &[
    "DISTLOD2002.vso",
    "DISTLOD2003.vso",
    "DISTTREE.vso",
    "GRASS2000.vso",
    "GRASS2001.vso",
    "GRASS2002.vso",
    "GRASS2003.vso",
    "GRASS2004.vso",
    "GRASS2005.vso",
    "GRASS2006.vso",
    "GRASS2007.vso",
    "GRASS2008.vso",
    "GRASS2009.vso",
    "GRASS2010.vso",
    "GRASS2011.vso",
    "GRASS2012.vso",
    "GRASS2013.vso",
    "GRASS2014.vso",
    "GRASS2015.vso",
    "GRASS2016.vso",
    "GRASS2017.vso",
    "GRASS2018.vso",
    "GRASS2019.vso",
    "GRASS2020.vso",
    "GRASS2021.vso",
    "GRASS2022.vso",
    "GRASS2023.vso",
    "GRASS23x000.vso",
    "GRASS23x001.vso",
    "GRASS23x002.vso",
    "GRASS23x003.vso",
    "GRASS23x004.vso",
    "GRASS23x005.vso",
    "GRASS23x006.vso",
    "GRASS23x007.vso",
    "GRASS23x008.vso",
    "GRASS23x009.vso",
    "GRASS23x010.vso",
    "GRASS23x011.vso",
    "GRASS23x012.vso",
    "GRASS23x013.vso",
    "GRASS23x014.vso",
    "GRASS23x015.vso",
    "GRASS23x016.vso",
    "GRASS23x017.vso",
    "GRASS23x018.vso",
    "GRASS23x019.vso",
    "GRASS23x020.vso",
    "GRASS23x021.vso",
    "GRASS23x022.vso",
    "GRASS23x023.vso",
    "NOLIGHT000.vso",
    "NOLIGHT001.vso",
    "NOLIGHT002.vso",
    "NOLIGHT003.vso",
    "NOLIGHT004.vso",
    "NOLIGHT005.vso",
    "NOLIGHT006.vso",
    "NOLIGHT007.vso",
    "NOLIGHT008.vso",
    "NOLIGHT009.vso",
    "NOLIGHT010.vso",
    "NOLIGHT011.vso",
    "NOLIGHT012.vso",
    "NOLIGHT013.vso",
    "NOLIGHT014.vso",
    "NOLIGHT015.vso",
    "NOLIGHT016.vso",
    "NOLIGHT017.vso",
    "NOLIGHT018.vso",
    "NOLIGHT019.vso",
    "PAR2000.vso",
    "PAR2001.vso",
    "PAR2002.vso",
    "PAR2003.vso",
    "PAR2004.vso",
    "PAR2005.vso",
    "PAR2006.vso",
    "PAR2007.vso",
    "SKIN2000.vso",
    "SKIN2001.vso",
    "SKIN2002.vso",
    "SKIN2003.vso",
    "SKIN2004.vso",
    "SKIN2005.vso",
    "SKIN2006.vso",
    "SKIN2007.vso",
    "SKIN2020.vso",
    "SKIN2021.vso",
    "SKIN2022.vso",
    "SKIN2023.vso",
    "SKIN2024.vso",
    "SKIN2025.vso",
    "SKY.pso",
    "SKY.vso",
    "SKYCLOUDS.vso",
    "SKYCLOUDSFADE.vso",
    "SKYCLOUDSI.vso",
    "SKYFAR.vso",
    "SKYMM.vso",
    "SKYOCC.vso",
    "SKYQUADSI.vso",
    "SKYSHORIZFADE.pso",
    "SKYSI.pso",
    "SKYSICLOUDS.pso",
    "SKYSISUN.pso",
    "SKYSTARS.vso",
    "SKYSUNOCCL.pso",
    "SKYT.vso",
    "SKYTEX.pso",
    "SKYTEXFADE.pso",
    "SLS1011.vso",
    "SLS1013.vso",
    "SLS1015.vso",
    "SLS1017.vso",
    "SLS1018.vso",
    "SLS1S001.vso",
    "SLS1S002.vso",
    "SLS1S012.vso",
    "SLS1S013.vso",
    "SLS1S015.vso",
    "SLS2000.vso",
    "SLS2001.vso",
    "SLS2002.vso",
    "SLS2003.vso",
    "SLS2004.vso",
    "SLS2005.vso",
    "SLS2006.vso",
    "SLS2007.vso",
    "SLS2008.vso",
    "SLS2009.vso",
    "SLS2010.vso",
    "SLS2011.vso",
    "SLS2012.vso",
    "SLS2013.vso",
    "SLS2014.vso",
    "SLS2015.vso",
    "SLS2016.vso",
    "SLS2017.vso",
    "SLS2018.vso",
    "SLS2019.vso",
    "SLS2020.vso",
    "SLS2021.vso",
    "SLS2022.vso",
    "SLS2023.vso",
    "SLS2024.vso",
    "SLS2025.vso",
    "SLS2026.vso",
    "SLS2027.vso",
    "SLS2050.vso",
    "SLS2051.vso",
    "SLS2052.vso",
    "SLS2080.vso",
    "SLS2087.vso",
    "SLS2088.vso",
    "SLS2089.vso",
    "SLS2090.vso",
    "SLS2091.vso",
    "SLS2100.vso",
    "SLS2101.vso",
    "SLS2102.vso",
    "SM3000.pso",
    "SM3000.vso",
    "SM3001.pso",
    "SM3001.vso",
    "SM3002.pso",
    "SM3002.vso",
    "SM3003.pso",
    "SM3003.vso",
    "SM3004.pso",
    "SM3004.vso",
    "SM3005.pso",
    "SM3005.vso",
    "SM3006.pso",
    "SM3006.vso",
    "SM3007.pso",
    "SM3007.vso",
    "SM3008.pso",
    "SM3008.vso",
    "SM3009.pso",
    "SM3009.vso",
    "SM3010.pso",
    "SM3010.vso",
    "SM3011.pso",
    "SM3011.vso",
    "SM3012.pso",
    "SM3012.vso",
    "SM3013.pso",
    "SM3013.vso",
    "SM3014.pso",
    "SM3014.vso",
    "SM3015.pso",
    "SM3015.vso",
    "SM3016.pso",
    "SM3016.vso",
    "SM3017.pso",
    "SM3018.pso",
    "SM3019.pso",
    "SM3020.pso",
    "SM3021.pso",
    "SM3022.pso",
    "SM3023.pso",
    "SM3037.pso",
    "SM3047.vso",
    "SM3048.vso",
    "SM3LL000.pso",
    "SM3LL001.pso",
    "SM3LL002.pso",
    "SM3LL003.pso",
    "SM3LL004.pso",
    "SM3LL005.pso",
    "SM3LL006.pso",
    "SM3LL007.pso",
    "SM3LL008.pso",
    "SM3LL009.pso",
    "SM3LL010.pso",
    "SM3LL011.pso",
    "SM3LL012.pso",
    "SM3LL013.pso",
    "SM3LL014.pso",
    "SM3LL015.pso",
    "SM3LL016.pso",
    "SM3LL017.pso",
    "SM3LL018.pso",
    "SM3LL019.pso",
    "SM3LL020.pso",
    "SM3LL021.pso",
    "SM3LL022.pso",
    "SM3LL023.pso",
    "STB1009.vso",
    "STB2004.vso",
    "STB2005.vso",
    "STB2006.vso",
    "STB2007.vso",
    "STB2008.vso",
    "STB2009.vso",
    "STB2010.vso",
    "STB2011.vso",
    "STFROND001.vso",
    "STFROND003.vso",
    "STLEAF001.vso",
    "STLEAF003.vso",
];

/// The pack's shaders not found in `loose` (the data folder's `Shaders/Loose`), names compared
/// without case as the game's file finder does. A folder that cannot be read lacks them all.
pub fn missing(loose: &Path) -> Vec<&'static str> {
    let present: BTreeSet<String> = std::fs::read_dir(loose)
        .map(|d| {
            d.flatten()
                .map(|e| e.file_name().to_string_lossy().to_ascii_lowercase())
                .collect()
        })
        .unwrap_or_default();
    SHADERS
        .iter()
        .copied()
        .filter(|n| !present.contains(&n.to_ascii_lowercase()))
        .collect()
}

/// The shaders levels after the pack check, and the log line for a mismatch: reversed depth (and so
/// Depth Resolve) asked for while shaders of the pack are missing is left out, with the missing ones
/// named (the first five and a count); the whole pack among the loose shaders without reversed depth
/// draws wrongly too, and is said.
pub fn gate(
    mut levels: super::shaders::Levels,
    missing: &[&str],
) -> (super::shaders::Levels, Option<String>) {
    if levels.reversed_depth && !missing.is_empty() {
        let shown: Vec<&str> = missing.iter().take(5).copied().collect();
        let more = missing.len().saturating_sub(shown.len());
        let line = format!(
            "nv-rs: graphics: shaders.reversed_depth needs the LOD Flicker Fix pack's shaders in Data\\Shaders\\Loose; {} of {} missing ({}{}); the depth range stays the game's (nv-rs#1331)",
            missing.len(),
            SHADERS.len(),
            shown.join(", "),
            if more > 0 { format!(" and {more} more") } else { String::new() },
        );
        levels.reversed_depth = false;
        levels.depth_resolve = false;
        levels.loose_shaders = levels.loose_asked;
        return (levels, Some(line));
    }
    if !levels.reversed_depth && levels.loose_shaders && missing.is_empty() {
        return (
            levels,
            Some("nv-rs: graphics: the LOD Flicker Fix pack's shaders are among the loose shaders; they expect shaders.reversed_depth, which is off (nv-rs#1331)".to_string()),
        );
    }
    (levels, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn levels(loose: bool, reversed: bool) -> super::super::shaders::Levels {
        super::super::shaders::Levels {
            loose_asked: loose,
            loose_shaders: loose || reversed,
            reversed_depth: reversed,
            depth_resolve: reversed,
        }
    }

    #[test]
    fn the_pack_is_found_without_case_and_what_lacks_is_named() {
        let dir = std::env::temp_dir().join(format!("nv-lff-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(
            missing(&dir).len(),
            SHADERS.len(),
            "an empty folder lacks them all"
        );
        for n in SHADERS {
            std::fs::write(dir.join(n.to_ascii_lowercase()), b"").unwrap();
        }
        assert!(missing(&dir).is_empty(), "every name, in any case");
        std::fs::remove_file(dir.join("skytexfade.pso")).unwrap();
        assert_eq!(missing(&dir), ["SKYTEXFADE.pso"]);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(missing(&dir).len(), SHADERS.len(), "no folder");
    }

    #[test]
    fn reversed_depth_is_left_out_without_the_pack_and_said() {
        let (l, line) = gate(levels(false, true), &["SKY.pso", "SKYTEX.pso"]);
        assert!(
            !l.reversed_depth && !l.depth_resolve && !l.loose_shaders,
            "{l:?}"
        );
        let line = line.expect("one line");
        assert!(
            line.contains("2 of 242 missing (SKY.pso, SKYTEX.pso)"),
            "{line}"
        );
        let (l, _) = gate(levels(true, true), &["SKY.pso"]);
        assert!(
            l.loose_shaders && !l.reversed_depth,
            "loose shaders chosen on their own stay on"
        );
        let many: Vec<&str> = SHADERS.iter().copied().take(7).collect();
        assert!(gate(levels(false, true), &many)
            .1
            .unwrap()
            .contains("and 2 more"));
        assert_eq!(
            gate(levels(false, true), &[]),
            (levels(false, true), None),
            "the whole pack: taken"
        );
        assert_eq!(
            gate(levels(false, false), &["SKY.pso"]),
            (levels(false, false), None),
            "nothing asked"
        );
        let (l, line) = gate(levels(true, false), &[]);
        assert!(!l.reversed_depth && line.unwrap().contains("expect shaders.reversed_depth"));
    }

    #[test]
    fn the_list_is_the_pack_s() {
        assert_eq!(SHADERS.len(), 242);
        let set: BTreeSet<&str> = SHADERS.iter().copied().collect();
        assert_eq!(set.len(), SHADERS.len(), "each name once");
        for n in [
            "SKY.pso",
            "SKYTEX.pso",
            "SKYTEXFADE.pso",
            "DISTLOD2002.vso",
            "SM3LL023.pso",
        ] {
            assert!(set.contains(n), "{n}");
        }
    }
}
