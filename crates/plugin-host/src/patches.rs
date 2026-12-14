// SPDX-License-Identifier: GPL-3.0-only
//! The game's own code, as a plugin sees it. The engine runs the game as translated Rust, so the
//! executable's code bytes are not in guest memory (and Steam's are encrypted on disk): a plugin
//! that patches the game (a hook, a changed constant, a `jmp` into its own code) writes to
//! addresses that are not mapped. Those writes are kept here, per plugin, in the order made: they
//! are the plugin's patch-site table. A write is never applied (nothing runs from these bytes);
//! a read gives back what the plugin wrote there itself, else zero, and is counted.
//!
//! What the patches meant is the engine's to supply where it matters (the fork's own fixes and
//! the built-in extenders); the table says which sites a plugin touches and whether a site is a
//! function's entry, which the engine can wrap, or the inside of one, which it cannot.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

/// The addresses of the executable's image (code and data) that are not guest memory here.
pub const GAME_IMAGE: std::ops::Range<u32> = 0x0040_0000..0x0140_9000;

/// One run of bytes a plugin wrote into the game's code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Write {
    /// The index of the plugin (in [`crate::plugins_loaded`]) that wrote it.
    pub plugin: usize,
    pub addr: u32,
    pub bytes: Vec<u8>,
}

#[derive(Default, Debug)]
pub struct Shadow {
    bytes: BTreeMap<u32, u8>,
    /// The plugin whose code runs (the writes are its).
    pub who: usize,
    pub writes: Vec<Write>,
    /// Addresses read that no plugin had written: (plugin, address).
    pub reads: BTreeSet<(usize, u32)>,
    /// The executable's own code bytes, when the user supplied an unpacked copy: (address, bytes).
    pub image: Vec<(u32, Vec<u8>)>,
    /// The mapped plugin images: (base, size).
    pub mapped: Vec<(u32, u32)>,
    /// Words of the game's own tables a plugin pointed at plugin code ([`Shadow::note_word`]).
    hooks: Vec<Hook>,
}

/// A word in the game's image (a vtable slot, a function pointer) a plugin overwrote with an
/// address inside a plugin image: a hook. Such a write is data and is applied; what the word
/// held is kept so a plugin that fails can give it back ([`Shadow::take_hooks`]).
#[derive(Clone, Debug, PartialEq, Eq)]
struct Hook {
    plugin: usize,
    slot: u32,
    /// What the word held before the plugin's first write to it.
    old: u32,
    /// What the plugin wrote last.
    new: u32,
}

pub type Shared = Rc<RefCell<Shadow>>;

impl Shadow {
    pub fn write(&mut self, addr: u32, data: &[u8]) {
        for (i, &b) in data.iter().enumerate() {
            self.bytes.insert(addr.wrapping_add(i as u32), b);
        }
        let who = self.who;
        if let Some(last) = self.writes.last_mut() {
            if last.plugin == who && last.addr.wrapping_add(last.bytes.len() as u32) == addr {
                last.bytes.extend_from_slice(data);
                return;
            }
        }
        self.writes.push(Write {
            plugin: who,
            addr,
            bytes: data.to_vec(),
        });
    }

    fn in_plugin(&self, addr: u32) -> bool {
        self.mapped
            .iter()
            .any(|&(base, size)| addr >= base && addr - base < size)
    }

    /// The running plugin wrote the word `new` over `old` at `addr` in guest memory. Kept when
    /// it is a hook: a word of the game's tables ([`in_game_tables`]) now pointing into a plugin
    /// image. A second write to the same word keeps the first old value (the game's).
    pub fn note_word(&mut self, addr: u32, old: u32, new: u32) {
        if !in_game_tables(addr, 4) || !self.in_plugin(new) {
            return;
        }
        let who = self.who;
        match self
            .hooks
            .iter_mut()
            .find(|h| h.plugin == who && h.slot == addr)
        {
            Some(h) => h.new = new,
            None => self.hooks.push(Hook {
                plugin: who,
                slot: addr,
                old,
                new,
            }),
        }
    }

    /// Whether a 4-byte write of `value` to `addr` may be a hook ([`Shadow::note_word`]): the
    /// cheap test made before the old word is read.
    pub fn may_hook(&self, addr: u32, value: u32) -> bool {
        in_game_tables(addr, 4) && self.in_plugin(value)
    }

    /// The game's word a plugin replaced with `new` (the function that was in the slot the game
    /// now reaches the plugin's function through), when exactly one such word is known.
    pub fn replaced_by(&self, new: u32) -> Option<u32> {
        let mut olds = self.hooks.iter().filter(|h| h.new == new).map(|h| h.old);
        let first = olds.next()?;
        olds.all(|o| o == first).then_some(first)
    }

    /// Takes the hooks of `plugin` out of the list: (slot, the game's word, the plugin's word).
    pub fn take_hooks(&mut self, plugin: usize) -> Vec<(u32, u32, u32)> {
        let (its, others): (Vec<Hook>, Vec<Hook>) = std::mem::take(&mut self.hooks)
            .into_iter()
            .partition(|h| h.plugin == plugin);
        self.hooks = others;
        its.into_iter().map(|h| (h.slot, h.old, h.new)).collect()
    }

    pub fn read(&mut self, addr: u32, out: &mut [u8]) {
        for (i, o) in out.iter_mut().enumerate() {
            let a = addr.wrapping_add(i as u32);
            let original = self
                .image
                .iter()
                .find(|(at, d)| a >= *at && ((a - *at) as usize) < d.len())
                .map(|(at, d)| d[(a - *at) as usize]);
            match self.bytes.get(&a).copied().or(original) {
                Some(b) => *o = b,
                None => {
                    *o = 0;
                    self.reads.insert((self.who, a));
                }
            }
        }
    }
}

/// Whether `addr..addr + len` lies in the executable's image.
pub fn in_image(addr: u32, len: u32) -> bool {
    GAME_IMAGE.contains(&addr) && GAME_IMAGE.contains(&addr.saturating_add(len.max(1) - 1))
}

/// The script command records the game reads: the host's copy of the executable's table, grown
/// with the extenders' commands (`nvse::table`, as xNVSE's `CommandTable` moves it), not in the
/// image. A plugin reaches a record through xNVSE's `GetByOpcode` and writes its own handler over
/// `+0x18` (#1405: lStewieAl's Tweaks over `AddItem`'s).
pub const COMMAND_RECORDS: std::ops::Range<u32> =
    nvse::table::TABLE_AT..nvse::table::TABLE_AT + nvse::table::TABLE_ROOM;

/// Whether `len` bytes at `addr` lie in the game's tables a plugin hooks by writing a word: the
/// executable's image ([`in_image`]) or the script command records ([`COMMAND_RECORDS`]).
pub fn in_game_tables(addr: u32, len: u32) -> bool {
    let last = addr.saturating_add(len.max(1) - 1);
    in_image(addr, len) || (COMMAND_RECORDS.contains(&addr) && COMMAND_RECORDS.contains(&last))
}

/// One patch site of a plugin, for the table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Site {
    pub plugin: String,
    pub addr: u32,
    pub bytes: Vec<u8>,
    /// The site is the entry of a function the engine has: it can be wrapped. Otherwise it is
    /// inside a function (a changed constant or branch), which has no seam.
    pub function_entry: bool,
}

impl Site {
    pub fn describe(&self) -> String {
        let hex: Vec<String> = self
            .bytes
            .iter()
            .take(16)
            .map(|b| format!("{b:02x}"))
            .collect();
        format!(
            "{} wrote {:#010x}: {}{} ({})",
            self.plugin,
            self.addr,
            hex.join(" "),
            if self.bytes.len() > 16 { " ..." } else { "" },
            if self.function_entry {
                "function entry"
            } else {
                "inside a function"
            }
        )
    }
}
