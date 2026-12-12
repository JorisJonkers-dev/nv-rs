// SPDX-License-Identifier: GPL-3.0-only
//! The place file: a small, versioned subset of TOML (no dependency: the crate list is frozen by
//! the package age rule, and the file has one shape).
//!
//! ```toml
//! version = 1
//! [[place]]
//! name = "lake-mead"
//! world = "WastelandNV"
//! x = 53799.8
//! y = 38375.3
//! z = 2917.4
//! heading = 60
//! pitch = 0
//! path = [[0, 0, 0], [10, 0, 0]]   # optional, for a bench: points to walk through
//! ```
//! A place by reference instead of coordinates (the reference's editor id or form id in hex; the
//! world is the reference's own):
//! ```toml
//! [[place]]
//! name = "helios-from-the-south"
//! ref = "NovacMapMarker"          # stand at this reference ...
//! dx = 0                          # ... plus this offset (world axes, default 0)
//! dy = -9000
//! dz = 400
//! look_at = "VHeliosONEMapMarkerREF"   # face this reference (heading and pitch from the two positions)
//! ```
//! An interior, by the cell's editor id (the player is placed into the cell the way a door or `coc` does; no world space):
//! ```toml
//! [[place]]
//! name = "docs-house"
//! cell = "GSDocMitchellHouse"     # alone: at the cell's own start marker (what `coc` uses), facing its heading
//! # dx = 0  dy = 0  dz = 0        # ... plus an offset, or
//! # x = 0   y = 0   z = 0         # a position in the cell's own coordinates, or
//! # ref = "SomeMarkerRef"         # a marker or door reference placed in the cell (editor id or form id in hex), plus dx, dy, dz
//! ```
//! Or through a door: a door reference placed in the world (its editor id, or its form id in hex), entered the way the game
//! enters it: the place is where the door's teleport leads (an interior cell or a world space).
//! ```toml
//! [[place]]
//! name = "saloon-by-the-door"
//! door = "ProspectorSaloonDoor"
//! ```
//! The view from the free camera (the player stands where the place says, the loaded cells around it are the
//! near land, the camera is elsewhere; no console text):
//! ```toml
//! camera_dz = 6000                 # 6000 units above the player (also camera_dx, camera_dy), or
//! # camera = [x, y, z]             # a world position
//! look = [x, y, z]                 # look at a point (or `look_at`, or `heading` and `pitch`)
//! ```
//! The lens (any place, with the player's eyes or the free camera):
//! ```toml
//! fov = 20          # vertical field of view in degrees (a narrow lens looks at one far thing as if near)
//! far = 400000      # far plane in units
//! hour = 22.5      # the game hour the frozen world holds here (default: the run's, 12)
//! weather = "000FFC88"   # the weather held here: an editor id or a form id in hex (default: the run's clear weather)
//! fog = false       # no fog: far land and objects at full contrast
//! ```
//! A place for a bench can walk: `path = [[x, y, z], ...]` and `path_speed = 10` (units a frame) move the player along the
//! points (and back to the first) during the soak's frames.
//! A place in an add-on's world names the add-on's plugin; a load order without it skips the place (logged) instead of
//! failing the run:
//! ```toml
//! plugin = "OldWorldBlues.esm"
//! ```
//! A bench place may have a route: a walk planned with the game's own pathing, in a `[[route]]` table of the same name
//! (see [`crate::routes`]).
//!
//! Supported: `#` comments, `key = value` with a quoted string (in double quotes with no escapes, or in single
//! quotes, which may hold double quotes), a number, true or false, or an array of numbers, strings or arrays of
//! numbers on one line; `[[place]]` and `[[route]]` tables; the top-level `version`.
//!
//! A place may run script lines once it is ready (`script`, on `script_ref` or the player), each as the console runs
//! a line, with what they print on the console in the run's log:
//! ```toml
//! script = ['kNVSEReset', 'PrintC "weight %g" (GetAnimWeight "a\\b.kf")']
//! script_ref = "DocMitchellRef"   # optional: the reference the lines run on (editor id or form id in hex)
//! ```

/// The newest format version this build reads.
pub const VERSION: u32 = 1;

/// One place: where the player stands and which way the camera looks.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub name: String,
    /// The world space's editor id (`WastelandNV`); empty for a place by reference (its world).
    pub world: String,
    /// Position in game units. `z` is the standing height: the engine checks the player stands. For a
    /// place by reference: the offset's origin is the reference, this is zero until the engine resolves it.
    pub pos: [f64; 3],
    /// Degrees: 0 north, 90 east. With `look_at`: the default is the direction to it.
    pub heading: f64,
    /// Degrees: positive looks down. With `look_at`: the default is the angle to it.
    pub pitch: f64,
    /// An interior: the editor id of the cell (`cell = "GSDocMitchellHouse"`). The player is sent there through the game's
    /// own placement into a cell (what a door or `coc` ends in); there is no world space. Empty for an exterior.
    pub cell: String,
    /// A way in through a door reference (editor id or form id in hex of a door placed in the world): the place is where
    /// the door's teleport leads, entered through the game's placement the way a door does it (an interior cell or a
    /// world space). Nothing but the view keys goes with it.
    pub door: Option<String>,
    /// An interior place with no `x`, `y`, `z` and no `ref`: it starts at the cell's own start marker (the one `coc` uses),
    /// plus [`Place::offset`].
    pub at_start: bool,
    /// Stand at this reference (editor id, or form id in hex) plus [`Place::offset`].
    pub reference: Option<String>,
    /// The offset from the reference, world axes.
    pub offset: [f64; 3],
    /// Face this reference (editor id, or form id in hex).
    pub look_at: Option<String>,
    /// `heading` and `pitch` were given (they then win over `look_at`).
    pub heading_given: bool,
    pub pitch_given: bool,
    /// Move the player as the console's `player.setpos` / `setangle` do (nv-rs#474), not through the game's own
    /// placement (`move = "setpos"`; the default is `move = "place"`).
    pub setpos: bool,
    /// Move the player the way the game's own far moves do (`move = "request"`): a queued position request
    /// (`PlayerCharacter::RequestPositionPlayer`, `0093be30`), handled by the game's own player update, which places the
    /// player in the world, sets the character controller's height and runs its callback.
    pub request: bool,
    /// Points to walk through (a bench: in a soak or bench the player moves along them, `path_speed` units a frame, the
    /// whole path again when it ends); empty for a place to stand at.
    pub path: Vec<[f64; 3]>,
    /// Units the player moves each frame along `path` (default 10, about a run).
    pub path_speed: f64,
    /// The view is taken from the free camera, not from the player's eyes (the console's `tfc`, with no
    /// console text): the player stands where the place says and the cells around it stay loaded, the camera
    /// is somewhere else. `None` for the player's own view.
    pub camera: Option<Camera>,
    /// With a camera: look at this point (heading and pitch from the camera's position to it); `look_at`
    /// (a reference) and `heading` / `pitch` are the other ways to aim.
    pub look: Option<[f64; 3]>,
    /// The field of view in degrees (`fov = 20` is a narrow lens), for the player's eyes or the free camera. `None`:
    /// the game's own.
    pub fov: Option<f64>,
    /// The far plane's distance in units (`far = 400000`): the game's own `fNoLODFarDistance` settings' value.
    /// `None`: the game's own.
    pub far: Option<f64>,
    /// Fog on (`fog = false`: the sky's fog distances pushed out of reach, so far land and objects show at full
    /// contrast). Default true.
    pub fog: bool,
    /// The game hour the frozen world holds at this place (`hour = 22.5`); `None`: the run's (`NV_SCENE_HOUR`, 12).
    pub hour: Option<f64>,
    /// The weather the frozen world holds at this place: an editor id or a form id in hex (`weather = "000FFC88"`);
    /// `None`: the run's (`NV_SCENE_WEATHER`, the clear weather).
    pub weather: Option<String>,
    /// The plugin the place's world or cell comes from (`plugin = "OldWorldBlues.esm"`): a run whose load order does
    /// not have it skips the place, with a log line. `None`: the base game's, always there.
    pub plugin: Option<String>,
    /// The place's route (a `[[route]]` table with its name): in a soak the player walks it instead of the look.
    pub route: Option<crate::routes::Route>,
    /// Script lines run once the place is ready, each as the console runs a line (`script = 'kNVSEReset'` or a list
    /// of lines; single quotes let a line hold double quotes), with what they print on the console in the run's log.
    /// Empty: none.
    pub script: Vec<String>,
    /// The reference the lines run on (an editor id, or a form id in hex); `None`: the player.
    pub script_ref: Option<String>,
}

/// Where the free camera is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Camera {
    /// A world position (`camera = [x, y, z]`).
    At([f64; 3]),
    /// An offset from where the player stands (`camera_dx`, `camera_dy`, `camera_dz`; `camera_dz = 3000`
    /// is a view from 3000 units above the player).
    Above([f64; 3]),
}

impl Place {
    /// The exterior grid cell holding the position (a cell is 4096 units).
    pub fn cell(&self) -> (i32, i32) {
        cell_of(self.pos)
    }
}

/// The exterior grid cell holding a position.
pub fn cell_of(pos: [f64; 3]) -> (i32, i32) {
    (
        (pos[0] / 4096.0).floor() as i32,
        (pos[1] / 4096.0).floor() as i32,
    )
}

/// Frames of a look that turn the player once around; the rest of the frames are steps.
pub const LOOK_TURN_SHARE: f64 = 0.6;
/// Units the player takes a frame in the steps of a look.
pub const LOOK_STEP_UNITS: f64 = 5.0;

/// Where a look puts the player at `frame` (0 based) of `total`: `(heading in degrees, position, what it is doing)`.
/// The first [`LOOK_TURN_SHARE`] of the frames turn the player once around from `heading`, standing at `pos`; the
/// rest walk along the way it faces, [`LOOK_STEP_UNITS`] a frame. The heading is the game's: 0 faces +y, clockwise.
pub fn look_pose(
    frame: u32,
    total: u32,
    heading: f64,
    pos: [f64; 3],
) -> (f64, [f64; 3], &'static str) {
    let total = f64::from(total.max(1));
    let turn_frames = (total * LOOK_TURN_SHARE).floor().max(1.0);
    let frame = f64::from(frame);
    if frame < turn_frames {
        let h = (heading + 360.0 * (frame + 1.0) / turn_frames).rem_euclid(360.0);
        return (h, pos, "turning");
    }
    let dist = (frame - turn_frames + 1.0) * LOOK_STEP_UNITS;
    let r = heading.to_radians();
    (
        heading.rem_euclid(360.0),
        [pos[0] + dist * r.sin(), pos[1] + dist * r.cos(), pos[2]],
        "walking",
    )
}

/// A bench's look at `frame` (0 based, counted from the place's first soak frame): the warm-up's `warmup` frames stand at
/// `pos` facing `heading`; then every timed pass of `pass` frames makes the same moves, so the passes (and two runs) time
/// the same path: the first [`LOOK_TURN_SHARE`] of the pass turns once around as [`look_pose`] does, the next half of the
/// rest walks along `heading` ([`LOOK_STEP_UNITS`] a frame) and the last half walks back facing the other way, ending
/// where it began. Returns `(heading in degrees, position, what it is doing)`.
pub fn look_pass_pose(
    frame: u32,
    warmup: u32,
    pass: u32,
    heading: f64,
    pos: [f64; 3],
) -> (f64, [f64; 3], &'static str) {
    if frame < warmup {
        return (heading.rem_euclid(360.0), pos, "standing");
    }
    let pass = pass.max(1);
    let f = (frame - warmup) % pass;
    let turn = ((f64::from(pass) * LOOK_TURN_SHARE).floor() as u32).max(1);
    if f < turn {
        return look_pose(f, pass, heading, pos);
    }
    let walk = pass - turn;
    let out = walk.div_ceil(2);
    let k = f - turn;
    let r = heading.to_radians();
    let at = |steps: u32| {
        let d = f64::from(steps) * LOOK_STEP_UNITS;
        [pos[0] + d * r.sin(), pos[1] + d * r.cos(), pos[2]]
    };
    if k < out {
        (heading.rem_euclid(360.0), at(k + 1), "walking")
    } else {
        (
            (heading + 180.0).rem_euclid(360.0),
            at(walk - k - 1),
            "walking back",
        )
    }
}

/// The point `dist` units along the polyline `path` (a loop: past its end it starts again from the first point, which
/// the last point is joined to); the first point for a path of one point or no length.
pub fn path_point(path: &[[f64; 3]], dist: f64) -> Option<[f64; 3]> {
    let first = *path.first()?;
    let n = path.len();
    let leg = |i: usize| {
        let (a, b) = (path[i], path[(i + 1) % n]);
        let d = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2) + (b[2] - a[2]).powi(2)).sqrt();
        (a, b, d)
    };
    let total: f64 = (0..n).map(|i| leg(i).2).sum();
    if n == 1 || total <= 0.0 {
        return Some(first);
    }
    let mut left = dist.rem_euclid(total);
    for i in 0..n {
        let (a, b, d) = leg(i);
        if left <= d {
            let t = if d > 0.0 { left / d } else { 0.0 };
            return Some([
                a[0] + (b[0] - a[0]) * t,
                a[1] + (b[1] - a[1]) * t,
                a[2] + (b[2] - a[2]) * t,
            ]);
        }
        left -= d;
    }
    Some(first)
}

/// Heading (0 north, 90 east) and pitch (positive looks down), in degrees, for standing at `from` and
/// facing `to`.
pub fn aim(from: [f64; 3], to: [f64; 3]) -> (f64, f64) {
    let (dx, dy, dz) = (to[0] - from[0], to[1] - from[1], to[2] - from[2]);
    let heading = dx.atan2(dy).to_degrees().rem_euclid(360.0);
    let pitch = -dz.atan2(dx.hypot(dy)).to_degrees();
    (heading, pitch)
}

/// A parsed place file.
#[derive(Clone, Debug, PartialEq)]
pub struct PlaceFile {
    pub version: u32,
    pub places: Vec<Place>,
}

#[derive(Clone, Debug, PartialEq)]
enum Value {
    Str(String),
    Bool(bool),
    Num(f64),
    List(Vec<Value>),
}

/// One table of the file as read: whether it is a `[[route]]`, its line and its keys.
type Table = (bool, usize, Vec<(String, Value)>);

impl PlaceFile {
    /// Parses `text`; every error names its line.
    pub fn parse(text: &str) -> Result<PlaceFile, String> {
        let mut version = None;
        let mut tables: Vec<Table> = Vec::new();
        for (i, raw) in text.lines().enumerate() {
            let n = i + 1;
            let line = strip_comment(raw).trim();
            if line.is_empty() {
                continue;
            }
            if line == "[[place]]" || line == "[[route]]" {
                tables.push((line == "[[route]]", n, Vec::new()));
                continue;
            }
            if line.starts_with('[') {
                return Err(format!(
                    "line {n}: only [[place]] and [[route]] tables are known, found {line}"
                ));
            }
            let (key, value) = line
                .split_once('=')
                .ok_or_else(|| format!("line {n}: expected `key = value`"))?;
            let key = key.trim().to_string();
            let value = parse_value(value.trim()).map_err(|e| format!("line {n}: {e}"))?;
            match tables.last_mut() {
                Some((_, _, t)) => {
                    if t.iter().any(|(k, _)| *k == key) {
                        return Err(format!("line {n}: `{key}` is given twice in this table"));
                    }
                    t.push((key, value));
                }
                None if key == "version" => match value {
                    Value::Num(v) if v.fract() == 0.0 && v >= 1.0 => version = Some(v as u32),
                    _ => return Err(format!("line {n}: version is a whole number from 1")),
                },
                None => return Err(format!("line {n}: `{key}` outside a [[place]] table")),
            }
        }
        let version = version.ok_or("the file has no `version = 1` line")?;
        if version > VERSION {
            return Err(format!(
                "place file version {version} is newer than this build reads ({VERSION})"
            ));
        }
        let mut places = Vec::new();
        let mut routes = Vec::new();
        for (is_route, n, t) in tables {
            if is_route {
                routes.push((n, route_of(n, &t)?));
                continue;
            }
            let p = place_of(n, &t)?;
            if places.iter().any(|q: &Place| q.name == p.name) {
                return Err(format!(
                    "line {n}: the place name `{}` is used twice",
                    p.name
                ));
            }
            places.push(p);
        }
        if places.is_empty() {
            return Err("the file has no [[place]]".into());
        }
        for (n, r) in routes {
            let Some(p) = places.iter_mut().find(|p| p.name == r.name) else {
                return Err(format!(
                    "line {n}: the route `{}` names no place (a route has its place's name)",
                    r.name
                ));
            };
            if p.route.is_some() {
                return Err(format!(
                    "line {n}: the place `{}` has a route already",
                    r.name
                ));
            }
            if p.camera.is_some() || !p.path.is_empty() {
                return Err(format!(
                    "line {n}: the place `{}` has a free camera or a path: a route is walked with the player's eyes",
                    r.name
                ));
            }
            p.route = Some(r);
        }
        Ok(PlaceFile { version, places })
    }

    /// The places named in `names` in that order; all of them when `names` is empty.
    pub fn select(&self, names: &[String]) -> Result<Vec<&Place>, String> {
        if names.is_empty() {
            return Ok(self.places.iter().collect());
        }
        names
            .iter()
            .map(|n| {
                self.places.iter().find(|p| &p.name == n).ok_or_else(|| {
                    let known: Vec<&str> = self.places.iter().map(|p| p.name.as_str()).collect();
                    format!("no place `{n}` in the file (it has: {})", known.join(", "))
                })
            })
            .collect()
    }
}

fn place_of(n: usize, t: &[(String, Value)]) -> Result<Place, String> {
    let get = |k: &str| t.iter().find(|(key, _)| key == k).map(|(_, v)| v);
    let num = |k: &str, default: Option<f64>| match get(k) {
        Some(Value::Num(v)) => Ok(*v),
        Some(_) => Err(format!("line {n}: `{k}` is a number")),
        None => default.ok_or_else(|| format!("line {n}: the place has no `{k}`")),
    };
    let string = |k: &str| match get(k) {
        Some(Value::Str(s)) if !s.is_empty() => Ok(s.clone()),
        Some(_) => Err(format!("line {n}: `{k}` is a non-empty string")),
        None => Err(format!("line {n}: the place has no `{k}`")),
    };
    for (k, _) in t {
        if ![
            "name",
            "world",
            "cell",
            "door",
            "x",
            "y",
            "z",
            "heading",
            "pitch",
            "path",
            "ref",
            "dx",
            "dy",
            "dz",
            "look_at",
            "move",
            "path_speed",
            "camera",
            "camera_dx",
            "camera_dy",
            "camera_dz",
            "look",
            "fov",
            "far",
            "fog",
            "hour",
            "weather",
            "plugin",
            "script",
            "script_ref",
        ]
        .contains(&k.as_str())
        {
            return Err(format!("line {n}: unknown key `{k}` in a place"));
        }
    }
    let name = string("name")?;
    if !name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(format!(
            "line {n}: the name `{name}` may hold letters, digits, - and _ only (it names a picture file)"
        ));
    }
    let path = match get("path") {
        None => Vec::new(),
        Some(Value::List(points)) => points
            .iter()
            .map(|p| match p {
                Value::List(v) if v.len() == 3 => {
                    let mut a = [0.0; 3];
                    for (i, c) in v.iter().enumerate() {
                        match c {
                            Value::Num(x) => a[i] = *x,
                            _ => return Err(format!("line {n}: a path point is three numbers")),
                        }
                    }
                    Ok(a)
                }
                _ => Err(format!("line {n}: a path point is three numbers")),
            })
            .collect::<Result<_, _>>()?,
        Some(_) => return Err(format!("line {n}: `path` is a list of [x, y, z] points")),
    };
    let optional_string = |k: &str| match get(k) {
        None => Ok(None),
        Some(Value::Str(s)) if !s.is_empty() => Ok(Some(s.clone())),
        Some(_) => Err(format!("line {n}: `{k}` is a non-empty string")),
    };
    let (setpos, request) = match optional_string("move")?.as_deref() {
        None | Some("place") => (false, false),
        Some("setpos") => (true, false),
        Some("request") => (false, true),
        Some(other) => {
            return Err(format!(
                "line {n}: `move` is \"place\", \"request\" or \"setpos\", not `{other}`"
            ))
        }
    };
    let reference = optional_string("ref")?;
    let look_at = optional_string("look_at")?;
    let door = optional_string("door")?;
    if door.is_some()
        && [
            "world", "cell", "ref", "x", "y", "z", "dx", "dy", "dz", "move",
        ]
        .iter()
        .any(|k| get(k).is_some())
    {
        return Err(format!(
            "line {n}: a place by `door` is where the door leads: it takes no world, cell, ref, x, y, z, dx, dy, dz or move"
        ));
    }
    let cell = optional_string("cell")?.unwrap_or_default();
    let xyz = ["x", "y", "z"].iter().filter(|k| get(k).is_some()).count();
    let mut at_start = false;
    let (pos, offset, world) = if door.is_some() {
        ([0.0; 3], [0.0; 3], String::new())
    } else if !cell.is_empty() {
        if get("world").is_some() {
            return Err(format!(
                "line {n}: a place has a `world` (an exterior) or a `cell` (an interior), not both"
            ));
        }
        if reference.is_some() {
            if xyz != 0 {
                return Err(format!(
                    "line {n}: a place by `ref` takes dx, dy, dz, not x, y, z"
                ));
            }
            (
                [0.0; 3],
                [
                    num("dx", Some(0.0))?,
                    num("dy", Some(0.0))?,
                    num("dz", Some(0.0))?,
                ],
                String::new(),
            )
        } else if xyz == 0 {
            at_start = true;
            (
                [0.0; 3],
                [
                    num("dx", Some(0.0))?,
                    num("dy", Some(0.0))?,
                    num("dz", Some(0.0))?,
                ],
                String::new(),
            )
        } else {
            if ["dx", "dy", "dz"].iter().any(|k| get(k).is_some()) {
                return Err(format!(
                    "line {n}: dx, dy and dz need a `ref` or no x, y, z"
                ));
            }
            (
                [num("x", None)?, num("y", None)?, num("z", None)?],
                [0.0; 3],
                String::new(),
            )
        }
    } else if reference.is_some() {
        if xyz != 0 {
            return Err(format!(
                "line {n}: a place by `ref` takes dx, dy, dz, not x, y, z"
            ));
        }
        let off = [
            num("dx", Some(0.0))?,
            num("dy", Some(0.0))?,
            num("dz", Some(0.0))?,
        ];
        let world = optional_string("world")?.unwrap_or_default();
        ([0.0; 3], off, world)
    } else {
        if ["dx", "dy", "dz"].iter().any(|k| get(k).is_some()) {
            return Err(format!("line {n}: dx, dy and dz need a `ref`"));
        }
        (
            [num("x", None)?, num("y", None)?, num("z", None)?],
            [0.0; 3],
            string("world")?,
        )
    };
    let point = |k: &str| -> Result<Option<[f64; 3]>, String> {
        match get(k) {
            None => Ok(None),
            Some(Value::List(v)) if v.len() == 3 => {
                let mut a = [0.0; 3];
                for (i, c) in v.iter().enumerate() {
                    match c {
                        Value::Num(x) => a[i] = *x,
                        _ => return Err(format!("line {n}: `{k}` is three numbers [x, y, z]")),
                    }
                }
                Ok(Some(a))
            }
            Some(_) => Err(format!("line {n}: `{k}` is three numbers [x, y, z]")),
        }
    };
    let offsets = ["camera_dx", "camera_dy", "camera_dz"];
    let camera = match (point("camera")?, offsets.iter().any(|k| get(k).is_some())) {
        (Some(_), true) => {
            return Err(format!(
                "line {n}: `camera` and camera_dx, camera_dy, camera_dz are two ways to say where the camera is"
            ))
        }
        (Some(at), false) => Some(Camera::At(at)),
        (None, true) => Some(Camera::Above([
            num("camera_dx", Some(0.0))?,
            num("camera_dy", Some(0.0))?,
            num("camera_dz", Some(0.0))?,
        ])),
        (None, false) => None,
    };
    let look = point("look")?;
    if look.is_some() && camera.is_none() {
        return Err(format!("line {n}: `look` needs a camera"));
    }
    let optional_num = |k: &str| match get(k) {
        None => Ok(None),
        Some(Value::Num(v)) if *v > 0.0 => Ok(Some(*v)),
        Some(_) => Err(format!("line {n}: `{k}` is a number above 0")),
    };
    let fov = optional_num("fov")?;
    if fov.is_some_and(|v| v >= 180.0) {
        return Err(format!(
            "line {n}: `fov` is the vertical angle in degrees, below 180"
        ));
    }
    let far = optional_num("far")?;
    let fog = match get("fog") {
        None => true,
        Some(Value::Bool(b)) => *b,
        Some(_) => return Err(format!("line {n}: `fog` is true or false")),
    };
    let hour = match get("hour") {
        None => None,
        Some(Value::Num(v)) if (0.0..24.0).contains(v) => Some(*v),
        Some(_) => return Err(format!("line {n}: `hour` is a game hour from 0 up to 24")),
    };
    let weather = match get("weather") {
        None => None,
        Some(Value::Str(v)) if !v.is_empty() => Some(v.clone()),
        Some(_) => {
            return Err(format!(
                "line {n}: `weather` is an editor id or a form id in hex, in quotes"
            ))
        }
    };
    let plugin = optional_string("plugin")?;
    if let Some(p) = &plugin {
        let lower = p.to_ascii_lowercase();
        if !(lower.ends_with(".esm") || lower.ends_with(".esp")) || p.contains(['/', '\\']) {
            return Err(format!(
                "line {n}: `plugin` is a plugin file name such as \"OldWorldBlues.esm\", not `{p}`"
            ));
        }
    }
    let script = match get("script") {
        None => Vec::new(),
        Some(Value::Str(line)) if !line.trim().is_empty() => vec![line.clone()],
        Some(Value::List(lines))
            if !lines.is_empty()
                && lines
                    .iter()
                    .all(|l| matches!(l, Value::Str(t) if !t.trim().is_empty())) =>
        {
            lines
                .iter()
                .filter_map(|l| match l {
                    Value::Str(t) => Some(t.clone()),
                    _ => None,
                })
                .collect()
        }
        Some(_) => {
            return Err(format!(
                "line {n}: `script` is a script line in quotes, or a list of them"
            ))
        }
    };
    let script_ref = optional_string("script_ref")?;
    if script_ref.is_some() && script.is_empty() {
        return Err(format!("line {n}: `script_ref` needs `script`"));
    }
    let heading = num("heading", Some(0.0))?;
    let pitch = num("pitch", Some(0.0))?;
    if !(-360.0..=360.0).contains(&heading) || !(-89.0..=89.0).contains(&pitch) {
        return Err(format!(
            "line {n}: heading is within +-360 degrees, pitch within +-89"
        ));
    }
    Ok(Place {
        name,
        world,
        cell,
        door,
        at_start,
        pos,
        heading,
        pitch,
        reference,
        offset,
        look_at,
        heading_given: get("heading").is_some(),
        pitch_given: get("pitch").is_some(),
        setpos,
        request,
        path,
        path_speed: num("path_speed", Some(10.0))?,
        camera,
        look,
        fov,
        far,
        fog,
        hour,
        weather,
        plugin,
        route: None,
        script,
        script_ref,
    })
}

/// One point `[x, y, z]` of a value.
fn point_of(n: usize, k: &str, v: &Value) -> Result<[f64; 3], String> {
    match v {
        Value::List(c) if c.len() == 3 => {
            let mut a = [0.0; 3];
            for (i, x) in c.iter().enumerate() {
                match x {
                    Value::Num(x) => a[i] = *x,
                    _ => {
                        return Err(format!(
                            "line {n}: a point of `{k}` is three numbers [x, y, z]"
                        ))
                    }
                }
            }
            Ok(a)
        }
        _ => Err(format!(
            "line {n}: a point of `{k}` is three numbers [x, y, z]"
        )),
    }
}

/// A `[[route]]` table (see [`crate::routes`]).
fn route_of(n: usize, t: &[(String, Value)]) -> Result<crate::routes::Route, String> {
    use crate::routes::{Route, RouteEnd};
    let get = |k: &str| t.iter().find(|(key, _)| key == k).map(|(_, v)| v);
    for (k, _) in t {
        if ![
            "name",
            "world",
            "from",
            "from_door",
            "via",
            "to",
            "to_door",
            "speed",
            "points",
            "plugin_hash",
        ]
        .contains(&k.as_str())
        {
            return Err(format!("line {n}: unknown key `{k}` in a route"));
        }
    }
    let string = |k: &str| match get(k) {
        None => Ok(None),
        Some(Value::Str(s)) if !s.is_empty() => Ok(Some(s.clone())),
        Some(_) => Err(format!("line {n}: `{k}` is a non-empty string")),
    };
    let name = string("name")?
        .ok_or_else(|| format!("line {n}: the route has no `name` (its place's)"))?;
    let world = string("world")?.ok_or_else(|| format!("line {n}: the route has no `world`"))?;
    let end = |k: &str| -> Result<Option<RouteEnd>, String> {
        let door = string(&format!("{k}_door"))?;
        match (get(k), door) {
            (Some(_), Some(_)) => Err(format!(
                "line {n}: `{k}` and `{k}_door` are two ways to say where the route goes"
            )),
            (None, Some(d)) => Ok(Some(RouteEnd::Door(d))),
            (None, None) => Ok(None),
            (Some(Value::Str(s)), None) if !s.is_empty() => Ok(Some(RouteEnd::Ref(s.clone()))),
            (Some(v), None) => point_of(n, k, v).map(|p| Some(RouteEnd::Point(p))),
        }
    };
    let from = end("from")?;
    let to = end("to")?.ok_or_else(|| format!("line {n}: the route has no `to` (or `to_door`)"))?;
    let via = match get("via") {
        None => Vec::new(),
        Some(Value::List(items)) => items
            .iter()
            .map(|v| match v {
                Value::Str(s) if !s.is_empty() => Ok(RouteEnd::Ref(s.clone())),
                v => point_of(n, "via", v).map(RouteEnd::Point),
            })
            .collect::<Result<_, _>>()?,
        Some(_) => {
            return Err(format!(
                "line {n}: `via` is a list of references (\"EditorId\") and points ([x, y, z])"
            ))
        }
    };
    let speed = match get("speed") {
        None => crate::routes::DEFAULT_ROUTE_SPEED,
        Some(Value::Num(v)) if *v > 0.0 => *v,
        Some(_) => return Err(format!("line {n}: `speed` is units a frame, above 0")),
    };
    let points = match get("points") {
        None => Vec::new(),
        Some(Value::List(items)) => items
            .iter()
            .map(|v| point_of(n, "points", v))
            .collect::<Result<_, _>>()?,
        Some(_) => return Err(format!("line {n}: `points` is a list of [x, y, z] points")),
    };
    Ok(Route {
        name,
        world,
        from,
        via,
        to,
        speed,
        points,
        plugin_hash: string("plugin_hash")?,
    })
}

fn strip_comment(line: &str) -> &str {
    let mut quote: Option<char> = None;
    for (i, c) in line.char_indices() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '#') => return &line[..i],
            _ => {}
        }
    }
    line
}

fn parse_value(s: &str) -> Result<Value, String> {
    // A literal string in single quotes: anything but a single quote, double quotes included.
    if let Some(rest) = s.strip_prefix('\'') {
        return match rest.strip_suffix('\'') {
            Some(inner) if !inner.contains('\'') => Ok(Value::Str(inner.into())),
            _ => Err("a string in single quotes holds no single quote".into()),
        };
    }
    if let Some(rest) = s.strip_prefix('"') {
        return match rest.strip_suffix('"') {
            Some(inner) if !inner.contains('"') && !inner.contains('\\') => {
                Ok(Value::Str(inner.into()))
            }
            _ => Err("a string is in double quotes, with no escapes".into()),
        };
    }
    if let Some(inner) = s.strip_prefix('[') {
        let inner = inner
            .strip_suffix(']')
            .ok_or("a list is closed with ] on the same line")?;
        let mut items = Vec::new();
        let (mut depth, mut start) = (0usize, 0usize);
        let mut quote: Option<char> = None;
        for (i, c) in inner.char_indices() {
            match (quote, c) {
                (Some(q), c) if c == q => quote = None,
                (Some(_), _) => continue,
                (None, '"' | '\'') => quote = Some(c),
                _ => {}
            }
            if quote.is_some() || c == '"' || c == '\'' {
                continue;
            }
            match c {
                '[' => depth += 1,
                ']' => depth = depth.checked_sub(1).ok_or("unbalanced ]")?,
                ',' if depth == 0 => {
                    items.push(&inner[start..i]);
                    start = i + 1;
                }
                _ => {}
            }
        }
        if depth != 0 {
            return Err("unbalanced [".into());
        }
        items.push(&inner[start..]);
        return items
            .into_iter()
            .filter(|t| !t.trim().is_empty())
            .map(|t| parse_value(t.trim()))
            .collect::<Result<_, _>>()
            .map(Value::List);
    }
    match s {
        "true" => return Ok(Value::Bool(true)),
        "false" => return Ok(Value::Bool(false)),
        _ => {}
    }
    s.parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .map(Value::Num)
        .ok_or_else(|| format!("`{s}` is not a number, true, false, a quoted string or a list"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = r#"
# the first two views
version = 1

[[place]]
name = "lake-mead"   # beach
world = "WastelandNV"
x = 53799.8
y = 38375.3
z = 2917.4
heading = 60
pitch = 0

[[place]]
name = "colorado-river"
world = "WastelandNV"
x = 62699
y = -97604
z = 20.0
heading = 90
path = [[0, 0, 0], [10.5, 0, 0]]
"#;

    #[test]
    fn reads_places_in_order_with_defaults() {
        let f = PlaceFile::parse(GOOD).unwrap();
        assert_eq!(f.version, 1);
        assert_eq!(f.places.len(), 2);
        assert_eq!(f.places[0].name, "lake-mead");
        assert_eq!(f.places[0].pos, [53799.8, 38375.3, 2917.4]);
        assert_eq!(f.places[0].heading, 60.0);
        assert_eq!(f.places[1].pitch, 0.0);
        assert_eq!(f.places[1].path, vec![[0.0; 3], [10.5, 0.0, 0.0]]);
    }

    #[test]
    fn a_route_belongs_to_its_place_and_names_its_ends_by_reference_door_or_point() {
        use crate::routes::RouteEnd;
        let f = PlaceFile::parse(
            "version = 1\n[[place]]\nname = \"a\"\nref = \"R\"\n[[place]]\nname = \"b\"\ndoor = \"D\"\n\
             [[route]]\nname = \"b\"\nworld = \"W\"\nfrom_door = \"E\"\nvia = [\"V1\", [1, 2, 3]]\nto = [4, 5, 6]\nspeed = 2\n\
             plugin_hash = \"abc\"\npoints = [[0, 0, 0], [1, 1, 1]]\n\
             [[route]]\nname = \"a\"\nworld = \"W\"\nto_door = \"T\"\n",
        )
        .unwrap();
        let a = f.places[0].route.as_ref().unwrap();
        assert_eq!(
            (&a.from, &a.via, &a.to, a.speed),
            (
                &None,
                &vec![],
                &RouteEnd::Door("T".into()),
                crate::routes::DEFAULT_ROUTE_SPEED
            )
        );
        assert!(a.points.is_empty() && a.plugin_hash.is_none());
        let b = f.places[1].route.as_ref().unwrap();
        assert_eq!(b.world, "W");
        assert_eq!(b.from, Some(RouteEnd::Door("E".into())));
        assert_eq!(
            b.via,
            vec![RouteEnd::Ref("V1".into()), RouteEnd::Point([1.0, 2.0, 3.0])]
        );
        assert_eq!(b.to, RouteEnd::Point([4.0, 5.0, 6.0]));
        assert_eq!(b.speed, 2.0);
        assert!(b.baked_for("abc"));
        // A place without a route has none.
        assert!(PlaceFile::parse(GOOD).unwrap().places[0].route.is_none());
    }

    #[test]
    fn a_route_is_refused_with_its_line_when_it_does_not_fit() {
        let base = "version = 1\n[[place]]\nname = \"a\"\nref = \"R\"\n[[route]]\n";
        for (route, want) in [
            ("name = \"x\"\nworld = \"W\"\nto = \"T\"\n", "names no place"),
            ("name = \"a\"\nto = \"T\"\n", "no `world`"),
            ("name = \"a\"\nworld = \"W\"\n", "no `to`"),
            ("name = \"a\"\nworld = \"W\"\nto = \"T\"\nto_door = \"D\"\n", "two ways"),
            ("name = \"a\"\nworld = \"W\"\nto = [1, 2]\n", "three numbers"),
            ("name = \"a\"\nworld = \"W\"\nto = \"T\"\nspeed = 0\n", "above 0"),
            ("name = \"a\"\nworld = \"W\"\nto = \"T\"\nvia = 3\n", "`via` is a list"),
            ("name = \"a\"\nworld = \"W\"\nto = \"T\"\nlook = 1\n", "unknown key `look` in a route"),
            (
                "name = \"a\"\nworld = \"W\"\nto = \"T\"\n[[route]]\nname = \"a\"\nworld = \"W\"\nto = \"U\"\n",
                "has a route already",
            ),
        ] {
            let e = PlaceFile::parse(&format!("{base}{route}")).unwrap_err();
            assert!(e.contains(want), "{route}: {e}");
            assert!(e.starts_with("line "), "{e}");
        }
        let e = PlaceFile::parse(
            "version = 1\n[[place]]\nname = \"a\"\nworld = \"W\"\nx = 0\ny = 0\nz = 0\ncamera_dz = 10\n\
             [[route]]\nname = \"a\"\nworld = \"W\"\nto = \"T\"\n",
        )
        .unwrap_err();
        assert!(e.contains("free camera"), "{e}");
    }

    #[test]
    fn a_place_may_hold_its_own_hour_and_weather() {
        let text = "version = 1\n[[place]]\nname = \"a\"\nworld = \"WastelandNV\"\nx = 1\ny = 2\nz = 3\nhour = 22.5\nweather = \"000FFC88\"\n[[place]]\nname = \"b\"\nworld = \"WastelandNV\"\nx = 1\ny = 2\nz = 3\n";
        let f = PlaceFile::parse(text).unwrap();
        assert_eq!(f.places[0].hour, Some(22.5));
        assert_eq!(f.places[0].weather.as_deref(), Some("000FFC88"));
        assert_eq!(f.places[1].hour, None);
        assert_eq!(f.places[1].weather, None);
        let bad = text.replace("hour = 22.5", "hour = 24");
        assert!(PlaceFile::parse(&bad).unwrap_err().contains("`hour`"));
    }

    #[test]
    fn the_cell_is_the_floor_of_the_position_over_4096() {
        let f = PlaceFile::parse(GOOD).unwrap();
        assert_eq!(f.places[0].cell(), (13, 9));
        assert_eq!(f.places[1].cell(), (15, -24));
    }

    #[test]
    fn select_keeps_the_asked_order_and_names_unknown_places() {
        let f = PlaceFile::parse(GOOD).unwrap();
        let s = f
            .select(&["colorado-river".into(), "lake-mead".into()])
            .unwrap();
        assert_eq!(s[0].name, "colorado-river");
        assert_eq!(f.select(&[]).unwrap().len(), 2);
        let e = f.select(&["nowhere".into()]).unwrap_err();
        assert!(e.contains("nowhere") && e.contains("lake-mead"), "{e}");
    }

    #[test]
    fn errors_name_the_line() {
        let cases = [
            ("[[place]]\nname = \"a\"", "no `version"),
            ("version = 2\n[[place]]\n", "newer"),
            ("version = 1\n", "no [[place]]"),
            (
                "version = 1\n[[place]]\nname = \"a b\"\nworld = \"W\"\nx=1\ny=1\nz=1",
                "letters, digits",
            ),
            (
                "version = 1\n[[place]]\nname = \"a\"\nworld = \"W\"\nx=1\ny=1",
                "no `z`",
            ),
            (
                "version = 1\n[[place]]\nname = \"a\"\nbogus = 1",
                "unknown key",
            ),
            ("version = 1\nx = 1", "line 2"),
            ("version = 1\n[[other]]", "line 2"),
            (
                "version = 1\n[[place]]\nname = \"a\"\nname = \"b\"",
                "twice",
            ),
            (
                "version = 1\n[[place]]\nname = \"a\"\nworld = \"W\"\nx=1\ny=1\nz=1\npitch = 120",
                "pitch",
            ),
        ];
        for (text, want) in cases {
            let e = PlaceFile::parse(text).unwrap_err();
            assert!(e.contains(want), "{text:?} gave {e}");
        }
    }

    #[test]
    fn a_place_by_reference_has_an_offset_and_something_to_look_at() {
        let t = "version = 1\n[[place]]\nname = \"a\"\nref = \"NovacMapMarker\"\ndy = -9000\ndz = 400\nlook_at = \"VHeliosONEMapMarkerREF\"\n";
        let p = &PlaceFile::parse(t).unwrap().places[0];
        assert_eq!(p.reference.as_deref(), Some("NovacMapMarker"));
        assert_eq!(p.offset, [0.0, -9000.0, 400.0]);
        assert_eq!(p.look_at.as_deref(), Some("VHeliosONEMapMarkerREF"));
        assert!(p.world.is_empty() && !p.heading_given && !p.pitch_given);
        let with_heading = format!("{t}heading = 90\n");
        assert!(PlaceFile::parse(&with_heading).unwrap().places[0].heading_given);
    }

    #[test]
    fn an_interior_is_a_cell_by_editor_id_alone_with_an_offset_or_with_coordinates() {
        let head = "version = 1\n[[place]]\nname = \"a\"\ncell = \"GSDocMitchellHouse\"\n";
        let p = &PlaceFile::parse(head).unwrap().places[0];
        assert_eq!(p.cell, "GSDocMitchellHouse");
        assert!(p.at_start && p.world.is_empty());
        let p = &PlaceFile::parse(&format!("{head}dz = 50\n"))
            .unwrap()
            .places[0];
        assert!(p.at_start);
        assert_eq!(p.offset, [0.0, 0.0, 50.0]);
        let p = &PlaceFile::parse(&format!("{head}x = 1\ny = 2\nz = 3\n"))
            .unwrap()
            .places[0];
        assert!(!p.at_start);
        assert_eq!(p.pos, [1.0, 2.0, 3.0]);
        let p = &PlaceFile::parse(&format!("{head}ref = \"Marker\"\ndy = 5\n"))
            .unwrap()
            .places[0];
        assert!(!p.at_start && p.reference.as_deref() == Some("Marker"));
        for (extra, want) in [
            ("world = \"W\"\n", "not both"),
            ("x = 1\ny = 2\nz = 3\ndz = 4\n", "need a `ref`"),
            ("ref = \"M\"\nx = 1\ny = 2\nz = 3\n", "takes dx"),
            ("x = 1\n", "no `y`"),
        ] {
            let e = PlaceFile::parse(&format!("{head}{extra}")).unwrap_err();
            assert!(e.contains(want), "{extra:?} gave {e}");
        }
    }

    #[test]
    fn the_sweep_lists_parse_and_hold_what_the_sweep_needs() {
        for (name, text, least) in [
            (
                "sweep-mojave",
                include_str!("../../../docs/fork/scenes/sweep-mojave.toml"),
                30,
            ),
            (
                "sweep-mojave-interiors",
                include_str!("../../../docs/fork/scenes/sweep-mojave-interiors.toml"),
                10,
            ),
            (
                "sweep-capital",
                include_str!("../../../docs/fork/scenes/sweep-capital.toml"),
                15,
            ),
            (
                "sweep-capital-interiors",
                include_str!("../../../docs/fork/scenes/sweep-capital-interiors.toml"),
                10,
            ),
        ] {
            let f = PlaceFile::parse(text).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert!(
                f.places.len() >= least,
                "{name} has {} places",
                f.places.len()
            );
            if name.ends_with("interiors") && !name.contains("addons") {
                assert!(
                    f.places.iter().filter(|p| !p.cell.is_empty()).count() >= 3,
                    "{name}"
                );
                assert!(f.places.iter().any(|p| p.door.is_some()), "{name}: a door");
            }
        }
    }

    #[test]
    fn the_rapid_sweep_is_ten_entries_of_the_mojave_sweep_each_with_its_reason() {
        let rapid = include_str!("../../../docs/fork/scenes/sweep-rapid.toml");
        let mojave = include_str!("../../../docs/fork/scenes/sweep-mojave.toml");
        let f = PlaceFile::parse(rapid).unwrap();
        assert_eq!(f.places.len(), 10);
        let all = PlaceFile::parse(mojave).unwrap();
        let mut seen = std::collections::HashSet::new();
        for p in &f.places {
            assert!(seen.insert(p.name.clone()), "{} twice", p.name);
            assert!(
                all.places.iter().any(|q| q == p),
                "{} is not an entry of sweep-mojave",
                p.name
            );
        }
        // Each entry is led by a `# Why:` comment that goes on over the lines that start with `#`.
        let chunks: Vec<&str> = rapid.split("# Why:").skip(1).collect();
        assert_eq!(chunks.len(), 10);
        for chunk in chunks {
            let reason: String = chunk
                .lines()
                .take_while(|l| !l.starts_with("[[place]]"))
                .collect();
            assert!(reason.trim().len() > 40, "a reason is a sentence: {reason}");
            assert!(chunk.contains("[[place]]"), "a reason leads an entry");
        }
    }

    #[test]
    fn a_door_is_a_way_in_that_takes_no_position() {
        let head = "version = 1\n[[place]]\nname = \"a\"\ndoor = \"SomeDoor\"\n";
        let p = &PlaceFile::parse(head).unwrap().places[0];
        assert_eq!(p.door.as_deref(), Some("SomeDoor"));
        assert!(p.world.is_empty() && p.cell.is_empty());
        assert!(PlaceFile::parse(&format!("{head}heading = 90\ncamera_dz = 10\n")).is_ok());
        for extra in [
            "world = \"W\"\n",
            "cell = \"C\"\n",
            "x = 1\n",
            "ref = \"R\"\n",
        ] {
            let e = PlaceFile::parse(&format!("{head}{extra}")).unwrap_err();
            assert!(e.contains("door"), "{extra:?} gave {e}");
        }
    }

    #[test]
    fn the_move_is_the_games_placement_or_the_consoles_setpos() {
        let base = "version = 1\n[[place]]\nname = \"a\"\nworld = \"W\"\nx = 1\ny = 1\nz = 1\n";
        assert!(!PlaceFile::parse(base).unwrap().places[0].setpos);
        assert!(
            PlaceFile::parse(&format!("{base}move = \"setpos\"\n"))
                .unwrap()
                .places[0]
                .setpos
        );
        assert!(PlaceFile::parse(&format!("{base}move = \"teleport\"\n"))
            .unwrap_err()
            .contains("setpos"));
    }

    /// Script lines: one in quotes or a list, single quotes holding double quotes, commas and `#` inside a
    /// quoted line kept; a reference to run them on only with lines; nothing else is a script.
    #[test]
    fn a_place_runs_script_lines_once_ready_on_the_player_or_a_reference() {
        let base = "version = 1\n[[place]]\nname = \"a\"\nworld = \"W\"\nx = 1\ny = 1\nz = 1\n";
        let p = &PlaceFile::parse(base).unwrap().places[0];
        assert!(p.script.is_empty());
        assert_eq!(p.script_ref, None);
        let one = PlaceFile::parse(&format!("{base}script = \"kNVSEReset\"\n")).unwrap();
        assert_eq!(one.places[0].script, ["kNVSEReset"]);
        let many = PlaceFile::parse(&format!(
            "{base}script = ['kNVSEReset', 'PrintC \"a, b # %g\" 1', \"player.ForceStopIdle\"] # two\nscript_ref = \"DocRef\"\n"
        ))
        .unwrap();
        assert_eq!(
            many.places[0].script,
            [
                "kNVSEReset",
                "PrintC \"a, b # %g\" 1",
                "player.ForceStopIdle"
            ]
        );
        assert_eq!(many.places[0].script_ref.as_deref(), Some("DocRef"));
        for bad in ["script = 1", "script = []", "script = ['']", "script = [1]"] {
            assert!(
                PlaceFile::parse(&format!("{base}{bad}\n"))
                    .unwrap_err()
                    .contains("`script` is a script line"),
                "{bad}"
            );
        }
        assert!(PlaceFile::parse(&format!("{base}script_ref = \"R\"\n"))
            .unwrap_err()
            .contains("needs `script`"));
        assert!(PlaceFile::parse(&format!("{base}script = 'it's'\n")).is_err());
    }

    #[test]
    fn coordinates_and_references_do_not_mix() {
        let both = "version = 1\n[[place]]\nname = \"a\"\nref = \"R\"\nx = 1\ny = 1\nz = 1\n";
        assert!(PlaceFile::parse(both)
            .unwrap_err()
            .contains("takes dx, dy, dz"));
        let stray =
            "version = 1\n[[place]]\nname = \"a\"\nworld = \"W\"\nx = 1\ny = 1\nz = 1\ndx = 5\n";
        assert!(PlaceFile::parse(stray)
            .unwrap_err()
            .contains("need a `ref`"));
    }

    #[test]
    fn aim_gives_compass_heading_and_a_pitch_that_looks_down_for_a_lower_target() {
        let close = |a: f64, b: f64| (a - b).abs() < 1e-9;
        let (h, p) = aim([0.0; 3], [0.0, 100.0, 0.0]);
        assert!(close(h, 0.0) && close(p, 0.0));
        let (h, _) = aim([0.0; 3], [100.0, 0.0, 0.0]);
        assert!(close(h, 90.0));
        let (h, _) = aim([0.0; 3], [-100.0, 0.0, 0.0]);
        assert!(close(h, 270.0));
        let (_, p) = aim([0.0; 3], [100.0, 0.0, -100.0]);
        assert!(close(p, 45.0), "a target below is looked down at: {p}");
        let (_, p) = aim([0.0; 3], [0.0, 100.0, 100.0]);
        assert!(close(p, -45.0));
    }

    #[test]
    fn duplicate_names_are_refused() {
        let one = "[[place]]\nname = \"a\"\nworld = \"W\"\nx = 1\ny = 1\nz = 1\n";
        let e = PlaceFile::parse(&format!("version = 1\n{one}{one}")).unwrap_err();
        assert!(e.contains("used twice"), "{e}");
    }

    #[test]
    fn a_hash_inside_a_string_is_not_a_comment() {
        let t = "version = 1\n[[place]]\nname = \"a\"\nworld = \"W#1\"\nx=1\ny=2\nz=3";
        assert_eq!(PlaceFile::parse(t).unwrap().places[0].world, "W#1");
    }

    #[test]
    fn a_camera_is_a_world_position_or_an_offset_and_may_look_at_a_point() {
        let base = "version = 1\n[[place]]\nname = \"a\"\nworld = \"W\"\nx = 1\ny = 2\nz = 3\n";
        let none = PlaceFile::parse(base).unwrap();
        assert_eq!(none.places[0].camera, None);
        let up = PlaceFile::parse(&format!("{base}camera_dz = 6000\ncamera_dx = -10\n")).unwrap();
        assert_eq!(
            up.places[0].camera,
            Some(Camera::Above([-10.0, 0.0, 6000.0]))
        );
        let at =
            PlaceFile::parse(&format!("{base}camera = [5, 6, 7]\nlook = [1, 1, 1]\n")).unwrap();
        assert_eq!(at.places[0].camera, Some(Camera::At([5.0, 6.0, 7.0])));
        assert_eq!(at.places[0].look, Some([1.0; 3]));
        assert!(
            PlaceFile::parse(&format!("{base}camera = [5, 6, 7]\ncamera_dz = 1\n"))
                .unwrap_err()
                .contains("two ways")
        );
        assert!(PlaceFile::parse(&format!("{base}look = [1, 1, 1]\n"))
            .unwrap_err()
            .contains("needs a camera"));
        assert!(PlaceFile::parse(&format!("{base}camera = [5, 6]\n"))
            .unwrap_err()
            .contains("three numbers"));
    }

    #[test]
    fn a_look_turns_once_around_then_walks_the_way_it_faces() {
        let at = [10.0, 20.0, 5.0];
        // 10 frames: 6 turn (60 degrees a frame), 4 walk.
        let (h, p, what) = look_pose(0, 10, 90.0, at);
        assert_eq!((what, p), ("turning", at));
        assert!((h - 150.0).abs() < 1e-9, "{h}");
        let (h, p, what) = look_pose(5, 10, 90.0, at);
        assert_eq!((what, p), ("turning", at));
        assert!(
            (h - 90.0).abs() < 1e-9,
            "a full turn ends where it began: {h}"
        );
        // Facing 90 is +x: the steps go that way.
        let (h, p, what) = look_pose(6, 10, 90.0, at);
        assert_eq!(what, "walking");
        assert!((h - 90.0).abs() < 1e-9);
        assert!(
            (p[0] - 15.0).abs() < 1e-9 && (p[1] - 20.0).abs() < 1e-6 && p[2] == 5.0,
            "{p:?}"
        );
        let (_, p, _) = look_pose(9, 10, 90.0, at);
        assert!((p[0] - 30.0).abs() < 1e-9, "{p:?}");
        // One frame still turns, and no frames do not divide by zero.
        assert_eq!(look_pose(0, 1, 0.0, at).2, "turning");
        assert_eq!(look_pose(0, 0, 0.0, at).2, "turning");
    }

    #[test]
    fn a_place_names_the_plugin_its_world_comes_from() {
        let f = PlaceFile::parse(
            "version = 1\n[[place]]\nname = \"big-mt\"\nworld = \"NVDLC03BigMT\"\nx = 1\ny = 2\nz = 3\nplugin = \"OldWorldBlues.esm\"\n[[place]]\nname = \"base\"\nworld = \"WastelandNV\"\nx = 1\ny = 2\nz = 3\n",
        )
        .unwrap();
        assert_eq!(f.places[0].plugin.as_deref(), Some("OldWorldBlues.esm"));
        assert_eq!(f.places[1].plugin, None, "a base game place needs none");
        for bad in [
            "\"\"",
            "\"Data/OldWorldBlues.esm\"",
            "\"OldWorldBlues\"",
            "3",
        ] {
            let text = format!(
                "version = 1\n[[place]]\nname = \"a\"\nworld = \"W\"\nx = 1\ny = 2\nz = 3\nplugin = {bad}\n"
            );
            assert!(PlaceFile::parse(&text).is_err(), "{bad} is not a plugin");
        }
    }

    #[test]
    fn a_bench_look_stands_through_the_warm_up_then_makes_the_same_moves_each_pass() {
        let at = [100.0, 200.0, 5.0];
        // Warm-up: standing still, facing the place's heading.
        for f in 0..4 {
            assert_eq!(look_pass_pose(f, 4, 10, 90.0, at), (90.0, at, "standing"));
        }
        // A pass of 10: 6 frames turning, 2 out, 2 back.
        let pass: Vec<_> = (4..14)
            .map(|f| look_pass_pose(f, 4, 10, 90.0, at))
            .collect();
        let what: Vec<&str> = pass.iter().map(|p| p.2).collect();
        assert_eq!(
            what,
            [
                "turning",
                "turning",
                "turning",
                "turning",
                "turning",
                "turning",
                "walking",
                "walking",
                "walking back",
                "walking back"
            ]
        );
        assert!((pass[5].0 - 90.0).abs() < 1e-9, "the turn is a full one");
        // Facing 90 is +x: out 5 and 10 units, back facing 270, to the start.
        assert!((pass[6].1[0] - 105.0).abs() < 1e-9 && (pass[7].1[0] - 110.0).abs() < 1e-9);
        assert!((pass[8].0 - 270.0).abs() < 1e-9);
        assert!((pass[8].1[0] - 105.0).abs() < 1e-9, "{:?}", pass[8].1);
        assert!(
            (pass[9].1[0] - 100.0).abs() < 1e-9,
            "the pass ends where it began"
        );
        assert!(pass.iter().all(|p| p.1[2] == 5.0));
        // The next pass is the same, frame for frame.
        for f in 0..10 {
            assert_eq!(
                look_pass_pose(14 + f, 4, 10, 90.0, at),
                pass[f as usize],
                "frame {f} of pass 2"
            );
        }
        // An odd number of walking frames still ends at the start; a pass of 0 frames does not divide by zero.
        assert!((look_pass_pose(10, 0, 11, 0.0, at).1[1] - 200.0).abs() < 1e-9);
        assert_eq!(look_pass_pose(3, 0, 0, 0.0, at).2, "turning");
    }

    #[test]
    fn a_path_is_walked_by_distance_and_loops() {
        let p = [[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [10.0, 10.0, 0.0]];
        assert_eq!(path_point(&p, 0.0), Some([0.0, 0.0, 0.0]));
        assert_eq!(path_point(&p, 5.0), Some([5.0, 0.0, 0.0]));
        assert_eq!(path_point(&p, 15.0), Some([10.0, 5.0, 0.0]));
        // The loop back to the first point: 20 along the legs, 14.14 back; 25 is 5 into the way home.
        let back = path_point(&p, 25.0).unwrap();
        assert!(
            (back[0] - 10.0 + 5.0 / 2f64.sqrt()).abs() < 1e-9,
            "{back:?}"
        );
        let total = 20.0 + 200f64.sqrt();
        assert_eq!(path_point(&p, total + 5.0), path_point(&p, 5.0));
        assert_eq!(path_point(&[[1.0, 2.0, 3.0]], 99.0), Some([1.0, 2.0, 3.0]));
        assert_eq!(path_point(&[], 1.0), None);
    }

    #[test]
    fn a_place_may_walk_a_path_at_a_speed() {
        let t = "version = 1\n[[place]]\nname = \"a\"\nworld = \"W\"\nx = 1\ny = 2\nz = 3\npath = [[0, 0, 0], [10, 0, 0]]\npath_speed = 4\n";
        let p = &PlaceFile::parse(t).unwrap().places[0];
        assert_eq!((p.path.len(), p.path_speed), (2, 4.0));
        assert_eq!(
            PlaceFile::parse(&t.replace("path_speed = 4\n", ""))
                .unwrap()
                .places[0]
                .path_speed,
            10.0
        );
    }

    #[test]
    fn the_move_may_be_a_queued_request_like_the_games_own() {
        let t = "version = 1\n[[place]]\nname = \"a\"\nworld = \"W\"\nx = 1\ny = 2\nz = 3\nmove = \"request\"\n";
        let p = &PlaceFile::parse(t).unwrap().places[0];
        assert!(p.request && !p.setpos);
        assert!(PlaceFile::parse(&t.replace("request", "teleport"))
            .unwrap_err()
            .contains("request"));
    }
}
