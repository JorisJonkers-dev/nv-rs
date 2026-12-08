// SPDX-License-Identifier: GPL-3.0-only
//! The bench route's places (`docs/fork/scenes/bench-route.toml`) against the game's own data: each place's `ref` or
//! `door` is a placed reference of the base game (or of the add-on the place names), persistent (a form at any time, so
//! the engine resolves it wherever the player is), in a world space or cell players reach, and on the ground, not an
//! aerial point:
//! - a `ref` is an `XMarker` or `XMarkerHeading` (what the game's scripts stand people on), in a world space, with a
//!   placed actor standing within a few hundred units of its height close by;
//! - a `door` leads somewhere (a teleport), and the arrival stands at the height of the door it leads to, beside it.
//!
//! ```text
//! NV_DATA="…/Fallout New Vegas/Data" cargo test -p esm --test bench_route_real -- --ignored --nocapture
//! ```

use esm::record::flags;
use esm::{sig, FormId, FourCC, Plugin, Record, RecordEntry};
use std::path::PathBuf;

const ROUTE: &str = include_str!("../../../docs/fork/scenes/bench-route.toml");

/// One place of the route file: its name, the reference or door, the add-on it needs.
struct Place {
    name: String,
    reference: Option<String>,
    door: Option<String>,
    plugin: Option<String>,
}

/// The few keys this check reads, from the route file's `[[place]]` tables (`key = "value"` lines).
fn places(text: &str) -> Vec<Place> {
    let mut out: Vec<Place> = Vec::new();
    for line in text.lines().map(str::trim) {
        if line == "[[place]]" {
            out.push(Place {
                name: String::new(),
                reference: None,
                door: None,
                plugin: None,
            });
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim().trim_matches('"').to_string();
        let Some(p) = out.last_mut() else { continue };
        match key.trim() {
            "name" => p.name = value,
            "ref" => p.reference = Some(value),
            "door" => p.door = Some(value),
            "plugin" => p.plugin = Some(value),
            _ => {}
        }
    }
    out
}

fn position(r: &Record) -> [f32; 3] {
    let d = &r
        .get(FourCC::new(b"DATA"))
        .expect("a placed reference's DATA")
        .data;
    let f = |i: usize| f32::from_le_bytes(d[i * 4..i * 4 + 4].try_into().unwrap());
    [f(0), f(1), f(2)]
}

fn editor_id(p: &Plugin, id: FormId) -> String {
    p.get(id)
        .and_then(|e| p.editor_id_of(e).ok().flatten())
        .unwrap_or_default()
}

/// The persistent placed reference `name` of `plugin`, with its record.
fn reference<'a>(plugin: &'a Plugin, name: &str, place: &str) -> (&'a RecordEntry, Record) {
    let entry = plugin
        .find_by_editor_id(name, Some(sig::REFR))
        .unwrap()
        .unwrap_or_else(|| panic!("{place}: `{name}` is a placed reference"));
    assert!(
        entry.header.flags & flags::PERSISTENT != 0,
        "{place}: `{name}` is persistent (a form wherever the player is)"
    );
    assert!(
        !entry.header.is_deleted(),
        "{place}: `{name}` is not deleted"
    );
    (entry, plugin.record(entry).unwrap())
}

#[test]
fn the_route_file_names_each_place_by_reference_or_door() {
    let p = places(ROUTE);
    assert_eq!(p.len(), 5);
    assert!(p.iter().all(|p| p.reference.is_some() != p.door.is_some()));
}

#[test]
#[ignore = "needs the player's FalloutNV.esm and OldWorldBlues.esm (set NV_DATA)"]
fn each_place_of_the_route_stands_on_reachable_ground() {
    let data = PathBuf::from(std::env::var("NV_DATA").expect("NV_DATA: the game's Data folder"));
    let open = |file: &str| Plugin::open(data.join(file)).unwrap_or_else(|e| panic!("{file}: {e}"));
    let base = open("FalloutNV.esm");
    for place in places(ROUTE) {
        let addon = place.plugin.as_deref().map(open);
        let plugin = addon.as_ref().unwrap_or(&base);
        let name = &place.name;
        if let Some(r) = &place.reference {
            let (entry, record) = reference(plugin, r, name);
            let world = entry
                .world
                .expect("a marker of a world space (an exterior)");
            let kind = record
                .get(FourCC::new(b"NAME"))
                .map(|s| u32::from_le_bytes(s.data[0..4].try_into().unwrap()))
                .map(|id| editor_id(&base, FormId(id)))
                .unwrap_or_default();
            assert!(
                kind == "XMarker" || kind == "XMarkerHeading",
                "{name}: `{r}` is a marker people are put on, not `{kind}` (a map marker floats)"
            );
            let at = position(&record);
            // People stand close by at the marker's height: the marker is on the ground they stand on.
            let near = plugin
                .records_of_type(FourCC::new(b"ACHR"))
                .filter(|e| e.world == Some(world))
                .filter_map(|e| plugin.record(e).ok())
                .map(|r| position(&r))
                .filter(|p| ((p[0] - at[0]).powi(2) + (p[1] - at[1]).powi(2)).sqrt() < 3000.0)
                .map(|p| (p[2] - at[2]).abs())
                .fold(f32::INFINITY, f32::min);
            assert!(
                near < 200.0,
                "{name}: `{r}` is {near} units off the height of the people beside it"
            );
            println!("{name}: `{r}` in {} at {at:?}", editor_id(plugin, world));
        } else if let Some(d) = &place.door {
            let (entry, record) = reference(plugin, d, name);
            let tel = &record
                .get(FourCC::new(b"XTEL"))
                .unwrap_or_else(|| panic!("{name}: `{d}` leads somewhere (a teleport)"))
                .data;
            let f = |i: usize| f32::from_le_bytes(tel[i..i + 4].try_into().unwrap());
            let arrival = [f(4), f(8), f(12)];
            let other = FormId(u32::from_le_bytes(tel[0..4].try_into().unwrap()));
            let other = plugin.get(other).expect("the door it leads to");
            let to = position(&plugin.record(other).unwrap());
            let off = ((arrival[0] - to[0]).powi(2) + (arrival[1] - to[1]).powi(2)).sqrt();
            assert!(
                off < 512.0 && (arrival[2] - to[2]).abs() < 128.0,
                "{name}: the arrival of `{d}` stands beside the door it leads to"
            );
            let into = other
                .world
                .map(|w| editor_id(plugin, w))
                .or(other.cell.map(|c| editor_id(plugin, c)))
                .unwrap_or_default();
            assert!(
                !into.is_empty(),
                "{name}: `{d}` leads into a world space or a cell"
            );
            println!(
                "{name}: `{d}` (in {}) leads into {into} at {arrival:?}",
                entry
                    .world
                    .or(entry.cell)
                    .map(|w| editor_id(plugin, w))
                    .unwrap_or_default()
            );
        }
    }
}
