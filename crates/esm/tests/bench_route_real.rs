// SPDX-License-Identifier: GPL-3.0-only
//! The bench route's places (`docs/fork/scenes/bench-route.toml`) against the game's own data: each place's `ref` or
//! `door` is a placed reference of the base game (or of the add-on the place names), persistent (a form at any time, so
//! the engine resolves it wherever the player is), in a world space or cell players reach, and on the ground, not an
//! aerial point:
//! - a `ref` is an `XMarker` or `XMarkerHeading` (what the game's scripts stand people on), in a world space, with a
//!   placed actor standing within a few hundred units of its height close by;
//! - a `door` leads somewhere (a teleport), and the arrival stands at the height of the door it leads to, beside it.
//!
//! Each place's route (`[[route]]`: the walk the game's pathing plans there) names references that exist: persistent
//! placed references of the place's plugin, in the route's world space, within a walk of the place.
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
    let mut in_place = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with("[[") {
            in_place = line == "[[place]]";
        }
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
        if !in_place {
            continue;
        }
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

/// One route of the file: its place, world and the references it names (`from`, `via` and `to` as references; this file
/// names no doors or points in its routes).
struct Route {
    name: String,
    world: String,
    refs: Vec<String>,
}

/// The `[[route]]` tables: `name`, `world`, and the quoted names of `from`, `via` and `to`.
fn routes(text: &str) -> Vec<Route> {
    let mut out: Vec<Route> = Vec::new();
    let mut in_route = false;
    for line in text
        .lines()
        .map(|l| l.split('#').next().unwrap_or("").trim())
    {
        if line.starts_with("[[") {
            in_route = line == "[[route]]";
            if in_route {
                out.push(Route {
                    name: String::new(),
                    world: String::new(),
                    refs: Vec::new(),
                });
            }
            continue;
        }
        let (Some(r), Some((key, value))) = (out.last_mut(), line.split_once('=')) else {
            continue;
        };
        if !in_route {
            continue;
        }
        let quoted = || {
            value
                .split('"')
                .skip(1)
                .step_by(2)
                .map(String::from)
                .collect::<Vec<_>>()
        };
        match key.trim() {
            "name" => r.name = quoted().concat(),
            "world" => r.world = quoted().concat(),
            "from" | "via" | "to" => r.refs.extend(quoted()),
            "from_door" | "to_door" => panic!("{}: the check reads references only", r.name),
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
fn each_place_has_a_route_that_names_where_it_goes() {
    let p = places(ROUTE);
    let r = routes(ROUTE);
    assert_eq!(r.len(), p.len());
    for (place, route) in p.iter().zip(&r) {
        assert_eq!(
            route.name, place.name,
            "the routes are in the places' order"
        );
        assert!(
            !route.world.is_empty() && !route.refs.is_empty(),
            "{}",
            route.name
        );
    }
}

/// Where a place stands, in its plugin's data: a reference's position, or a door's arrival; with the world space.
fn standing(plugin: &Plugin, place: &Place) -> ([f32; 3], FormId) {
    if let Some(r) = &place.reference {
        let (entry, record) = reference(plugin, r, &place.name);
        (position(&record), entry.world.expect("a world space"))
    } else {
        let d = place.door.as_ref().expect("a reference or a door");
        let (_, record) = reference(plugin, d, &place.name);
        let tel = &record.get(FourCC::new(b"XTEL")).expect("a teleport").data;
        let f = |i: usize| f32::from_le_bytes(tel[i..i + 4].try_into().unwrap());
        let other = FormId(u32::from_le_bytes(tel[0..4].try_into().unwrap()));
        let world = plugin
            .get(other)
            .and_then(|e| e.world)
            .expect("a door into a world space");
        ([f(4), f(8), f(12)], world)
    }
}

#[test]
#[ignore = "needs the player's FalloutNV.esm and OldWorldBlues.esm (set NV_DATA)"]
fn every_reference_of_every_route_exists_in_the_routes_world_within_a_walk_of_its_place() {
    let data = PathBuf::from(std::env::var("NV_DATA").expect("NV_DATA: the game's Data folder"));
    let open = |file: &str| Plugin::open(data.join(file)).unwrap_or_else(|e| panic!("{file}: {e}"));
    let base = open("FalloutNV.esm");
    let all = places(ROUTE);
    for route in routes(ROUTE) {
        let place = all
            .iter()
            .find(|p| p.name == route.name)
            .expect("the route's place");
        let addon = place.plugin.as_deref().map(open);
        let plugin = addon.as_ref().unwrap_or(&base);
        let (start, world) = standing(plugin, place);
        assert_eq!(
            editor_id(plugin, world),
            route.world,
            "{}: the place stands in the route's world",
            route.name
        );
        let mut at = start;
        let mut walk = 0.0f32;
        for r in &route.refs {
            let (entry, record) = reference(plugin, r, &route.name);
            assert_eq!(
                entry.world,
                Some(world),
                "{}: `{r}` is in {}",
                route.name,
                route.world
            );
            let next = position(&record);
            walk += ((next[0] - at[0]).powi(2) + (next[1] - at[1]).powi(2)).sqrt();
            assert!(
                (next[2] - at[2]).abs() < 600.0,
                "{}: `{r}` is on the ground the walk is on ({} units up or down)",
                route.name,
                next[2] - at[2]
            );
            at = next;
        }
        // Inside the cells loaded around the player (uGridsToLoad 5: two cells, 8192 units, each way), so the pathing
        // finds the whole path at once.
        assert!(
            walk < 8000.0,
            "{}: the walk is {walk} units in a straight line",
            route.name
        );
        println!(
            "{}: {} references in {}, {walk:.0} units",
            route.name,
            route.refs.len(),
            route.world
        );
    }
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
