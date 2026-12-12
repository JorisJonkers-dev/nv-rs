//! A budget for the video memory this layer asks the driver for.
//!
//! A game that creates textures and render targets without end (or one of an absurd size) used
//! to run the card out of memory: the amdgpu driver then failed every submission of the whole
//! session, the compositor included. The layer counts the bytes of every texture and buffer it
//! makes (released when the object is dropped), refuses what goes past the budget or past a
//! sane size with one structured `stop:` line, and the game goes on without that object, as it
//! does when a card cannot make it.
//!
//! The budget is `NV_GPU_BUDGET_MB` (0 switches it off), else 80 % of the first DRM card's VRAM
//! (Linux, `mem_info_vram_total`) up to 8 GiB, else none; a texture side over [`MAX_SIDE`] is always refused.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};

/// The device's budget ([`Budget::from_environment`]), for [`layer_memory`]: the last one made.
static DEVICE_BUDGET: Mutex<Weak<Budget>> = Mutex::new(Weak::new());

/// The video memory the layer's device has made and may make: `(limit, live)` in bytes (`limit` 0:
/// no budget), or `None` while no device has one. Read by the platform's
/// `IDirect3DDevice9::GetAvailableTextureMem` (docs/fork/MIP-STREAMING.md).
pub fn layer_memory() -> Option<(u64, u64)> {
    let b = DEVICE_BUDGET.lock().ok()?.upgrade()?;
    Some((b.limit, b.live()))
}

/// The largest side of a texture the layer makes: Direct3D 9 hardware stops at 16384.
pub(crate) const MAX_SIDE: u32 = 16384;

/// The share of the card's video memory the layer may use when nothing says otherwise, in percent.
const DEFAULT_SHARE: u64 = 80;

/// The most the layer may use when nothing says otherwise, whatever the card: a 142-plugin load order at 2560x1440
/// makes about 2.1 GB of textures and buffers at most (nv-rs#899), so a large card keeps the rest for the desktop
/// and other programs.
const DEFAULT_MAX: u64 = 8 << 30;

/// Why an allocation was refused.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// A side past [`MAX_SIDE`] (or the device's own limit).
    Size,
    /// The live bytes would go past the budget.
    Budget,
}

/// What an object charged to the budget is, for the memory timeline's breakdown (`NV_MEMLOG`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// A texture the game samples, block-compressed (DXT kept as BC on the card).
    Compressed,
    /// A texture the game samples, not block-compressed.
    Plain,
    /// A colour render target of one sample (also a sampled copy of one, a resolve's scratch).
    Target,
    /// A multisampled colour target.
    Multisampled,
    /// A depth or stencil surface.
    Depth,
    /// A vertex buffer of the game's.
    Vertex,
    /// An index buffer of the game's.
    Index,
    /// The layer's own (the sun shadows' lists of a caster's pieces).
    Own,
}

impl Kind {
    pub(crate) const ALL: [Kind; 8] = [
        Kind::Compressed,
        Kind::Plain,
        Kind::Target,
        Kind::Multisampled,
        Kind::Depth,
        Kind::Vertex,
        Kind::Index,
        Kind::Own,
    ];

    /// The kind of a texture of this format that is (`target`) or is not drawn into.
    pub(crate) fn of_texture(block: bool, depth: bool, target: bool, samples: u32) -> Kind {
        if depth {
            Kind::Depth
        } else if samples > 1 {
            Kind::Multisampled
        } else if target {
            Kind::Target
        } else if block {
            Kind::Compressed
        } else {
            Kind::Plain
        }
    }

    fn index(self) -> usize {
        self as usize
    }
}

/// The largest side of each texture size class (nv-rs#699: video memory by size class before any
/// streaming, docs/fork/MIP-STREAMING.md); a texture past the last is in a class of its own.
pub(crate) const SIZE_CLASSES: [u32; 5] = [512, 1024, 2048, 4096, u32::MAX];

/// The size class of a texture `width` by `height` (an index into [`SIZE_CLASSES`]).
fn size_class(width: u32, height: u32) -> usize {
    let side = width.max(height);
    SIZE_CLASSES
        .iter()
        .position(|&most| side <= most)
        .unwrap_or(SIZE_CLASSES.len() - 1)
}

impl Kind {
    /// For a texture: whether the game draws into it (a target, a multisampled target, a depth
    /// surface: the default pool) rather than samples it only. `None` for a buffer.
    fn drawn_into(self) -> Option<bool> {
        match self {
            Kind::Compressed | Kind::Plain => Some(false),
            Kind::Target | Kind::Multisampled | Kind::Depth => Some(true),
            Kind::Vertex | Kind::Index | Kind::Own => None,
        }
    }
}

/// The live bytes and the limit; shared by the device and every [`Charge`].
pub(crate) struct Budget {
    limit: u64,
    live: AtomicU64,
    peak: AtomicU64,
    refused: AtomicU64,
    objects: AtomicU64,
    /// Live bytes and objects of each [`Kind`].
    kind_bytes: [AtomicU64; 8],
    kind_objects: [AtomicU64; 8],
    /// Live texture bytes and objects by [`Kind::drawn_into`] then size class (nv-rs#699).
    class_bytes: [[AtomicU64; 5]; 2],
    class_objects: [[AtomicU64; 5]; 2],
    /// The use stamps of the live sampled-only textures (nv-rs#699, time since last use); dead
    /// ones are dropped by [`Budget::ages_report`] and when the list doubles.
    stamps: Mutex<Vec<Weak<Stamp>>>,
    stamps_kept: AtomicU64,
}

/// When a sampled-only texture was last bound (nv-rs#699): the present it was bound in, counted
/// from 1 (0 never), with its size class and bytes. Measurement only; nothing reads it to decide.
pub(crate) struct Stamp {
    class: usize,
    bytes: u64,
    last: AtomicU64,
}

/// The ages [`Budget::ages_report`] puts a texture in, in presents since its last bind (60 a second
/// at 60 frames a second): bound in the last 60, 600, 3,600, longer ago, never.
pub(crate) const AGES: [u64; 3] = [60, 600, 3600];

/// The bytes of one object, given back to the budget when it is dropped.
pub(crate) struct Charge {
    budget: Arc<Budget>,
    bytes: u64,
    kind: Kind,
    /// The texture's (drawn into, size class); `None` for a buffer.
    class: Option<(usize, usize)>,
    /// A sampled-only texture's use stamp.
    stamp: Option<Arc<Stamp>>,
}

impl Charge {
    /// The bytes charged.
    pub(crate) fn bytes(&self) -> u64 {
        self.bytes
    }

    /// Notes that the texture was bound in present `present` (the bind path, nv-rs#699).
    pub(crate) fn mark_used(&self, present: u64) {
        if let Some(s) = &self.stamp {
            s.last.store(present, Ordering::Relaxed);
        }
    }
}

impl Drop for Charge {
    fn drop(&mut self) {
        self.budget.live.fetch_sub(self.bytes, Ordering::Relaxed);
        self.budget.objects.fetch_sub(1, Ordering::Relaxed);
        let k = self.kind.index();
        self.budget.kind_bytes[k].fetch_sub(self.bytes, Ordering::Relaxed);
        self.budget.kind_objects[k].fetch_sub(1, Ordering::Relaxed);
        if let Some((d, c)) = self.class {
            self.budget.class_bytes[d][c].fetch_sub(self.bytes, Ordering::Relaxed);
            self.budget.class_objects[d][c].fetch_sub(1, Ordering::Relaxed);
        }
    }
}

/// The bytes of a texture: `levels` mip levels of `layers` layers, `samples` per pixel;
/// `bytes` is per pixel, or per 4x4 block when `block`.
pub(crate) fn texture_bytes(
    width: u32,
    height: u32,
    levels: u32,
    layers: u32,
    samples: u32,
    bytes: u32,
    block: bool,
) -> u64 {
    let mut total = 0u64;
    for level in 0..levels.max(1) {
        let w = u64::from((width >> level).max(1));
        let h = u64::from((height >> level).max(1));
        let cells = if block {
            w.div_ceil(4) * h.div_ceil(4)
        } else {
            w * h
        };
        total += cells * u64::from(bytes);
    }
    total * u64::from(layers.max(1)) * u64::from(samples.max(1))
}

/// The limit for a card with `vram_total` bytes and `NV_GPU_BUDGET_MB`'s value, 0 for none.
pub(crate) fn limit_for(env_mb: Option<&str>, vram_total: Option<u64>) -> u64 {
    if let Some(mb) = env_mb.and_then(|v| v.trim().parse::<u64>().ok()) {
        return mb.saturating_mul(1 << 20);
    }
    vram_total.map_or(0, |v| (v / 100 * DEFAULT_SHARE).min(DEFAULT_MAX))
}

fn sysfs_vram_total() -> Option<u64> {
    #[cfg(target_os = "linux")]
    {
        for n in 0..8 {
            let p = format!("/sys/class/drm/card{n}/device/mem_info_vram_total");
            if let Some(v) = std::fs::read_to_string(p)
                .ok()
                .and_then(|s| s.trim().parse::<u64>().ok())
            {
                if v > 0 {
                    return Some(v);
                }
            }
        }
    }
    None
}

impl Budget {
    pub(crate) fn new(limit: u64) -> Arc<Self> {
        Arc::new(Self {
            limit,
            live: AtomicU64::new(0),
            peak: AtomicU64::new(0),
            refused: AtomicU64::new(0),
            objects: AtomicU64::new(0),
            kind_bytes: Default::default(),
            kind_objects: Default::default(),
            class_bytes: Default::default(),
            class_objects: Default::default(),
            stamps: Mutex::new(Vec::new()),
            stamps_kept: AtomicU64::new(1024),
        })
    }

    /// The budget this machine and environment ask for.
    pub(crate) fn from_environment() -> Arc<Self> {
        let env = std::env::var("NV_GPU_BUDGET_MB").ok();
        let budget = Self::new(limit_for(env.as_deref(), sysfs_vram_total()));
        if let Ok(mut d) = DEVICE_BUDGET.lock() {
            *d = Arc::downgrade(&budget);
        }
        budget
    }

    /// Takes `bytes` for an object of `kind`, `width` by `height`, or says why not.
    pub(crate) fn take(
        self: &Arc<Self>,
        kind: Kind,
        width: u32,
        height: u32,
        bytes: u64,
    ) -> Result<Charge, Refusal> {
        if width > MAX_SIDE || height > MAX_SIDE {
            self.refused.fetch_add(1, Ordering::Relaxed);
            return Err(Refusal::Size);
        }
        let now = self.live.fetch_add(bytes, Ordering::Relaxed) + bytes;
        if self.limit != 0 && now > self.limit {
            self.live.fetch_sub(bytes, Ordering::Relaxed);
            self.refused.fetch_add(1, Ordering::Relaxed);
            return Err(Refusal::Budget);
        }
        self.peak.fetch_max(now, Ordering::Relaxed);
        self.objects.fetch_add(1, Ordering::Relaxed);
        self.kind_bytes[kind.index()].fetch_add(bytes, Ordering::Relaxed);
        self.kind_objects[kind.index()].fetch_add(1, Ordering::Relaxed);
        let class = kind
            .drawn_into()
            .map(|d| (usize::from(d), size_class(width, height)));
        if let Some((d, c)) = class {
            self.class_bytes[d][c].fetch_add(bytes, Ordering::Relaxed);
            self.class_objects[d][c].fetch_add(1, Ordering::Relaxed);
        }
        let stamp = match class {
            Some((0, c)) => {
                let stamp = Arc::new(Stamp {
                    class: c,
                    bytes,
                    last: AtomicU64::new(0),
                });
                let mut list = self.stamps.lock().unwrap_or_else(|p| p.into_inner());
                if list.len() as u64 >= self.stamps_kept.load(Ordering::Relaxed) {
                    list.retain(|w| w.strong_count() > 0);
                    self.stamps_kept
                        .store((list.len() as u64 * 2).max(1024), Ordering::Relaxed);
                }
                list.push(Arc::downgrade(&stamp));
                Some(stamp)
            }
            _ => None,
        };
        Ok(Charge {
            budget: self.clone(),
            bytes,
            kind,
            class,
            stamp,
        })
    }

    /// Counts a refusal made by the caller (a side past the device's own limit).
    pub(crate) fn note_refused(&self) {
        self.refused.fetch_add(1, Ordering::Relaxed);
    }

    pub(crate) fn live(&self) -> u64 {
        self.live.load(Ordering::Relaxed)
    }

    pub(crate) fn refused(&self) -> u64 {
        self.refused.load(Ordering::Relaxed)
    }

    /// The live bytes and objects of `kind`.
    pub(crate) fn of_kind(&self, kind: Kind) -> (u64, u64) {
        (
            self.kind_bytes[kind.index()].load(Ordering::Relaxed),
            self.kind_objects[kind.index()].load(Ordering::Relaxed),
        )
    }

    /// The live bytes and objects of textures the game draws into (`drawn_into`) or samples only,
    /// of size class `class` ([`SIZE_CLASSES`]).
    pub(crate) fn of_class(&self, drawn_into: bool, class: usize) -> (u64, u64) {
        let d = usize::from(drawn_into);
        (
            self.class_bytes[d][class].load(Ordering::Relaxed),
            self.class_objects[d][class].load(Ordering::Relaxed),
        )
    }

    /// One line of the live textures by size class (nv-rs#699): for each class, the sampled-only
    /// textures and those drawn into, their count and megabytes.
    pub(crate) fn classes_report(&self) -> String {
        let mb = |b: u64| b as f64 / 1_048_576.0;
        let parts: Vec<String> = SIZE_CLASSES
            .iter()
            .enumerate()
            .map(|(c, &most)| {
                let name = if most == u32::MAX {
                    format!("over {}", SIZE_CLASSES[c - 1])
                } else {
                    format!("up to {most}")
                };
                let (sb, so) = self.of_class(false, c);
                let (db, dob) = self.of_class(true, c);
                format!(
                    "{name}: {so} sampled {:.1} MB, {dob} drawn into {:.1} MB",
                    mb(sb),
                    mb(db)
                )
            })
            .collect();
        format!("gpu textures by size class: {}", parts.join("; "))
    }

    /// The live sampled-only textures' bytes by size class and by presents since their last bind
    /// at present `now` ([`AGES`], then older, then never bound).
    pub(crate) fn ages(&self, now: u64) -> [[u64; 5]; 5] {
        let mut out = [[0u64; 5]; 5];
        let mut list = self.stamps.lock().unwrap_or_else(|p| p.into_inner());
        list.retain(|w| {
            let Some(s) = w.upgrade() else {
                return false;
            };
            let last = s.last.load(Ordering::Relaxed);
            let age = if last == 0 {
                4
            } else {
                let since = now.saturating_sub(last);
                AGES.iter().position(|&a| since < a).unwrap_or(3)
            };
            out[s.class][age] += s.bytes;
            true
        });
        out
    }

    /// One line of [`Budget::ages`] (nv-rs#699, the third column): for each size class, the
    /// megabytes of sampled-only textures last bound within 60, 600 and 3,600 presents, longer
    /// ago and never.
    pub(crate) fn ages_report(&self, now: u64) -> String {
        let mb = |b: u64| b as f64 / 1_048_576.0;
        let ages = self.ages(now);
        let parts: Vec<String> = SIZE_CLASSES
            .iter()
            .enumerate()
            .map(|(c, &most)| {
                let name = if most == u32::MAX {
                    format!("over {}", SIZE_CLASSES[c - 1])
                } else {
                    format!("up to {most}")
                };
                let a = ages[c];
                format!(
                    "{name}: {:.1}/{:.1}/{:.1}/{:.1} MB, never {:.1} MB",
                    mb(a[0]),
                    mb(a[1]),
                    mb(a[2]),
                    mb(a[3]),
                    mb(a[4])
                )
            })
            .collect();
        format!(
            "gpu sampled textures by size class and presents since last bound (under 60/600/3600/\
             more): {}",
            parts.join("; ")
        )
    }

    /// One report line: live and peak bytes, objects, the limit and the refusals.
    pub(crate) fn report(&self) -> String {
        let mb = |b: u64| b as f64 / 1_048_576.0;
        format!(
            "gpu memory made by the layer: {:.1} MB live in {} objects (peak {:.1} MB), budget {} MB, {} refused",
            mb(self.live()),
            self.objects.load(Ordering::Relaxed),
            mb(self.peak.load(Ordering::Relaxed)),
            self.limit / (1 << 20),
            self.refused()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_of_a_texture_count_levels_layers_and_samples() {
        // 4x4 RGBA8 with 3 levels: 64 + 16 + 4.
        assert_eq!(texture_bytes(4, 4, 3, 1, 1, 4, false), 84);
        assert_eq!(texture_bytes(4, 4, 1, 6, 1, 4, false), 384);
        assert_eq!(texture_bytes(4, 4, 1, 1, 4, 4, false), 256);
        // DXT1: 8 bytes a block, a 1x1 level is one block.
        assert_eq!(texture_bytes(8, 8, 4, 1, 1, 8, true), 32 + 8 + 8 + 8);
    }

    #[test]
    fn the_limit_is_the_variable_then_a_share_of_the_card_then_none() {
        assert_eq!(limit_for(Some("512"), Some(1 << 40)), 512 << 20);
        assert_eq!(limit_for(Some("0"), Some(1 << 40)), 0);
        assert_eq!(limit_for(Some("x"), Some(100)), 80);
        assert_eq!(limit_for(None, Some(1000)), 800);
        // A 24 GiB card: 8 GiB, not 80 %; an 8 GiB card: 80 %.
        assert_eq!(limit_for(None, Some(24 << 30)), 8 << 30);
        assert_eq!(limit_for(None, Some(8 << 30)), (8u64 << 30) / 100 * 80);
        assert_eq!(
            limit_for(Some("12000"), Some(24 << 30)),
            12000 << 20,
            "the variable wins"
        );
        assert_eq!(limit_for(None, None), 0);
    }

    #[test]
    fn an_absurd_side_is_refused_and_nothing_is_charged() {
        let b = Budget::new(0);
        assert_eq!(b.take(Kind::Plain, 65536, 4, 1).err(), Some(Refusal::Size));
        assert_eq!(
            b.take(Kind::Plain, 4, 1 << 30, 1).err(),
            Some(Refusal::Size)
        );
        assert_eq!(b.live(), 0);
        assert_eq!(b.refused(), 2);
    }

    #[test]
    fn bytes_past_the_budget_are_refused_and_dropped_objects_give_theirs_back() {
        let b = Budget::new(1000);
        let a = b.take(Kind::Plain, 8, 8, 600).unwrap();
        assert_eq!(b.take(Kind::Plain, 8, 8, 600).err(), Some(Refusal::Budget));
        assert_eq!(b.live(), 600);
        drop(a);
        assert_eq!(b.live(), 0);
        assert!(b.take(Kind::Plain, 8, 8, 600).is_ok());
        assert!(b.report().contains("1 refused"));
    }

    #[test]
    fn each_kind_counts_its_live_bytes_and_objects() {
        let b = Budget::new(0);
        let bc = b.take(Kind::Compressed, 8, 8, 32).unwrap();
        let bc2 = b.take(Kind::Compressed, 8, 8, 32).unwrap();
        let vb = b.take(Kind::Vertex, 1, 1, 100).unwrap();
        assert_eq!(b.of_kind(Kind::Compressed), (64, 2));
        assert_eq!(b.of_kind(Kind::Vertex), (100, 1));
        assert_eq!(b.of_kind(Kind::Target), (0, 0));
        assert_eq!(bc.bytes(), 32);
        drop(bc);
        drop(vb);
        assert_eq!(b.of_kind(Kind::Compressed), (32, 1));
        assert_eq!(b.of_kind(Kind::Vertex), (0, 0));
        assert_eq!(b.live(), 32);
        drop(bc2);
        assert_eq!(b.live(), 0);
    }

    #[test]
    fn sampled_textures_count_by_size_class_and_give_their_bytes_back() {
        let b = Budget::new(0);
        let small = b.take(Kind::Compressed, 512, 256, 100).unwrap();
        let big = b.take(Kind::Plain, 2048, 1024, 4000).unwrap();
        let huge = b.take(Kind::Compressed, 8192, 8192, 9000).unwrap();
        let target = b.take(Kind::Target, 1920, 1080, 700).unwrap();
        let _buffer = b.take(Kind::Vertex, 1, 1, 50).unwrap();
        assert_eq!(b.of_class(false, 0), (100, 1));
        assert_eq!(b.of_class(false, 2), (4000, 1));
        assert_eq!(b.of_class(false, 4), (9000, 1));
        assert_eq!(b.of_class(true, 2), (700, 1));
        let sum: u64 = (0..SIZE_CLASSES.len())
            .map(|c| b.of_class(false, c).0 + b.of_class(true, c).0)
            .sum();
        assert_eq!(sum, 100 + 4000 + 9000 + 700, "buffers are not textures");
        let line = b.classes_report();
        assert!(line.contains("up to 512: 1 sampled"), "{line}");
        assert!(line.contains("over 4096: 1 sampled"), "{line}");
        drop((small, big, huge, target));
        for c in 0..SIZE_CLASSES.len() {
            assert_eq!(b.of_class(false, c), (0, 0));
            assert_eq!(b.of_class(true, c), (0, 0));
        }
    }

    #[test]
    fn sampled_textures_count_by_presents_since_their_last_bind() {
        let b = Budget::new(0);
        let fresh = b.take(Kind::Compressed, 512, 512, 100).unwrap();
        let old = b.take(Kind::Compressed, 2048, 2048, 4000).unwrap();
        let unbound = b.take(Kind::Plain, 4096, 4096, 9000).unwrap();
        let target = b.take(Kind::Target, 1024, 1024, 700).unwrap();
        fresh.mark_used(5000);
        old.mark_used(100);
        // A target's bind is not counted: only sampled-only textures are measured.
        target.mark_used(5000);
        let ages = b.ages(5010);
        assert_eq!(ages[0], [100, 0, 0, 0, 0]);
        assert_eq!(ages[2], [0, 0, 0, 4000, 0]);
        assert_eq!(ages[3], [0, 0, 0, 0, 9000]);
        assert_eq!(ages[1], [0; 5], "targets are not in the ages");
        old.mark_used(4500);
        assert_eq!(b.ages(5010)[2], [0, 4000, 0, 0, 0]);
        let line = b.ages_report(5010);
        assert!(
            line.starts_with("gpu sampled textures by size class"),
            "{line}"
        );
        drop((fresh, old, unbound, target));
        assert_eq!(b.ages(5010), [[0; 5]; 5]);
        assert!(
            b.stamps.lock().unwrap().is_empty(),
            "dead stamps are dropped"
        );
    }

    #[test]
    fn a_texture_kind_follows_depth_samples_target_then_blocks() {
        assert_eq!(Kind::of_texture(true, false, false, 1), Kind::Compressed);
        assert_eq!(Kind::of_texture(false, false, false, 1), Kind::Plain);
        assert_eq!(Kind::of_texture(false, false, true, 1), Kind::Target);
        assert_eq!(Kind::of_texture(false, false, true, 4), Kind::Multisampled);
        assert_eq!(Kind::of_texture(false, true, false, 4), Kind::Depth);
    }

    #[test]
    fn a_leak_of_render_targets_stops_at_the_budget() {
        // 1920x1080 RGBA8 targets made and kept without end: the 24 GB card's budget (8 GiB).
        let b = Budget::new(limit_for(None, Some(24 << 30)));
        let each = texture_bytes(1920, 1080, 1, 1, 1, 4, false);
        let mut kept = Vec::new();
        while let Ok(c) = b.take(Kind::Target, 1920, 1080, each) {
            kept.push(c);
            assert!(kept.len() < 10_000, "the budget never stopped the leak");
        }
        assert!(b.live() <= b.limit);
        assert!(kept.len() > 1000);
    }

    #[test]
    fn the_device_budget_is_published_while_it_lives() {
        let b = Budget::new(64 << 20);
        *DEVICE_BUDGET.lock().unwrap() = Arc::downgrade(&b);
        let c = b.take(Kind::Plain, 4, 4, 1 << 20).unwrap();
        assert_eq!(layer_memory(), Some((64 << 20, 1 << 20)));
        drop(c);
        assert_eq!(layer_memory(), Some((64 << 20, 0)));
        drop(b);
        assert_eq!(layer_memory(), None);
    }
}
