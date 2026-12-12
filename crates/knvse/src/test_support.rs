// SPDX-License-Identifier: GPL-3.0-only
//! What the tests share: an engine with xNVSE's table and the plugin installed, stand-ins for the
//! game functions the plugin calls (the model loader, `KFModel`s with a manual reference count,
//! animation groups, the sequence constructor and the manager), and a call through a command's
//! record as `EvaluateLine` makes it.

use engine_core::prelude::*;
use std::cell::RefCell;

pub const DATA: u32 = 0x0300_0000;
pub const OFFSET: u32 = 0x0300_0f00;
pub const RESULT: u32 = 0x0300_0f08;
pub const SCRIPT: u32 = 0x0300_1000;
pub const LIST: u32 = 0x0300_2000;

/// The model loader's singleton, and where the stand-ins put their objects.
const LOADER: u32 = 0x0301_0000;
pub const MODELS: u32 = 0x0302_0000;
/// The `KFModel` stand-in: `+4` its sequence, `+8` its group, `+0x10` the manual references.
pub const KF_REFS: u32 = 0x10;

/// The `.kf` files the loader finds (lower-case path, model), and every
/// `(manager, sequence, name, store targets)` the manager was given, and every
/// `(block, group, source)` the constructor was asked for.
#[derive(Default)]
pub struct World {
    pub files: Vec<(Vec<u8>, u32)>,
    pub added: Vec<[u32; 4]>,
    pub built: Vec<[u32; 3]>,
    pub next_block: u32,
    pub refuse_add: bool,
    /// Extra names the file finder lists (as archives hold them: any case, maybe twice).
    pub listed: Vec<Vec<u8>>,
    /// Every `(pattern, path)` the file finder was asked for.
    pub searched: Vec<(Vec<u8>, Vec<u8>, u32)>,
    /// Every `(animation, group, slot)` `Animation::StartGroup` was called with.
    pub started: Vec<[u32; 3]>,
    /// The game's next random numbers.
    pub random: Vec<u32>,
    /// Names freed, lists deleted.
    pub freed: Vec<u32>,
    pub deleted: Vec<u32>,
}

/// The group names the stand-in exe table holds, by id (from 0).
pub const GROUP_NAMES: [&str; 4] = ["Idle", "DynamicIdle", "SpecialIdle", "Forward"];

/// Where the file finder stand-in puts its lists and names.
const LISTS: u32 = 0x0301_8000;

/// The file finder stand-in (`FileFinder::BuildFileList`): the files of [`World::files`] directly
/// in the pattern's folder and the [`World::listed`] names in it, each named by the directory
/// part of `path` (as the game names them), in a list of nodes `[item, next]`; 0 for none.
fn build_file_list(e: &mut Engine, a: &[u32]) -> Ret {
    let pattern = e.mem.cstr(a[0]).to_vec();
    let path = e.mem.cstr(a[1]).to_vec();
    let dir_end = path.iter().rposition(|&b| b == b'\\').map_or(0, |i| i + 1);
    let dir = path[..dir_end].to_ascii_lowercase();
    let names: Vec<Vec<u8>> = WORLD.with(|w| {
        let mut w = w.borrow_mut();
        w.searched.push((pattern, path.clone(), a[2]));
        let mut names: Vec<Vec<u8>> = w
            .files
            .iter()
            .map(|(n, _)| n.clone())
            .chain(w.listed.iter().cloned())
            .filter(|n| {
                n.to_ascii_lowercase().starts_with(&dir) && !n[dir.len()..].contains(&b'\\')
            })
            .collect();
        names.reverse();
        names
    });
    if names.is_empty() {
        return Ret::default();
    }
    let list = LISTS;
    let mut node = list;
    let mut text = LISTS + 0x1000;
    for (i, name) in names.iter().enumerate() {
        e.mem.write(text, name);
        e.mem.set_u8(text + name.len() as u32, 0);
        e.mem.set_u32(node, text);
        let next = if i + 1 < names.len() {
            LISTS + 0x10 * (i as u32 + 1)
        } else {
            0
        };
        e.mem.set_u32(node + 4, next);
        node = next;
        text += 0x110;
    }
    Ret {
        eax: list,
        ..Ret::default()
    }
}

thread_local! {
    pub static WORLD: RefCell<World> = RefCell::new(World::default());
}

/// An engine with xNVSE's table, the stand-ins and the plugin answering "installed" as `on` says.
pub fn engine_as(on: bool) -> Engine {
    let mut e = engine_bare();
    crate::install_as(&mut e, on);
    e
}

/// An engine with xNVSE's table and the stand-ins, the plugin not installed yet.
pub fn engine_bare() -> Engine {
    WORLD.with(|w| *w.borrow_mut() = World::default());
    crate::SAVED.with(|s| s.take());
    crate::seam::CONDITIONS.with(|c| *c.borrow_mut() = Default::default());
    crate::seam::COMPILED.with(|c| c.borrow_mut().clear());
    let mut e = Engine::new();
    e.map(0x0118_e000, 0x9000);
    e.map(0x011c_3000, 0x1000);
    e.map(0x011d_e000, 0x1000);
    e.map(0x0300_0000, 0x40000);
    // The exe's group, move type and hand type names (`files::group_of`).
    e.map(0x0119_7000, 0x3000);
    let mut text = 0x0119_9000;
    for (i, name) in GROUP_NAMES.iter().enumerate() {
        e.mem.write(text, name.as_bytes());
        e.mem.set_u8(text + name.len() as u32, 0);
        e.mem.set_u32(0x0119_77d8 + 0x24 * i as u32, text);
        text += 0x20;
    }
    for (at, name) in [(0x0119_7798, "Sneak"), (0x0119_77a8, "1HP")] {
        e.mem.write(text, name.as_bytes());
        e.mem.set_u8(text + name.len() as u32, 0);
        e.mem.set_u32(at, text);
        text += 0x20;
    }
    // `GetMoveHandAndPowerArmorTypeFromAnimName`: the hand type 3 for a path naming `1hp`.
    e.register(0x005f_38d0, |e, a| {
        let path = e.mem.cstr(a[0]).to_ascii_lowercase();
        let hand = u32::from(path.windows(3).any(|w| w == b"1hp")) * 3;
        e.mem.set_u32(a[2], hand);
        Ret::default()
    });
    // The game's random numbers: the queued ones, else 0.
    e.register(0x00aa_5230, |_, a| {
        let n = WORLD.with(|w| {
            let mut w = w.borrow_mut();
            if w.random.is_empty() {
                0
            } else {
                w.random.remove(0)
            }
        });
        assert!(n < a[1], "a random number below {}", a[1]);
        Ret {
            eax: n,
            ..Ret::default()
        }
    });
    // No override folder: `FindFirstFileA` finds nothing.
    e.register(0x00fd_f070, |_, _| Ret {
        eax: 0xffff_ffff,
        ..Ret::default()
    });
    // No `kNVSE.ini`: `CreateFileA` opens nothing, the settings keep their defaults.
    e.register(0x00fd_f088, |_, _| Ret {
        eax: 0xffff_ffff,
        ..Ret::default()
    });
    // The animation's map of groups finds nothing (no idle plays).
    e.register(0x0049_c390, |_, _| Ret::default());
    e.set_global(0x011c_3b3c, LOADER);
    e.register(0x0044_71c0, |e, a| {
        let name = e.mem.cstr(a[1]).to_ascii_lowercase();
        let kf = WORLD.with(|w| {
            w.borrow()
                .files
                .iter()
                .find(|(n, _)| *n == name)
                .map_or(0, |(_, kf)| *kf)
        });
        if kf != 0 {
            let refs = e.mem.u32(kf + KF_REFS);
            e.mem.set_u32(kf + KF_REFS, refs + 1);
        }
        Ret {
            eax: kf,
            ..Ret::default()
        }
    });
    e.register(crate::KF_MODEL_ADD_REF, |e, a| {
        let refs = e.mem.u32(a[0] + KF_REFS);
        e.mem.set_u32(a[0] + KF_REFS, refs + 1);
        Ret::default()
    });
    e.register(crate::KF_MODEL_RELEASE, |e, a| {
        let refs = e.mem.u32(a[0] + KF_REFS);
        assert!(refs > 0, "{:08x} released more often than referenced", a[0]);
        e.mem.set_u32(a[0] + KF_REFS, refs - 1);
        Ret::default()
    });
    e.register(crate::seam::KF_MODEL_SEQUENCE, |e, a| Ret {
        eax: e.mem.u32(a[0] + 4),
        ..Ret::default()
    });
    e.register(crate::seam::KF_MODEL_ANIM_GROUP, |e, a| Ret {
        eax: e.mem.u32(a[0] + 8),
        ..Ret::default()
    });
    e.register(0x0047_d3b0, |e, a| Ret {
        eax: u32::from(e.mem.u16(a[0])),
        ..Ret::default()
    });
    e.register(crate::seam::NI_OPERATOR_NEW, |_, _| {
        let block = WORLD.with(|w| {
            let mut w = w.borrow_mut();
            w.next_block += 1;
            0x0303_0000 + 0x80 * w.next_block
        });
        Ret {
            eax: block,
            ..Ret::default()
        }
    });
    e.register(crate::seam::ANIM_GROUP_SEQUENCE_CONSTRUCT, |_, a| {
        WORLD.with(|w| w.borrow_mut().built.push([a[0], a[1], a[2]]));
        Ret {
            eax: a[0],
            ..Ret::default()
        }
    });
    e.register(crate::seam::MANAGER_ADD_SEQUENCE, |e, a| {
        let refuse = WORLD.with(|w| {
            let mut w = w.borrow_mut();
            w.added.push([a[0], a[1], a[2], a[3]]);
            w.refuse_add
        });
        // The manager owns a sequence it adds (`m_pkOwner`).
        if !refuse {
            e.mem.set_u32(a[1] + 0x40, a[0]);
        }
        Ret {
            eax: u32::from(!refuse),
            ..Ret::default()
        }
    });
    e.register(0x00af_e420, build_file_list);
    // `Animation::StartGroup`: asks the seam, then plays its answer, else the game's own sequence
    // ([`GAME_SEQUENCE`]), in the slot (a slot word past 7, such as -1, is the slot of the group's
    // type, here [`TYPE_SLOT`]).
    e.register(0x0049_48c0, |e, a| {
        WORLD.with(|w| w.borrow_mut().started.push([a[0], a[1], a[2]]));
        let sequence = play(e, a[0], a[1] as u16, a[2]);
        Ret {
            eax: sequence,
            ..Ret::default()
        }
    });
    e.register(0x0040_1030, |_, a| {
        WORLD.with(|w| w.borrow_mut().freed.push(a[0]));
        Ret::default()
    });
    // Takes the head off: the next node's words move up, or the list is emptied.
    e.register(0x0063_f7b0, |e, a| {
        let next = e.mem.u32(a[0] + 4);
        let (item, after) = if next == 0 {
            (0, 0)
        } else {
            (e.mem.u32(next), e.mem.u32(next + 4))
        };
        e.mem.set_u32(a[0], item);
        e.mem.set_u32(a[0] + 4, after);
        Ret::default()
    });
    e.register(0x0047_02f0, |_, a| {
        WORLD.with(|w| w.borrow_mut().deleted.push(a[0]));
        Ret::default()
    });
    nvse::table::install(&mut e);
    e
}

/// [`engine_as`] answering "installed".
pub fn engine() -> Engine {
    engine_as(true)
}

/// A `.kf` file at `path` the loader finds: its model, with a sequence and a group of id `group`.
/// `n` keeps the objects of several files apart.
pub fn kf_file(e: &mut Engine, n: u32, path: &str, group: u16) -> u32 {
    let kf = MODELS + 0x100 * n;
    let group_object = kf + 0x40;
    e.mem.set_u32(kf + 4, kf + 0x80);
    e.mem.set_u32(kf + 8, group_object);
    e.mem.set_u32(kf + KF_REFS, 0);
    e.mem.set_u16(group_object, group);
    WORLD.with(|w| {
        w.borrow_mut()
            .files
            .push((path.as_bytes().to_ascii_lowercase(), kf))
    });
    kf
}

/// The manual references on `kf`.
pub fn refs(e: &Engine, kf: u32) -> u32 {
    e.mem.u32(kf + KF_REFS)
}

/// Calls `opcode` through its record with `this_obj` and `args`: the handler's answer (`al`) and
/// the result double (it starts at 0, as the seams zero it).
pub fn call(e: &mut Engine, opcode: u32, this_obj: u32, args: &[Vec<u8>]) -> (u32, f64) {
    e.mem.set_u16(DATA, opcode as u16);
    let bytes: Vec<u8> = args.concat();
    e.mem.set_u16(DATA + 2, bytes.len() as u16 + 2);
    e.mem.set_u16(DATA + 4, args.len() as u16);
    for (i, b) in bytes.iter().enumerate() {
        e.mem.set_u8(DATA + 6 + i as u32, *b);
    }
    e.mem.set_u32(OFFSET, 4);
    e.mem.set_f64(RESULT, 0.0);
    let record = nvse::table::record_of(e, opcode);
    assert_ne!(record, 0, "{opcode:04x}");
    let params = e.mem.u32(record + 0x14);
    let execute = e.mem.u32(record + 0x18);
    let ok = e
        .call(
            execute,
            &[params, DATA, this_obj, 0, SCRIPT, LIST, RESULT, OFFSET],
        )
        .eax;
    (ok & 0xff, e.mem.f64(RESULT))
}

/// Compiled arguments: an immediate integer (`n`), a string (its length and bytes), a reference
/// of the script's list (`r` and its index).
pub fn n(v: i32) -> Vec<u8> {
    let mut b = vec![b'n'];
    b.extend_from_slice(&v.to_le_bytes());
    b
}
pub fn s(text: &str) -> Vec<u8> {
    let mut b = (text.len() as u16).to_le_bytes().to_vec();
    b.extend_from_slice(text.as_bytes());
    b
}
pub fn r(index: u16) -> Vec<u8> {
    let mut b = vec![b'r'];
    b.extend_from_slice(&index.to_le_bytes());
    b
}

/// Makes `form` reference `index` (from 1) of the script's reference list.
pub fn set_script_ref(e: &mut Engine, index: u16, form: u32) {
    let i = u32::from(index);
    let ref_var = 0x0300_a000 + i * 0x10;
    e.mem.set_u32(ref_var + 8, form);
    e.mem.set_u32(ref_var + 0xc, 0);
    let mut node = SCRIPT + 0x44;
    for at in 1..i {
        let next = e.mem.u32(node + 4);
        node = if next == 0 {
            let made = 0x0300_b000 + (at + 1) * 8;
            e.mem.set_u32(node + 4, made);
            made
        } else {
            next
        };
    }
    e.mem.set_u32(node, ref_var);
}

/// The slot of every group's type in the stand-in (where a start with -1 plays).
pub const TYPE_SLOT: u32 = 2;

/// The sequence the game's own path starts (the stand-in's sequence map).
pub const GAME_SEQUENCE: u32 = 0x0303_f000;

/// A group started with `slot_word` as `Animation::StartGroup` starts it: the seam's answer, else
/// [`GAME_SEQUENCE`], put in the slot with the group (`+0x4c`, `+0xe0`).
pub fn play(e: &mut Engine, animation: u32, group: u16, slot_word: u32) -> u32 {
    let sequence = e
        .site(0x0049_48c0, &[animation, u32::from(group), slot_word])
        .unwrap_or(GAME_SEQUENCE);
    let slot = if slot_word < 8 { slot_word } else { TYPE_SLOT };
    e.mem.set_u16(animation + 0x4c + 2 * slot, group);
    e.mem.set_u32(animation + 0xe0 + 4 * slot, sequence);
    sequence
}

/// The sequence playing in `animation`'s `slot`.
pub fn playing(e: &Engine, animation: u32, slot: u32) -> u32 {
    e.mem.u32(animation + 0xe0 + 4 * slot)
}

/// The `StartGroup` calls so far, taken.
pub fn started() -> Vec<[u32; 3]> {
    WORLD.with(|w| std::mem::take(&mut w.borrow_mut().started))
}

/// An actor whose process answers one Animation with a controller manager on a node, sequences
/// made by hand and found by name, and stand-ins for what the play and blend commands call: each
/// call recorded ([`rig::calls`]), the sequence states changed as the game's calls change them.
pub mod rig {
    use super::*;

    pub const R: u32 = 0x0310_0000;
    pub const ACTOR: u32 = R;
    pub const ACTOR_ID: u32 = 0x0001_2345;
    const ACTOR_VTABLE: u32 = R + 0x400;
    pub const PROCESS: u32 = R + 0x800;
    const PROCESS_VTABLE: u32 = R + 0x1000;
    pub const ANIMATION: u32 = R + 0x2000;
    pub const MANAGER: u32 = R + 0x2200;
    const ACTIVE: u32 = R + 0x2300;
    pub const NODE: u32 = R + 0x2400;
    pub const SEQ_VTABLE: u32 = R + 0x2800;
    /// The groups' vtable: the deleting destructor records [`GROUP_DELETED`].
    const GROUP_VTABLE: u32 = R + 0x2c00;
    pub const GROUP_DELETED: u32 = R + 0x2c80;
    const POOL: u32 = R + 0x3000;
    const HEAP: u32 = R + 0x8000;
    const SEQS: u32 = R + 0x10000;
    /// Where the stand-ins' own functions are.
    const FN: u32 = R + 0x1f000;

    thread_local! {
        static POOLED: RefCell<Vec<Vec<u8>>> = const { RefCell::new(Vec::new()) };
        static NEXT: RefCell<u32> = const { RefCell::new(HEAP) };
        static CALLS: RefCell<Vec<(u32, Vec<u32>)>> = const { RefCell::new(Vec::new()) };
        static NAMED: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
        pub static QUEUE_3D: RefCell<bool> = const { RefCell::new(false) };
        pub static DEAD: RefCell<bool> = const { RefCell::new(false) };
    }

    fn record(at: u32, a: &[u32], n: usize) {
        CALLS.with(|c| c.borrow_mut().push((at, a[..n].to_vec())));
    }

    /// The calls of the game functions recorded so far, taken: (address, arguments).
    pub fn calls() -> Vec<(u32, Vec<u32>)> {
        CALLS.with(|c| std::mem::take(&mut *c.borrow_mut()))
    }

    /// The recorded calls of one function.
    pub fn calls_of(all: &[(u32, Vec<u32>)], at: u32) -> Vec<Vec<u32>> {
        all.iter()
            .filter(|(f, _)| *f == at)
            .map(|(_, a)| a.clone())
            .collect()
    }

    /// The handle of a pooled string.
    pub fn pooled(e: &mut Engine, text: &[u8]) -> u32 {
        let at = POOLED.with(|p| {
            let mut p = p.borrow_mut();
            let i = p.iter().position(|t| t == text).unwrap_or_else(|| {
                p.push(text.to_vec());
                p.len() - 1
            });
            POOL + 0x80 * i as u32
        });
        e.mem.write(at, text);
        e.mem.set_u8(at + text.len() as u32, 0);
        at
    }

    fn set_state(e: &mut Engine, seq: u32, state: u32) {
        e.mem.set_u32(seq + 0x44, state);
        if state != 0 {
            activate_in_set(e, seq);
        }
    }

    fn activate_in_set(e: &mut Engine, seq: u32) {
        let count = e.mem.u32(MANAGER + 0x4c);
        if (0..count).any(|i| e.mem.u32(ACTIVE + 4 * i) == seq) {
            return;
        }
        e.mem.set_u32(ACTIVE + 4 * count, seq);
        e.mem.set_u32(MANAGER + 0x4c, count + 1);
    }

    fn eased(bits: u32, positive: u32, zero: u32) -> u32 {
        if f32::from_bits(bits) > 0.0 {
            positive
        } else {
            zero
        }
    }

    /// A sequence of the manager named `name`, with an empty key list and, when `group` is given,
    /// a group of that id whose `blend`, `blendIn` and `blendOut` are `blends`.
    pub fn sequence(e: &mut Engine, n: u32, name: &str, group: Option<(u16, [u8; 3])>) -> u32 {
        let seq = SEQS + 0x200 * n;
        for i in (0..0x200).step_by(4) {
            e.mem.set_u32(seq + i, 0);
        }
        e.mem.set_u32(seq, SEQ_VTABLE);
        let handle = pooled(e, name.as_bytes());
        e.mem.set_u32(seq + 0x8, handle);
        e.mem.set_f32(seq + 0x1c, 1.0);
        e.mem.set_u32(seq + 0x20, seq + 0x100);
        e.mem.set_u32(seq + 0x40, MANAGER);
        e.mem.set_f32(seq + 0x4c, -f32::MAX);
        e.mem.set_f32(seq + 0x50, 0.0);
        if let Some((id, [blend, blend_in, blend_out])) = group {
            let g = seq + 0x140;
            e.mem.set_u32(g, GROUP_VTABLE);
            e.mem.set_u32(g + 4, 1);
            e.mem.set_u16(g + 0x10, id);
            e.mem.set_u8(g + 0x29, blend);
            e.mem.set_u8(g + 0x2a, blend_in);
            e.mem.set_u8(g + 0x2b, blend_out);
            e.mem.set_u32(seq + 0x74, g);
        }
        NAMED.with(|v| v.borrow_mut().push(seq));
        seq
    }

    fn f(e: &mut Engine, n: u32, handler: AbiFn) -> u32 {
        let at = FN + 0x10 * n;
        e.register(at, handler);
        at
    }

    /// The rig, on [`engine`].
    pub fn engine() -> Engine {
        POOLED.with(|p| p.borrow_mut().clear());
        NEXT.with(|n| *n.borrow_mut() = HEAP);
        CALLS.with(|c| c.borrow_mut().clear());
        NAMED.with(|v| v.borrow_mut().clear());
        QUEUE_3D.with(|q| *q.borrow_mut() = false);
        DEAD.with(|d| *d.borrow_mut() = false);
        crate::extra::calls();
        let mut e = super::engine();
        e.map(R, 0x20000);
        e.map(0x011c_5000, 0x1000);
        // fAnimationDefaultBlend 0.25 s, fAnimationMult 1 (a setting's value at `+4`).
        e.mem.set_f32(0x011c_56fc + 4, 0.25);
        e.mem.set_f32(0x011c_5724 + 4, 1.0);
        e.register(crate::play::SETTING_VALUE, |_, a| (a[0] + 4).into_ret());
        e.mem.set_u8(ACTOR + 4, 0x3b);
        e.mem.set_u32(ACTOR + 0xc, ACTOR_ID);
        e.mem.set_u32(ACTOR, ACTOR_VTABLE);
        e.mem.set_u32(ACTOR + 0x68, PROCESS);
        e.mem.set_u32(PROCESS, PROCESS_VTABLE);
        let get_anim = f(&mut e, 0, |_, _| ANIMATION.into_ret());
        e.mem.set_u32(PROCESS_VTABLE + 0x1b8, get_anim);
        e.mem.set_u32(ACTOR_VTABLE + 0x1e4, get_anim);
        let get_3d = f(&mut e, 1, |_, _| NODE.into_ret());
        e.mem.set_u32(ACTOR_VTABLE + 0x1d0, get_3d);
        let dead = f(&mut e, 2, |_, _| {
            u32::from(DEAD.with(|d| *d.borrow())).into_ret()
        });
        e.mem.set_u32(ACTOR_VTABLE + 0x22c, dead);
        let queue_idle = f(&mut e, 3, |_, a| {
            record(crate::play::PROCESS_SET_QUEUED_IDLE_FORM, a, 2);
            Ret::default()
        });
        e.mem.set_u32(
            PROCESS_VTABLE + crate::play::PROCESS_SET_QUEUED_IDLE_FORM,
            queue_idle,
        );
        let deactivate = f(&mut e, 4, |e, a| {
            record(crate::extra::SEQUENCE_DEACTIVATE, a, 3);
            set_state(e, a[0], eased(a[1], 3, 0));
            1u32.into_ret()
        });
        e.mem
            .set_u32(SEQ_VTABLE + crate::extra::SEQUENCE_DEACTIVATE, deactivate);
        let delete_group = f(&mut e, 5, |_, a| {
            record(GROUP_DELETED, a, 2);
            Ret::default()
        });
        e.mem.set_u32(GROUP_VTABLE, delete_group);
        e.mem.set_u32(ANIMATION + 4, ACTOR);
        e.mem.set_u32(ANIMATION + 0xd8, MANAGER);
        e.mem.set_f32(ANIMATION + 0xd0, 10.0);
        e.mem.set_u32(MANAGER + 0x2c, NODE);
        e.mem.set_u32(MANAGER + 0x44, ACTIVE);
        e.register(crate::playing::FIXED_STRING_CONSTRUCT, |e, a| {
            let text = e.mem.cstr(a[1]).to_vec();
            let at = pooled(e, &text);
            e.mem.set_u32(a[0], at);
            a[0].into_ret()
        });
        e.register(crate::playing::FIXED_STRING_DESTRUCT, |_, _| Ret::default());
        e.register(crate::playing::MANAGER_SEQUENCE_BY_NAME, |e, a| {
            let name = e.mem.cstr(e.mem.u32(a[1])).to_vec();
            NAMED
                .with(|v| {
                    v.borrow().iter().copied().find(|&s| {
                        e.mem.u32(s + 0x40) == a[0] && e.mem.cstr(e.mem.u32(s + 8)) == name
                    })
                })
                .unwrap_or(0)
                .into_ret()
        });
        e.register(crate::text_keys::HEAP_ALLOCATE, |_, a| {
            NEXT.with(|n| {
                let block = *n.borrow();
                *n.borrow_mut() += (a[1] + 15) & !15;
                block
            })
            .into_ret()
        });
        e.register(crate::text_keys::HEAP_FREE, |_, a| {
            record(crate::text_keys::HEAP_FREE, a, 2);
            Ret::default()
        });
        e.register(crate::queue::SHOULD_QUEUE_3D_TASK, |_, _| {
            u32::from(QUEUE_3D.with(|q| *q.borrow())).into_ret()
        });
        e.register(crate::queue::LOOKUP_FORM_BY_ID, |_, a| {
            (if a[0] == ACTOR_ID { ACTOR } else { 0 }).into_ret()
        });
        e.register(0x0070_2360, |_, _| 0u32.into_ret());
        e.register(crate::play::SEQUENCE_ACTIVATE, |e, a| {
            record(crate::play::SEQUENCE_ACTIVATE, a, 7);
            set_state(e, a[0], eased(a[4], 2, 1));
            1u32.into_ret()
        });
        e.register(crate::sequences::ACTIVATE_SEQUENCE, |e, a| {
            record(crate::sequences::ACTIVATE_SEQUENCE, a, 7);
            set_state(e, a[1], eased(a[5], 2, 1));
            1u32.into_ret()
        });
        e.register(crate::play::DEACTIVATE_SEQUENCE, |e, a| {
            record(crate::play::DEACTIVATE_SEQUENCE, a, 3);
            set_state(e, a[1], eased(a[2], 3, 0));
            1u32.into_ret()
        });
        e.register(crate::play::CROSS_FADE, |e, a| {
            record(crate::play::CROSS_FADE, a, 8);
            set_state(e, a[1], 3);
            set_state(e, a[2], 2);
            1u32.into_ret()
        });
        e.register(crate::play::BLEND_FROM_POSE, |e, a| {
            record(crate::play::BLEND_FROM_POSE, a, 6);
            set_state(e, a[1], 5);
            1u32.into_ret()
        });
        e.register(crate::play::START_BLEND, |e, a| {
            record(crate::play::START_BLEND, a, 8);
            set_state(e, a[0], 4);
            set_state(e, a[1], 5);
            1u32.into_ret()
        });
        e.register(crate::play::PLAY_IDLE, |_, a| {
            record(crate::play::PLAY_IDLE, a, 5);
            Ret::default()
        });
        e.register(crate::play::GET_ACTOR_ANIM_GROUP_ID, |_, a| {
            record(crate::play::GET_ACTOR_ANIM_GROUP_ID, a, 5);
            // The actor's full group: the base group with hand type 3.
            (if a[1] < 0xff { 0x300 | a[1] } else { 0xff }).into_ret()
        });
        e.register(crate::play::PLAY_ANIM_GROUP, |_, a| {
            record(crate::play::PLAY_ANIM_GROUP, a, 5);
            (SEQS + 0x1f00).into_ret()
        });
        e
    }

    /// The f32 an argument word carries.
    pub fn fl(word: u32) -> f32 {
        f32::from_bits(word)
    }

    /// The command run on [`ACTOR`].
    pub fn run(e: &mut Engine, opcode: u32, args: &[Vec<u8>]) -> f64 {
        let (ok, result) = call(e, opcode, ACTOR, args);
        assert_eq!(ok, 1, "handled");
        result
    }

    /// A float argument.
    pub fn fa(v: f64) -> Vec<u8> {
        let mut b = vec![b'z'];
        b.extend_from_slice(&v.to_le_bytes());
        b
    }
}

fn append(e: &mut Engine, head: u32, node: u32, embedded: bool) {
    let mut at = if embedded {
        if e.mem.u32(head) == 0 {
            e.mem.set_u32(head, e.mem.u32(node));
            return;
        }
        head
    } else {
        let first = e.mem.u32(head);
        if first == 0 {
            e.mem.set_u32(head, node);
            return;
        }
        first
    };
    while e.mem.u32(at + 4) != 0 {
        at = e.mem.u32(at + 4);
    }
    e.mem.set_u32(at + 4, node);
}

/// Adds local `id` named `name` to the script's variable list and the event list, holding
/// `value`.
pub fn add_local(e: &mut Engine, id: u16, name: &str, value: f64) {
    let id32 = u32::from(id);
    let local = 0x0300_6000 + id32 * 0x20;
    e.mem.set_u32(local, id32);
    e.mem.set_f64(local + 8, value);
    let node = 0x0300_4000 + id32 * 0x10;
    e.mem.set_u32(node, local);
    e.mem.set_u32(node + 4, 0);
    append(e, LIST + 0xc, node, false);
    let info = 0x0300_8000 + id32 * 0x40;
    e.mem.set_u32(info, id32);
    e.mem.set_u32(info + 0x18, info + 0x20);
    for (i, b) in name.bytes().enumerate() {
        e.mem.set_u8(info + 0x20 + i as u32, b);
    }
    e.mem.set_u8(info + 0x20 + name.len() as u32, 0);
    let var_node = 0x0300_c000 + id32 * 8;
    e.mem.set_u32(var_node, info);
    e.mem.set_u32(var_node + 4, 0);
    append(e, SCRIPT + 0x4c, var_node, true);
}

/// Runs an expression-format command on `this_obj`: each argument is the bytes of one
/// expression.
pub fn call_expr(e: &mut Engine, opcode: u32, this_obj: u32, exprs: &[Vec<u8>]) -> (u32, f64) {
    let mut bytes = vec![exprs.len() as u8];
    for x in exprs {
        bytes.extend_from_slice(&(x.len() as u16 + 2).to_le_bytes());
        bytes.extend_from_slice(x);
    }
    e.mem.set_u16(DATA, opcode as u16);
    e.mem.set_u16(DATA + 2, bytes.len() as u16);
    e.mem.write(DATA + 4, &bytes);
    e.mem.set_u32(OFFSET, 4);
    e.mem.set_f64(RESULT, 0.0);
    let record = nvse::table::record_of(e, opcode);
    assert_ne!(record, 0, "{opcode:04x}");
    let params = e.mem.u32(record + 0x14);
    let execute = e.mem.u32(record + 0x18);
    let ok = e
        .call(
            execute,
            &[params, DATA, this_obj, 0, SCRIPT, LIST, RESULT, OFFSET],
        )
        .eax;
    (ok & 0xff, e.mem.f64(RESULT))
}

/// Expressions: a string literal, an array local.
pub fn string_expr(text: &str) -> Vec<u8> {
    let mut b = vec![b'S'];
    b.extend_from_slice(&(text.len() as u16).to_le_bytes());
    b.extend_from_slice(text.as_bytes());
    b
}
pub fn array_expr(local: u16) -> Vec<u8> {
    let mut b = vec![b'V', 3, 0, 0];
    b.extend_from_slice(&local.to_le_bytes());
    b
}
