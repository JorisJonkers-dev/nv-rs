// SPDX-License-Identifier: GPL-3.0-only
//! Routes: the walk at a bench place, planned once with the game's own pathing (the navmesh search NPCs use) and stored
//! as points in the place file, then replayed at a fixed speed in every run (Raul's Toolbox #1006).
//!
//! A route belongs to the place of the same name:
//! ```toml
//! [[route]]
//! name = "goodsprings"              # the place it walks from (where the player stands once it has arrived)
//! world = "WastelandNV"             # the world space it is in (the bake refuses another)
//! from = "SomeMarkerRef"            # optional: start at a reference instead of where the place stands; or
//! # from_door = "SomeDoorRef"       #   where a door leads, or from = [x, y, z], a point
//! via = ["TrudyPositionMarker"]     # optional: references or [x, y, z] points to pass, in order
//! to = "RingoPositionMarker"        # the end: a reference, `to_door = "..."` or `to = [x, y, z]`
//! speed = 1.5                       # units a frame (default 1.5)
//! plugin_hash = "1f0c..."           # written by the bake: the load order the points were planned in
//! points = [[x, y, z], ...]         # written by the bake: the path's nodes
//! ```
//! A run whose load order hashes to something other than `plugin_hash` (or a route without points) plans the route
//! again at the place, with the game's pathing, before it walks it ([`Route::baked_for`]).

use crate::places::aim;

/// Units the player moves each frame along a route by default. At 60 frames a second this is 90 units a second, about a
/// walk (a chosen pace, not read from the game): the bench's 3000 timed frames then cover about 4500 units.
pub const DEFAULT_ROUTE_SPEED: f64 = 1.5;

/// Units of route the heading is taken over: the player faces along the chord from half of this behind to half of this
/// ahead, so a corner of the path turns the view over about 200 units instead of at once.
pub const HEADING_SPAN: f64 = 200.0;

/// One end or waypoint of a route.
#[derive(Clone, Debug, PartialEq)]
pub enum RouteEnd {
    /// A placed reference (editor id, or form id in hex): its position.
    Ref(String),
    /// A door reference: where its teleport leads.
    Door(String),
    /// A point in the route's world space.
    Point([f64; 3]),
}

impl RouteEnd {
    /// The end as the place file writes it, for log lines.
    pub fn describe(&self) -> String {
        match self {
            RouteEnd::Ref(r) => r.clone(),
            RouteEnd::Door(d) => format!("through {d}"),
            RouteEnd::Point(p) => format!("[{:.0}, {:.0}, {:.0}]", p[0], p[1], p[2]),
        }
    }
}

/// A place's route.
#[derive(Clone, Debug, PartialEq)]
pub struct Route {
    /// The place it belongs to.
    pub name: String,
    /// The world space's editor id.
    pub world: String,
    /// Where it starts; `None`: where the player stands once the place is reached.
    pub from: Option<RouteEnd>,
    /// What it passes, in order.
    pub via: Vec<RouteEnd>,
    /// Where it ends.
    pub to: RouteEnd,
    /// Units a frame.
    pub speed: f64,
    /// The planned path, from the first node to the last; empty before a bake.
    pub points: Vec<[f64; 3]>,
    /// The load order the points were planned in ([`load_order_hash`]).
    pub plugin_hash: Option<String>,
}

impl Route {
    /// The legs to plan, each from one waypoint to the next: `(from, to)`, a `None` from being where the player stands.
    pub fn legs(&self) -> Vec<(Option<&RouteEnd>, &RouteEnd)> {
        let mut stops: Vec<&RouteEnd> = self.via.iter().collect();
        stops.push(&self.to);
        let mut legs = Vec::with_capacity(stops.len());
        let mut from = self.from.as_ref();
        for stop in stops {
            legs.push((from, stop));
            from = Some(stop);
        }
        legs
    }

    /// The stored points are good for the load order hashing to `hash`: there are points, and they were planned in it.
    /// Otherwise the run plans the route again.
    pub fn baked_for(&self, hash: &str) -> bool {
        self.points.len() >= 2 && self.plugin_hash.as_deref() == Some(hash)
    }
}

/// The hash of a load order: FNV-1a (64 bits) over the plugin file names in load order, lower case, each followed by a
/// line break; 16 hex digits. A plugin added, removed or moved changes it, so a route is planned again.
pub fn load_order_hash<S: AsRef<str>>(plugins: &[S]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for name in plugins {
        for b in name.as_ref().to_ascii_lowercase().bytes().chain(*b"\n") {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    format!("{h:016x}")
}

fn dist(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2) + (b[2] - a[2]).powi(2)).sqrt()
}

/// The length of the path through `points`.
pub fn route_length(points: &[[f64; 3]]) -> f64 {
    points.windows(2).map(|w| dist(w[0], w[1])).sum()
}

/// The point `d` units along `points`, held at the first point before it and at the last after it (one way: a route
/// does not loop).
pub fn route_point(points: &[[f64; 3]], d: f64) -> Option<[f64; 3]> {
    let first = *points.first()?;
    if d <= 0.0 {
        return Some(first);
    }
    let mut left = d;
    for w in points.windows(2) {
        let len = dist(w[0], w[1]);
        if left <= len && len > 0.0 {
            let t = left / len;
            return Some([
                w[0][0] + (w[1][0] - w[0][0]) * t,
                w[0][1] + (w[1][1] - w[0][1]) * t,
                w[0][2] + (w[1][2] - w[0][2]) * t,
            ]);
        }
        left -= len;
    }
    points.last().copied()
}

/// Where the player is `d` units along the route and which way it faces: the position on the path, and the heading
/// (degrees, 0 north, clockwise) of the chord over [`HEADING_SPAN`] around it (held inside the path at its ends). A path
/// with no length faces north.
pub fn route_pose(points: &[[f64; 3]], d: f64) -> Option<(f64, [f64; 3])> {
    let at = route_point(points, d)?;
    let total = route_length(points);
    let half = HEADING_SPAN / 2.0;
    let (mut a, mut b) = ((d - half).max(0.0), (d + half).min(total));
    // At an end the chord keeps its full span inside the path, so the heading does not swing on the last few units.
    if b - a < HEADING_SPAN {
        if a <= 0.0 {
            b = HEADING_SPAN.min(total);
        } else {
            a = (total - HEADING_SPAN).max(0.0);
        }
    }
    let (pa, pb) = (route_point(points, a)?, route_point(points, b)?);
    let heading = if (pb[0] - pa[0]).hypot(pb[1] - pa[1]) > 1e-6 {
        aim(pa, pb).0
    } else {
        0.0
    };
    Some((heading, at))
}

/// A bench's walk along a route at `frame` (0 based, from the place's first soak frame): the warm-up's `warmup` frames
/// stand at the route's start facing along it; then the timed frames walk it once, one way, `speed` units a frame, and
/// stand at its end when it is walked. Every run makes the same moves in the same frames. Returns `(heading, position,
/// what it is doing)`.
pub fn route_walk_pose(
    frame: u32,
    warmup: u32,
    speed: f64,
    points: &[[f64; 3]],
) -> Option<(f64, [f64; 3], &'static str)> {
    if frame < warmup {
        let (h, at) = route_pose(points, 0.0)?;
        return Some((h, at, "standing at the route's start"));
    }
    let d = f64::from(frame - warmup + 1) * speed;
    let (h, at) = route_pose(points, d)?;
    let what = if d >= route_length(points) {
        "at the route's end"
    } else {
        "walking the route"
    };
    Some((h, at, what))
}

/// The legs' points as one path: a leg that starts where the one before ended does not repeat that point.
pub fn join_legs(legs: Vec<Vec<[f64; 3]>>) -> Vec<[f64; 3]> {
    let mut out: Vec<[f64; 3]> = Vec::new();
    for leg in legs {
        for p in leg {
            if out.last().is_none_or(|q| dist(*q, p) > 0.5) {
                out.push(p);
            }
        }
    }
    out
}

/// What a run did with a place's route, as the routes file (`NV_SCENE_ROUTES`) says it.
#[derive(Clone, Debug, PartialEq)]
pub enum RouteRow {
    /// The route was walked: `baked` when it was planned in this run, otherwise its points came from the place file.
    Walked {
        place: String,
        world: String,
        baked: bool,
        plugin_hash: String,
        points: Vec<[f64; 3]>,
    },
    /// The game's pathing found no path: the place was skipped.
    NoPath { place: String, why: String },
}

impl RouteRow {
    pub fn place(&self) -> &str {
        match self {
            RouteRow::Walked { place, .. } | RouteRow::NoPath { place, .. } => place,
        }
    }
}

fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

/// The routes file: one JSON document, a route a line, which Raul's Toolbox draws as a map of each place's walk:
/// ```json
/// {"schema":"nv-rs-scene-routes/1","routes":[
/// {"place":"goodsprings","world":"WastelandNV","baked":true,"plugin_hash":"…","length":2804.1,"points":[[x,y,z],…]},
/// {"place":"big-mt","no_path":"…"}
/// ]}
/// ```
pub fn routes_json(rows: &[RouteRow]) -> String {
    let mut out = String::from("{\"schema\":\"nv-rs-scene-routes/1\",\"routes\":[\n");
    for (i, row) in rows.iter().enumerate() {
        if i > 0 {
            out.push_str(",\n");
        }
        match row {
            RouteRow::Walked {
                place,
                world,
                baked,
                plugin_hash,
                points,
            } => {
                let pts: Vec<String> = points
                    .iter()
                    .map(|p| format!("[{:.1},{:.1},{:.1}]", p[0], p[1], p[2]))
                    .collect();
                out.push_str(&format!(
                    "{{\"place\":\"{}\",\"world\":\"{}\",\"baked\":{baked},\"plugin_hash\":\"{}\",\"length\":{:.1},\"points\":[{}]}}",
                    escape(place),
                    escape(world),
                    escape(plugin_hash),
                    route_length(points),
                    pts.join(",")
                ));
            }
            RouteRow::NoPath { place, why } => out.push_str(&format!(
                "{{\"place\":\"{}\",\"no_path\":\"{}\"}}",
                escape(place),
                escape(why)
            )),
        }
    }
    out.push_str("\n]}\n");
    out
}

/// Reads a routes file [`routes_json`] wrote (its own shape: a route a line).
pub fn read_routes_json(text: &str) -> Result<Vec<RouteRow>, String> {
    if !text.contains("\"schema\":\"nv-rs-scene-routes/1\"") {
        return Err("not a routes file (no nv-rs-scene-routes/1 schema)".into());
    }
    let mut rows = Vec::new();
    for line in text.lines().filter(|l| l.contains("\"place\":")) {
        let place = crate::json_lite::fields(line, &["place"])?.remove(0);
        if let Ok(mut why) = crate::json_lite::fields(line, &["no_path"]) {
            rows.push(RouteRow::NoPath {
                place,
                why: why.remove(0),
            });
            continue;
        }
        let v = crate::json_lite::fields(line, &["world", "plugin_hash"])?;
        let baked = line.contains("\"baked\":true");
        let start = line
            .find("\"points\":[")
            .ok_or_else(|| format!("route {place}: no points"))?
            + "\"points\":[".len();
        let end = line[start..]
            .rfind("]]")
            .map(|e| start + e + 1)
            .unwrap_or(start);
        let mut points = Vec::new();
        for item in line[start..end].split(']') {
            let item = item.trim_start_matches([',', '[']);
            if item.trim().is_empty() {
                continue;
            }
            let n: Vec<f64> = item
                .split(',')
                .map(|x| x.trim().parse::<f64>())
                .collect::<Result<_, _>>()
                .map_err(|e| format!("route {place}: a point: {e}"))?;
            if n.len() != 3 {
                return Err(format!("route {place}: a point is three numbers"));
            }
            points.push([n[0], n[1], n[2]]);
        }
        rows.push(RouteRow::Walked {
            place,
            world: v[0].clone(),
            baked,
            plugin_hash: v[1].clone(),
            points,
        });
    }
    Ok(rows)
}

/// The place file `text` with each route of `rows` that was walked given its points and load order hash: the
/// `points` and `plugin_hash` lines of its `[[route]]` table are replaced (or added at the table's end); every other line
/// is kept as it was. A route the rows do not name, or one with no path, is left alone.
pub fn fill_routes(text: &str, rows: &[RouteRow]) -> String {
    let walked = |name: &str| {
        rows.iter().find_map(|r| match r {
            RouteRow::Walked {
                place,
                plugin_hash,
                points,
                ..
            } if place == name && points.len() >= 2 => Some((plugin_hash.clone(), points.clone())),
            _ => None,
        })
    };
    let lines: Vec<&str> = text.lines().collect();
    let mut out: Vec<String> = Vec::with_capacity(lines.len() + 8);
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        out.push(line.to_string());
        i += 1;
        if line.trim() != "[[route]]" {
            continue;
        }
        // The table: up to the next table header.
        let mut table: Vec<&str> = Vec::new();
        while i < lines.len() && !lines[i].trim_start().starts_with("[[") {
            table.push(lines[i]);
            i += 1;
        }
        let key = |l: &str| {
            let l = l.split('#').next().unwrap_or("");
            l.split_once('=').map(|(k, _)| k.trim().to_string())
        };
        let name = table.iter().find_map(|l| {
            (key(l).as_deref() == Some("name")).then(|| {
                l.split_once('=')
                    .map(|(_, v)| {
                        v.split('#')
                            .next()
                            .unwrap_or("")
                            .trim()
                            .trim_matches('"')
                            .to_string()
                    })
                    .unwrap_or_default()
            })
        });
        let fill = name.as_deref().and_then(walked);
        let Some((hash, points)) = fill else {
            out.extend(table.iter().map(|l| l.to_string()));
            continue;
        };
        // Keep the table's lines but the two the bake writes; trailing blank lines stay after the new ones.
        let mut kept: Vec<String> = table
            .iter()
            .filter(|l| !matches!(key(l).as_deref(), Some("points" | "plugin_hash")))
            .map(|l| l.to_string())
            .collect();
        let mut trailing = Vec::new();
        while kept.last().is_some_and(|l| l.trim().is_empty()) {
            trailing.push(kept.pop().unwrap_or_default());
        }
        out.extend(kept);
        out.push(format!("plugin_hash = \"{hash}\""));
        let pts: Vec<String> = points
            .iter()
            .map(|p| format!("[{:.1}, {:.1}, {:.1}]", p[0], p[1], p[2]))
            .collect();
        out.push(format!("points = [{}]", pts.join(", ")));
        out.extend(trailing);
    }
    let mut s = out.join("\n");
    if text.ends_with('\n') {
        s.push('\n');
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: [f64; 3], b: [f64; 3]) -> bool {
        (0..3).all(|i| (a[i] - b[i]).abs() < 1e-6)
    }

    #[test]
    fn the_load_order_hash_changes_with_a_plugin_added_removed_or_moved_but_not_with_its_case() {
        let base = load_order_hash(&["FalloutNV.esm", "DeadMoney.esm"]);
        assert_eq!(base.len(), 16);
        assert_eq!(base, load_order_hash(&["falloutnv.ESM", "DEADMONEY.esm"]));
        assert_ne!(base, load_order_hash(&["DeadMoney.esm", "FalloutNV.esm"]));
        assert_ne!(base, load_order_hash(&["FalloutNV.esm"]));
        assert_ne!(
            base,
            load_order_hash(&["FalloutNV.esm", "DeadMoney.esm", "HonestHearts.esm"])
        );
        // Names are kept apart: two names are not their concatenation.
        assert_ne!(
            load_order_hash(&["ab.esm", "c.esm"]),
            load_order_hash(&["a", "b.esmc.esm"])
        );
    }

    fn route(points: Vec<[f64; 3]>, hash: Option<&str>) -> Route {
        Route {
            name: "a".into(),
            world: "W".into(),
            from: None,
            via: vec![RouteEnd::Ref("V".into())],
            to: RouteEnd::Point([1.0, 2.0, 3.0]),
            speed: DEFAULT_ROUTE_SPEED,
            points,
            plugin_hash: hash.map(String::from),
        }
    }

    #[test]
    fn a_route_is_planned_again_without_points_or_for_another_load_order() {
        let pts = vec![[0.0; 3], [10.0, 0.0, 0.0]];
        assert!(route(pts.clone(), Some("abc")).baked_for("abc"));
        assert!(
            !route(pts.clone(), Some("abc")).baked_for("abd"),
            "another load order"
        );
        assert!(!route(pts, None).baked_for("abc"), "never baked");
        assert!(
            !route(vec![[0.0; 3]], Some("abc")).baked_for("abc"),
            "one point is no path"
        );
    }

    #[test]
    fn the_legs_go_from_the_start_through_each_waypoint_to_the_end() {
        let r = route(vec![], None);
        let legs = r.legs();
        assert_eq!(legs.len(), 2);
        assert_eq!(legs[0], (None, &RouteEnd::Ref("V".into())));
        assert_eq!(
            legs[1],
            (
                Some(&RouteEnd::Ref("V".into())),
                &RouteEnd::Point([1.0, 2.0, 3.0])
            )
        );
        let mut r = route(vec![], None);
        r.via.clear();
        r.from = Some(RouteEnd::Door("D".into()));
        assert_eq!(
            r.legs(),
            vec![(
                Some(&RouteEnd::Door("D".into())),
                &RouteEnd::Point([1.0, 2.0, 3.0])
            )]
        );
    }

    #[test]
    fn a_route_point_is_held_at_its_ends_and_does_not_loop() {
        let p = [[0.0, 0.0, 0.0], [100.0, 0.0, 0.0], [100.0, 100.0, 10.0]];
        assert_eq!(route_point(&p, -5.0), Some([0.0; 3]));
        assert!(close(route_point(&p, 50.0).unwrap(), [50.0, 0.0, 0.0]));
        let len = route_length(&p);
        assert!((len - (100.0 + 100.0f64.hypot(10.0))).abs() < 1e-9);
        assert!(close(route_point(&p, len + 500.0).unwrap(), p[2]));
        assert_eq!(route_point(&[], 1.0), None);
    }

    #[test]
    fn the_heading_turns_over_two_hundred_units_around_a_corner() {
        // East 1000 units, then north 1000.
        let p = [[0.0, 0.0, 0.0], [1000.0, 0.0, 0.0], [1000.0, 1000.0, 0.0]];
        let h = |d: f64| route_pose(&p, d).unwrap().0;
        assert!((h(0.0) - 90.0).abs() < 1e-9, "faces east at the start");
        assert!((h(500.0) - 90.0).abs() < 1e-9);
        assert!((h(899.0) - 90.0).abs() < 1e-9, "the corner is not seen yet");
        assert!(
            (h(1000.0) - 45.0).abs() < 1e-9,
            "half way round at the corner"
        );
        let turning: Vec<f64> = (0..=20).map(|i| h(900.0 + 10.0 * f64::from(i))).collect();
        assert!(
            turning.windows(2).all(|w| w[1] <= w[0] + 1e-9),
            "it turns steadily, never back"
        );
        assert!((h(1101.0) - 0.0).abs() < 1e-9, "faces north after it");
        assert!((h(2000.0) - 0.0).abs() < 1e-9, "and at the end");
        // A route of no length faces north.
        assert_eq!(route_pose(&[[5.0, 5.0, 5.0]], 10.0), Some((0.0, [5.0; 3])));
    }

    #[test]
    fn a_walk_stands_at_the_start_through_the_warm_up_then_walks_one_way_and_stops_at_the_end() {
        let p = [[0.0, 0.0, 0.0], [0.0, 30.0, 0.0]];
        let (h, at, what) = route_walk_pose(0, 3, 10.0, &p).unwrap();
        assert_eq!(
            (h, at, what),
            (0.0, [0.0; 3], "standing at the route's start")
        );
        assert_eq!(route_walk_pose(2, 3, 10.0, &p).unwrap().1, [0.0; 3]);
        let step = |f| route_walk_pose(f, 3, 10.0, &p).unwrap();
        assert!(close(step(3).1, [0.0, 10.0, 0.0]));
        assert_eq!(step(3).2, "walking the route");
        assert!(close(step(4).1, [0.0, 20.0, 0.0]));
        assert!(close(step(5).1, [0.0, 30.0, 0.0]));
        assert_eq!(step(5).2, "at the route's end");
        assert!(close(step(500).1, [0.0, 30.0, 0.0]), "no loop back");
        // The same frame gives the same pose: every run walks the same path in the same frames.
        assert_eq!(step(4), step(4));
    }

    #[test]
    fn legs_join_without_repeating_the_shared_point() {
        let a = vec![[0.0; 3], [10.0, 0.0, 0.0]];
        let b = vec![[10.0, 0.0, 0.0], [10.0, 10.0, 0.0]];
        assert_eq!(
            join_legs(vec![a, b]),
            vec![[0.0; 3], [10.0, 0.0, 0.0], [10.0, 10.0, 0.0]]
        );
    }

    #[test]
    fn the_routes_file_reads_back_what_it_wrote() {
        let rows = vec![
            RouteRow::Walked {
                place: "goodsprings".into(),
                world: "WastelandNV".into(),
                baked: true,
                plugin_hash: "00ff".into(),
                points: vec![[1.0, 2.0, 3.0], [-4.5, 5.26, 6.0]],
            },
            RouteRow::NoPath {
                place: "big-mt".into(),
                why: "no \"path\" found".into(),
            },
            RouteRow::Walked {
                place: "strip".into(),
                world: "TheStripWorldNew".into(),
                baked: false,
                plugin_hash: "1".into(),
                points: vec![[0.0; 3], [1.0, 0.0, 0.0]],
            },
        ];
        let text = routes_json(&rows);
        assert!(text.contains("\"length\":"));
        let back = read_routes_json(&text).unwrap();
        assert_eq!(back.len(), 3);
        assert_eq!(back[1], rows[1]);
        assert_eq!(back[2], rows[2]);
        match &back[0] {
            RouteRow::Walked { points, baked, .. } => {
                assert!(*baked);
                assert_eq!(
                    points,
                    &vec![[1.0, 2.0, 3.0], [-4.5, 5.3, 6.0]],
                    "a tenth of a unit"
                );
            }
            other => panic!("{other:?}"),
        }
        assert!(read_routes_json("{}").is_err());
    }

    #[test]
    fn filling_a_place_file_replaces_only_the_baked_lines_of_the_named_route() {
        let text = "version = 1\n\n[[place]]\nname = \"a\"\nref = \"R\"\n\n[[place]]\nname = \"b\"\nref = \"S\"\n\n[[route]]\nname = \"a\"  # the street\nworld = \"W\"\nto = \"T\"\nplugin_hash = \"old\"\npoints = [[9, 9, 9], [8, 8, 8]]\n\n[[route]]\nname = \"b\"\nworld = \"W\"\nto = \"U\"\n";
        let rows = vec![
            RouteRow::Walked {
                place: "a".into(),
                world: "W".into(),
                baked: true,
                plugin_hash: "new".into(),
                points: vec![[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]],
            },
            RouteRow::NoPath {
                place: "b".into(),
                why: "x".into(),
            },
        ];
        let out = fill_routes(text, &rows);
        assert_eq!(
            out,
            "version = 1\n\n[[place]]\nname = \"a\"\nref = \"R\"\n\n[[place]]\nname = \"b\"\nref = \"S\"\n\n[[route]]\nname = \"a\"  # the street\nworld = \"W\"\nto = \"T\"\nplugin_hash = \"new\"\npoints = [[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]]\n\n[[route]]\nname = \"b\"\nworld = \"W\"\nto = \"U\"\n"
        );
        // The filled file still parses, with the points and the hash.
        let f = crate::PlaceFile::parse(&out).unwrap();
        let r = f.places[0].route.as_ref().unwrap();
        assert!(r.baked_for("new"));
        // A route the rows do not name is left as it was.
        assert_eq!(fill_routes(text, &[]), text);
    }
}
