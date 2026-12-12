// SPDX-License-Identifier: GPL-3.0-only
//! kNVSE's settings (`kNVSE.ini`) and the commands that read and change them.
//!
//! Translated from kNVSE (korri123/kNVSE at 0777ffb, `NOTICE`), `settings.h` and `settings.cpp`:
//! the table of settings (`s_settings`: section, key, type, default, range, when a change takes
//! effect, the settings it requires), `Find` (by key or by its short name), `ShortName`, `Clamp`,
//! `GetNumber`, `SetNumber`, `SetText`, `IsRequirementMet`, `NeedsRestart` and the reading part
//! of `Load` (CSimpleIniA's `GetValue`, `GetLongValue`, `GetDoubleValue`); and from
//! `commands_animation.cpp` the commands `CreateCommands` builds last: GetkNVSESetting,
//! SetkNVSESetting and kNVSEToggleSetting. Their opcodes are the builder's: `0x3929` plus the
//! command's place in `CreateCommands`.
//!
//! Every release setting is registered and stored, and the commands read and change it as kNVSE
//! does. What a setting switches is a feature of kNVSE (blend smoothing, the blend fixes, the
//! start and stop animations, the animation file fixes, the engine fixes); none of those is
//! built in this crate yet, so [`Setting::built`] is false for every one: changing a setting
//! changes the stored value and nothing else until its feature is built. The debug-only setting
//! (`bWeaponHandBlendDebugLog`, `_DEBUG` builds) is not in the release table and not here.
//!
//! `Load` also writes the keys a file lacks back to it and deletes removed keys; the port reads
//! `Data\NVSE\Plugins\kNVSE.ini` and does not write it (the commands do not save either: kNVSE's
//! `Save` runs from its menu only).

use crate::commands::{p, Command, STRING};
use engine_core::prelude::*;
use nvse::commands::Read;
use nvse::table::{Param, Returns};
use nvse::{handled, CommandArgs};

/// The opcodes (`0x3929` plus the place in `CreateCommands`).
pub const GET_KNVSE_SETTING: u32 = 0x3958;
pub const SET_KNVSE_SETTING: u32 = 0x3959;
pub const KNVSE_TOGGLE_SETTING: u32 = 0x395a;

/// `kIniPath`.
pub const INI_PATH: &[u8] = b"Data\\NVSE\\Plugins\\kNVSE.ini";

/// The type of a setting's value (the `std::variant` of `Setting::value`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Bool,
    Int,
    Float,
    Text,
}

/// `Settings::Apply`: when a changed value takes effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Apply {
    Live,
    NewAnimations,
    RestartToEnable,
    Restart,
}

/// One setting of the table (`Settings::Setting`; its menu label, summary and INI comment are
/// kNVSE's prose and are not carried).
#[derive(Debug, Clone, Copy)]
pub struct Setting {
    pub section: &'static str,
    pub key: &'static str,
    pub kind: Kind,
    pub default: f64,
    pub default_text: &'static str,
    /// The range a value is clamped to, when `min < max`.
    pub min: f64,
    pub max: f64,
    pub apply: Apply,
    /// Keys of bool settings it does nothing without.
    pub requires: &'static [&'static str],
    /// Whether this crate builds the feature the setting switches. False for every setting
    /// today: a changed value is stored and read back, and changes nothing else.
    pub built: bool,
}

const fn flag(
    section: &'static str,
    key: &'static str,
    default: f64,
    apply: Apply,
    requires: &'static [&'static str],
) -> Setting {
    Setting {
        section,
        key,
        kind: Kind::Bool,
        default,
        default_text: "",
        min: 0.0,
        max: 0.0,
        apply,
        requires,
        built: false,
    }
}

const fn ranged(
    section: &'static str,
    key: &'static str,
    kind: Kind,
    default: f64,
    (min, max): (f64, f64),
    apply: Apply,
    requires: &'static [&'static str],
) -> Setting {
    Setting {
        section,
        key,
        kind,
        default,
        default_text: "",
        min,
        max,
        apply,
        requires,
        built: false,
    }
}

const GENERAL: &str = "General";
const BLEND: &str = "Blend Fixes";
const ANIM: &str = "Anim Fixes";
const ENGINE: &str = "Engine Fixes";
const SMOOTHING: &[&str] = &["bBlendSmoothing"];

use Apply::{Live, NewAnimations, Restart, RestartToEnable};

/// `s_settings` (release build), in the order kNVSE adds the keys to a new file.
pub const SETTINGS: &[Setting] = &[
    ranged(
        GENERAL,
        "iConsoleLogLevel",
        Kind::Int,
        1.0,
        (0.0, 2.0),
        Live,
        &[],
    ),
    ranged(
        GENERAL,
        "iErrorLogLevel",
        Kind::Int,
        1.0,
        (0.0, 2.0),
        Live,
        &[],
    ),
    flag(BLEND, "bBlendSmoothing", 1.0, RestartToEnable, &[]),
    ranged(
        BLEND,
        "fBlendSmoothness",
        Kind::Float,
        0.0,
        (0.0, 1.0),
        Live,
        SMOOTHING,
    ),
    flag(BLEND, "bFixSpineBlendBug", 1.0, RestartToEnable, SMOOTHING),
    flag(BLEND, "bFixWeaponHandBlend", 1.0, Live, &[]),
    flag(
        BLEND,
        "bKeepLeftHandOnWeapon",
        1.0,
        Live,
        &["bFixWeaponHandBlend"],
    ),
    flag(BLEND, "bFixBlendFromPose", 1.0, RestartToEnable, SMOOTHING),
    flag(BLEND, "bFixWeaponParentSwitch", 1.0, Live, SMOOTHING),
    flag(
        BLEND,
        "bEaseWeaponHolster",
        1.0,
        Live,
        &["bBlendSmoothing", "bFixWeaponParentSwitch"],
    ),
    flag(BLEND, "bFixGaitSwitch", 1.0, Live, SMOOTHING),
    flag(BLEND, "bFixMovementMorphKeys", 1.0, Live, SMOOTHING),
    flag(BLEND, "bFixOverlappingBlends", 1.0, Live, SMOOTHING),
    flag(BLEND, "bMovementTransitions", 1.0, Live, SMOOTHING),
    flag(
        BLEND,
        "bAimTransitions",
        1.0,
        Live,
        &["bBlendSmoothing", "bFixSpineBlendBug"],
    ),
    flag(GENERAL, "bFixAttackISTransition", 1.0, Live, &[]),
    flag(BLEND, "bFixBlendSamePriority", 1.0, Live, &[]),
    flag(
        ANIM,
        "bFixEndKeyTimeShorterThanStopTime",
        1.0,
        NewAnimations,
        &[],
    ),
    flag(
        ANIM,
        "bFixWrongAKeyInRespectEndKeyAnim",
        1.0,
        NewAnimations,
        &[],
    ),
    flag(ANIM, "bFixWrongPrnKey", 1.0, NewAnimations, &[]),
    flag(ANIM, "bFixWrongAnimName", 1.0, NewAnimations, &[]),
    flag(ANIM, "bFixMissingPrnKey", 1.0, NewAnimations, &[]),
    flag(ANIM, "bFixReloadStartAllowReloadTweak", 1.0, Live, &[]),
    flag(ANIM, "bFixWeaponStance", 1.0, Live, &[]),
    flag(ANIM, "bFixShortGaitBlend", 1.0, NewAnimations, &[]),
    Setting {
        section: ANIM,
        key: "sLegacyAnimTimePaths",
        kind: Kind::Text,
        default: 0.0,
        default_text: "B42Inject,B42Interact,B42Loot",
        min: 0.0,
        max: 0.0,
        apply: Live,
        requires: &[],
        built: false,
    },
    flag(ENGINE, "bFixLoopingReloads", 1.0, Live, &[]),
    flag(ENGINE, "bFixModReloadAnims", 1.0, Restart, &[]),
    flag(ENGINE, "bFixNPCLoopingReloads", 1.0, Restart, &[]),
    flag(ENGINE, "bFixAccumRootBlend", 1.0, Live, &[]),
    flag(ENGINE, "bFixAimUpDownVariants", 1.0, Restart, &[]),
    flag(ENGINE, "bFixIdleStrafing", 1.0, Restart, &[]),
    flag(BLEND, "bFixBlendAnimMultipliers", 1.0, Live, &[]),
    flag(ENGINE, "bJamAfterShot", 0.0, Live, &[]),
];

/// A stored value (`bool`, `int`, `float` or `std::string`, as the setting's type).
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Bool(bool),
    Int(i32),
    Float(f32),
    Text(Vec<u8>),
}

/// The values of every setting (`g_pluginSettings`), in [`SETTINGS`]' order, with what each was
/// when loaded (`s_loadedText`, for [`Values::needs_restart`]).
#[derive(Debug, Clone)]
pub struct Values {
    values: Vec<Value>,
    loaded: Vec<Value>,
    /// `legacyAnimTimePaths`: `sLegacyAnimTimePaths` split at its commas (`OnChanged`).
    pub legacy_anim_time_paths: Vec<Vec<u8>>,
}

impl Default for Values {
    fn default() -> Self {
        let mut v = Values {
            values: Vec::with_capacity(SETTINGS.len()),
            loaded: Vec::new(),
            legacy_anim_time_paths: Vec::new(),
        };
        for s in SETTINGS {
            v.values.push(match s.kind {
                Kind::Bool => Value::Bool(false),
                Kind::Int => Value::Int(0),
                Kind::Float => Value::Float(0.0),
                Kind::Text => Value::Text(Vec::new()),
            });
        }
        for i in 0..SETTINGS.len() {
            v.set_default(i);
        }
        v.loaded = v.values.clone();
        v
    }
}

/// `ShortName`: the key without its type letter and a leading "Fix" (when more is left).
fn short_name(key: &str) -> &[u8] {
    let key = &key.as_bytes()[1..];
    if key.len() > 3 && key[..3].eq_ignore_ascii_case(b"fix") {
        &key[3..]
    } else {
        key
    }
}

/// `Find`: the setting whose key or short name is `name`, case-insensitive.
pub fn find(name: &[u8]) -> Option<usize> {
    SETTINGS.iter().position(|s| {
        name.eq_ignore_ascii_case(s.key.as_bytes()) || name.eq_ignore_ascii_case(short_name(s.key))
    })
}

/// `Clamp`: a bool is 0 or 1; a number is held in the range when there is one.
fn clamp(s: &Setting, number: f64) -> f64 {
    if s.kind == Kind::Bool {
        return if number != 0.0 { 1.0 } else { 0.0 };
    }
    if s.min < s.max {
        return number.clamp(s.min, s.max);
    }
    number
}

/// `std::lround`: to the nearest, halves away from zero (saturated to the `int`).
fn lround(number: f64) -> i32 {
    let r = number.round();
    if r.is_nan() {
        0
    } else {
        r as i32
    }
}

/// `std::from_chars` of a `double` (general format): the whole text a number, no sign `+`, no
/// leading space, `inf` and `nan` taken.
fn from_chars(text: &[u8]) -> Option<f64> {
    if text.first() == Some(&b'+') || text.first().is_some_and(u8::is_ascii_whitespace) {
        return None;
    }
    let text = std::str::from_utf8(text).ok()?;
    let lower = text.to_ascii_lowercase();
    // `from_chars` takes `inf`, `infinity` and `nan` (also `nan(...)`), not Rust's `+` forms.
    if lower.starts_with("nan(") && lower.ends_with(')') {
        return Some(f64::NAN);
    }
    text.parse::<f64>().ok()
}

/// `sv::trim`: spaces, tabs and line ends off both ends.
fn trim(text: &[u8]) -> &[u8] {
    let ws = |b: &u8| matches!(b, b' ' | b'\t' | b'\r' | b'\n' | b'\x0b' | b'\x0c');
    let start = text.iter().position(|b| !ws(b)).unwrap_or(text.len());
    let end = text.iter().rposition(|b| !ws(b)).map_or(start, |i| i + 1);
    &text[start..end]
}

impl Values {
    /// The value of the setting at `index`.
    pub fn value(&self, index: usize) -> &Value {
        &self.values[index]
    }

    /// `GetNumber`: the value as a number, 0 for text.
    pub fn number(&self, index: usize) -> f64 {
        match &self.values[index] {
            Value::Bool(b) => f64::from(u8::from(*b)),
            Value::Int(i) => f64::from(*i),
            Value::Float(f) => f64::from(*f),
            Value::Text(_) => 0.0,
        }
    }

    /// `SetNumber`: clamped, stored as the setting's type (a text setting keeps its text).
    pub fn set_number(&mut self, index: usize, number: f64) {
        let number = clamp(&SETTINGS[index], number);
        match &mut self.values[index] {
            Value::Bool(b) => *b = number != 0.0,
            Value::Int(i) => *i = lround(number),
            Value::Float(f) => *f = number as f32,
            Value::Text(_) => {}
        }
        self.changed(index);
    }

    /// `SetText`: a text setting takes the text; any other the text read as a number (trimmed),
    /// false when it is not one.
    pub fn set_text(&mut self, index: usize, text: &[u8]) -> bool {
        if let Value::Text(t) = &mut self.values[index] {
            *t = text.to_vec();
            self.changed(index);
            return true;
        }
        match from_chars(trim(text)) {
            Some(number) => {
                self.set_number(index, number);
                true
            }
            None => false,
        }
    }

    /// `ResetToDefault`.
    pub fn reset_to_default(&mut self, index: usize) {
        self.set_default(index);
    }

    /// `SetDefault`.
    fn set_default(&mut self, index: usize) {
        let s = &SETTINGS[index];
        if let Value::Text(t) = &mut self.values[index] {
            *t = s.default_text.as_bytes().to_vec();
            self.changed(index);
        } else {
            self.set_number(index, s.default);
        }
    }

    /// `OnChanged`: the legacy paths follow their text.
    fn changed(&mut self, index: usize) {
        if let Value::Text(text) = &self.values[index] {
            if SETTINGS[index].key == "sLegacyAnimTimePaths" {
                self.legacy_anim_time_paths = split(text);
            }
        }
    }

    /// `IsRequirementMet`: every setting it requires is on.
    pub fn requirement_met(&self, index: usize) -> bool {
        SETTINGS[index]
            .requires
            .iter()
            .all(|key| find(key.as_bytes()).is_none_or(|r| self.number(r) != 0.0))
    }

    /// `NeedsRestart`: a `Restart` setting changed since it was loaded, or a `RestartToEnable`
    /// one switched on that was loaded off.
    pub fn needs_restart(&self, index: usize) -> bool {
        match SETTINGS[index].apply {
            Restart => self.values[index] != self.loaded[index],
            RestartToEnable => {
                self.number(index) != 0.0 && self.loaded[index] == Value::Bool(false)
            }
            _ => false,
        }
    }

    /// The reading part of `Load`: each setting the file has takes its value (a text setting the
    /// text; a number as `GetDoubleValue` or `GetLongValue` reads it, the default when it is not
    /// one); one the file lacks keeps its default. What is read becomes the loaded value.
    pub fn load_ini(&mut self, text: &[u8]) {
        let ini = Ini::parse(text);
        for (i, s) in SETTINGS.iter().enumerate() {
            match ini.get(s.section, s.key) {
                None => self.set_default(i),
                Some(value) => match s.kind {
                    Kind::Text => {
                        self.values[i] = Value::Text(value.to_vec());
                        self.changed(i);
                    }
                    Kind::Float => self.set_number(i, double_value(value).unwrap_or(s.default)),
                    Kind::Bool | Kind::Int => {
                        let n = long_value(value).map_or(s.default, f64::from);
                        self.set_number(i, n);
                    }
                },
            }
        }
        self.loaded = self.values.clone();
    }
}

/// `SplitString` at commas: empty for an empty text.
fn split(text: &[u8]) -> Vec<Vec<u8>> {
    if text.is_empty() {
        return Vec::new();
    }
    text.split(|&b| b == b',').map(<[u8]>::to_vec).collect()
}

/// `GetLongValue`: `0x` and hex digits, else decimal (`strtol`); the whole value must be read.
fn long_value(value: &[u8]) -> Option<i32> {
    if value.is_empty() {
        return None;
    }
    let (digits, radix) = match value {
        [b'0', b'x' | b'X', rest @ ..] => (rest, 16),
        _ => (value, 10),
    };
    if digits.is_empty() {
        return None;
    }
    let text = std::str::from_utf8(digits).ok()?;
    let text = text.trim_start_matches(|c: char| c.is_ascii_whitespace());
    let (negative, body) = match text.as_bytes().first() {
        Some(b'-') => (true, &text[1..]),
        Some(b'+') => (false, &text[1..]),
        _ => (false, text),
    };
    if body.is_empty() || !body.bytes().all(|b| (b as char).is_digit(radix)) {
        return None;
    }
    // `strtol` saturates at the `long` (32 bits on Windows).
    let magnitude = i64::from_str_radix(body, radix).unwrap_or(i64::MAX);
    let n = if negative { -magnitude } else { magnitude };
    Some(n.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32)
}

/// `GetDoubleValue`: `strtod`; the whole value must be read.
fn double_value(value: &[u8]) -> Option<f64> {
    let text = std::str::from_utf8(value).ok()?;
    let text = text.trim_start_matches(|c: char| c.is_ascii_whitespace());
    text.parse::<f64>().ok()
}

/// The parts of a `CSimpleIniA` file `Load` reads: `[section]` lines, `key = value` lines (both
/// trimmed), `;` and `#` comment lines; sections and keys case-insensitive; the first value of a
/// key that appears twice.
struct Ini {
    entries: Vec<(Vec<u8>, Vec<u8>, Vec<u8>)>,
}

impl Ini {
    fn parse(text: &[u8]) -> Ini {
        let text = text.strip_prefix(b"\xef\xbb\xbf").unwrap_or(text);
        let mut section = Vec::new();
        let mut entries = Vec::new();
        for line in text.split(|&b| b == b'\n') {
            let line = trim(line);
            match line.first() {
                None | Some(b';' | b'#') => {}
                Some(b'[') => {
                    if let Some(end) = line.iter().position(|&b| b == b']') {
                        section = trim(&line[1..end]).to_vec();
                    }
                }
                Some(_) => {
                    if let Some(eq) = line.iter().position(|&b| b == b'=') {
                        let key = trim(&line[..eq]).to_vec();
                        let value = trim(&line[eq + 1..]).to_vec();
                        entries.push((section.clone(), key, value));
                    }
                }
            }
        }
        Ini { entries }
    }

    fn get(&self, section: &str, key: &str) -> Option<&[u8]> {
        self.entries
            .iter()
            .find(|(s, k, _)| {
                s.eq_ignore_ascii_case(section.as_bytes()) && k.eq_ignore_ascii_case(key.as_bytes())
            })
            .map(|(_, _, v)| v.as_slice())
    }
}

/// The settings, `kNVSE.ini` read first if it was not yet (`Settings::Load`). kNVSE reads it as
/// it loads; the port reads it at the built-in's install ([`load_at_install`]) when the game's file
/// calls are there, else at the first use.
pub fn values(e: &mut Engine) -> &mut Values {
    if !e.ext::<crate::State>().settings_loaded {
        let text = nvse::saveload::read_file(e, INI_PATH).unwrap_or_default();
        // Its keys the engine does not honour, named once in the log (#508).
        nvse::plugin_ini::report(e, "kNVSE.ini", &text);
        let state = e.ext::<crate::State>();
        state.settings_loaded = true;
        state.settings.load_ini(&text);
    }
    &mut e.ext::<crate::State>().settings
}

/// `Settings::Load` as kNVSE runs it, when it loads (`NVSEPlugin_Load`): `kNVSE.ini` read at the
/// built-in's install, so its keys the engine does not honour are named in the log once, whether
/// or not a script ever reads a setting. Nothing when the game's file calls are not there (a unit
/// test's stand-in engine): the first use reads it then.
pub fn load_at_install(e: &mut Engine) {
    if nvse::plugin_ini::can_read_files(e) {
        values(e);
    }
}

/// The first argument as a setting (`Settings::Find`), and the second argument's text.
fn named(e: &mut Engine, a: &CommandArgs) -> Option<(Option<usize>, Read)> {
    a.set_result(e, 0.0);
    let read = Read::of(e, a);
    if !read.ok {
        return None;
    }
    Some((find(&read.text(0)), read))
}

// Translated from kNVSE (korri123/kNVSE at 0777ffb), commands_animation.cpp: GetkNVSESetting.
/// `GetkNVSESetting name`: the setting's value as a number (0 for a text setting or none).
fn get_knvse_setting(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    if let Some((Some(index), _)) = named(e, &a) {
        let number = values(e).number(index);
        a.set_result(e, number);
    }
    handled(true)
}

// Translated from kNVSE (korri123/kNVSE at 0777ffb), commands_animation.cpp: SetkNVSESetting.
/// `SetkNVSESetting name value`: 1 when the setting took the text (`SetText`).
fn set_knvse_setting(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    if let Some((Some(index), read)) = named(e, &a) {
        let value = read.text(1);
        let ok = values(e).set_text(index, &value);
        a.set_result(e, f64::from(u8::from(ok)));
    }
    handled(true)
}

// Translated from kNVSE (korri123/kNVSE at 0777ffb), commands_animation.cpp: kNVSEToggleSetting.
/// `kNVSEToggleSetting name`: a bool setting switched, its new value; 0 for any other.
fn knvse_toggle_setting(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    if let Some((Some(index), _)) = named(e, &a) {
        if SETTINGS[index].kind == Kind::Bool {
            let settings = values(e);
            let off = settings.number(index) == 0.0;
            settings.set_number(index, f64::from(u8::from(off)));
            let number = settings.number(index);
            a.set_result(e, number);
        }
    }
    handled(true)
}

const NAME: &[Param] = &[p("sName", STRING, false)];
const NAME_VALUE: &[Param] = &[p("sName", STRING, false), p("sValue", STRING, false)];
const FEATURE: &[Param] = &[p("sFeatureName", STRING, false)];

/// The commands of this file, for the table.
pub(crate) fn commands() -> Vec<Command> {
    let c = |opcode, name, params, execute| Command {
        opcode,
        name,
        params,
        execute,
        returns: Returns::Default,
    };
    vec![
        c(
            GET_KNVSE_SETTING,
            "GetkNVSESetting",
            NAME,
            get_knvse_setting as AbiFn,
        ),
        c(
            SET_KNVSE_SETTING,
            "SetkNVSESetting",
            NAME_VALUE,
            set_knvse_setting,
        ),
        c(
            KNVSE_TOGGLE_SETTING,
            "kNVSEToggleSetting",
            FEATURE,
            knvse_toggle_setting,
        ),
    ]
}

#[cfg(test)]
#[path = "settings_tests.rs"]
mod tests;
