// SPDX-License-Identifier: GPL-3.0-only
//! Depth Resolve (nv-rs#520, a fork setting: `shaders.depth_resolve`, taken only with
//! `shaders.reversed_depth`). The NVSE plugin Depth Resolve (its DLL and its shaders are read here, not
//! copied) makes the game's depth readable to the shaders of its pack: the scene's depth is copied into an
//! `INTZ` texture (the layer answers AMD's RESZ request, `crates/d3d9-wgpu/src/resz.rs`) and the game's
//! passes that read depth take it from there. The engine loads no plugin DLL, so with the setting on it
//! makes the plugin's changes to the exe itself; off, nothing here runs and the frame is the game's.
//!
//! The plugin's patch sites (FalloutNV.exe 1.4.0.525; its `NVSEPlugin_Load` writes them, its
//! `MessageHandler` makes the texture), each made by the function it changes while [`wanted`]:
//! - the `INTZ` texture ([`intz_texture`], the plugin's `BSShaderManagerEx::GetINTZDepthTexture`),
//!   made at xNVSE's deferred start ([`deferred_init`]) at the screen's size and again after a device
//!   reset ([`reset`], registered with the renderer's reset functions, `0086bae0`);
//! - `GetDepthTexture` (`00b54090`, a jump to the plugin's `ImageSpaceManagerEx::GetDepthTexture`):
//!   answers the `INTZ` texture (`engine-bs`, `bsshadermanager.rs`);
//! - the depth-of-field depth pass (`00875e40`, the plugin's `TESMainEx::RenderDepthOfField`): only
//!   ends the targets (`00b6b790`) (`engine-fallout-misc`, `main_p2.rs`);
//! - the depth of field's parameters (vtable `010bc410`, slots +0x14 and +0x1c, the plugin's
//!   `ImageSpaceEffectDepthOfFieldEx`): constant 2 from the world camera's planes, and the depth
//!   texture's holder emptied before the textures are returned (`engine-bs`, `run_00bd5d70.rs`);
//! - the water pass's first-person block of the world draw (`00870bd0`): the `jne` at `00870eb3`
//!   becomes `jmp 00870ee8`, so the block (`00874b50` and `008746d0`) does not run and the stage flag
//!   stays clear (`main_p2.rs`).
//!
//! Not made yet: the accumulator's order (`00b664f0`'s calls at `00b6657d` and `00b665ac` go to the
//! plugin's `FinishAccumulating_Standard_PostResolveDepth`, which copies the depth into the texture
//! through RESZ, `ResolveDepth`, and runs its post-depth effect list; the final alpha render at
//! `00b65c43` and `00b65c4c` is removed). Until it is made nothing copies the scene's depth into the
//! texture, so the capability stays partial (`docs/fork/graphics/shaders.md`).
//!
//! The plugin also refuses to start without RESZ or NVAPI (`CheckDeviceFormat` with `RESZ`); the
//! port's Direct3D 9 layer answers RESZ always (`crates/d3d9-wgpu/src/resz.rs`), so that check is not
//! made.
//!
//! The switch is set by the host at the start (the graphics settings) and read by the translated
//! functions it changes; the tests choose per thread ([`for_this_thread`]).

use crate::abi::RetVal;
use crate::{Engine, Ret};
use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

static ON: AtomicBool = AtomicBool::new(false);
/// How many threads hold a [`ThreadChoice`] (0 in a run: then no thread's own choice is looked at).
static THREAD_CHOICES: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    static THREAD_ON: Cell<Option<bool>> = const { Cell::new(None) };
}

/// Turns Depth Resolve's changes on or off for the process. The host sets it once, before the game starts.
pub fn set(on: bool) {
    ON.store(on, Ordering::Relaxed);
}

/// Whether Depth Resolve's changes are made: this thread's [`ThreadChoice`] while one is held, else the
/// process's [`set`].
#[inline]
pub fn wanted() -> bool {
    if THREAD_CHOICES.load(Ordering::Relaxed) != 0 {
        if let Some(on) = THREAD_ON.with(Cell::get) {
            return on;
        }
    }
    ON.load(Ordering::Relaxed)
}

/// A choice for the calling thread only, over the process's, until dropped: the seams' tests run side
/// by side in one process and must not see each other's choice.
pub struct ThreadChoice {
    before: Option<bool>,
}

/// Chooses for the calling thread only (see [`ThreadChoice`]).
pub fn for_this_thread(on: bool) -> ThreadChoice {
    THREAD_CHOICES.fetch_add(1, Ordering::Relaxed);
    ThreadChoice {
        before: THREAD_ON.with(|c| c.replace(Some(on))),
    }
}

impl Drop for ThreadChoice {
    fn drop(&mut self) {
        THREAD_ON.with(|c| c.set(self.before));
        THREAD_CHOICES.fetch_sub(1, Ordering::Relaxed);
    }
}

// ---- the INTZ texture (the plugin's own code and data, in the port's platform area) ----

/// The code addresses of the plugin's functions the game reaches through a pointer: the two RTTI
/// answers, the texture's width and height (its vtable slots 2, 37 and 38 and the data's slot 2)
/// and the reset function. In the platform area's free range (`crate::mem`, above NVAPI's).
pub const CODE: u32 = 0x7e05_0000;
const CODE_TEXTURE_RTTI: u32 = CODE;
const CODE_DATA_RTTI: u32 = CODE + 4;
const CODE_WIDTH: u32 = CODE + 8;
const CODE_HEIGHT: u32 = CODE + 0xc;
const CODE_RESET: u32 = CODE + 0x10;
/// The plugin's static data, one page mapped at the first texture: the two vtable copies, the RTTI
/// records and their names, and the held texture (`spINTZDepthTexture`).
pub const DATA: u32 = 0x7e05_1000;
/// The copy of `NiTexture`'s vtable (`0109b944`, 0xa4 bytes) with slots 2, 37 and 38 the plugin's.
const TEXTURE_VTABLE: u32 = DATA;
const TEXTURE_VTABLE_BYTES: u32 = 0xa4;
/// The copy of the texture data's vtable (0xb4 bytes) with slot 2 the plugin's.
const DATA_VTABLE: u32 = DATA + 0xa8;
const DATA_VTABLE_BYTES: u32 = 0xb4;
/// The RTTI records (name, parent): `NiTexture::RendererData` and `NiDX9TextureData` (the chain the
/// plugin declares), `BSD3DTextureData`, `BSD3DTexture`.
const RTTI_RENDERER_DATA: u32 = DATA + 0x160;
const RTTI_DX9_DATA: u32 = DATA + 0x168;
const RTTI_DATA: u32 = DATA + 0x170;
const RTTI_TEXTURE: u32 = DATA + 0x178;
const NAMES: u32 = DATA + 0x180;
/// The held texture (a counted pointer; [`held`]).
pub const HELD: u32 = DATA + 0x1f0;
/// Whether the vtable copies are made (the plugin tests the copy's first word).
const COPIED: u32 = DATA + 0x1f4;

/// `NiObject::ms_RTTI` (`011f4418`), the parent the plugin gives its records.
const NI_OBJECT_RTTI: u32 = 0x011f_4418;
/// `NiTexture`'s vtable (`0109b944`).
const NI_TEXTURE_VTABLE: u32 = 0x0109_b944;
/// The renderer (`011c73b4`, `NiDX9Renderer`); its Direct3D device at +0x288.
const RENDERER: u32 = 0x011c_73b4;
const RENDERER_DEVICE: u32 = 0x288;
/// `IDirect3DDevice9::CreateTexture` (slot 23).
const CREATE_TEXTURE: u32 = 0x5c;
/// `D3DUSAGE_DEPTHSTENCIL`, `D3DPOOL_DEFAULT` and the FourCC `INTZ`.
const USAGE_DEPTH_STENCIL: u32 = 2;
const POOL_DEFAULT: u32 = 0;
const INTZ: u32 = u32::from_le_bytes(*b"INTZ");
/// The object allocator `00aa13e0` (cdecl: size; the plugin calls the same allocator slot with the
/// same words), `NiObjectNET::NiObjectNET` (`00a5c200`, thiscall), the texture list's append
/// (`00a5f7b0`, thiscall), the texture data constructor `00e8a260` (thiscall: texture, renderer) and
/// the data's slot +0xb0 the plugin calls with the Direct3D texture.
const OBJECT_ALLOCATE: u32 = 0x00aa_13e0;
const OBJECT_NET_CONSTRUCT: u32 = 0x00a5_c200;
const TEXTURE_LIST_APPEND: u32 = 0x00a5_f7b0;
const TEXTURE_DATA_CONSTRUCT: u32 = 0x00e8_a260;
const DATA_SET_TEXTURE: u32 = 0xb0;
/// The screen's size: with the byte `011f9426` the words `011f9430` and `011f9434`, else the
/// renderer's `00b6c1a0` and `00b6c1d0` (thiscall).
const SIZE_FLAG: u32 = 0x011f_9426;
const SIZE_WIDTH: u32 = 0x011f_9430;
const SIZE_HEIGHT: u32 = 0x011f_9434;
const RENDERER_WIDTH: u32 = 0x00b6_c1a0;
const RENDERER_HEIGHT: u32 = 0x00b6_c1d0;
/// The renderer's reset functions' registration (`0086bae0`, thiscall: function, data).
const ADD_RESET_FUNCTION: u32 = 0x0086_bae0;

/// The page of [`DATA`] mapped, the names written and the plugin's functions registered (once per
/// engine's memory).
fn ready(e: &mut Engine) {
    if e.mem.is_mapped(DATA) {
        return;
    }
    e.mem.map(DATA, 0x1000);
    let mut at = NAMES;
    for (record, name, parent) in [
        (
            RTTI_RENDERER_DATA,
            &b"NiTexture::RendererData\0"[..],
            NI_OBJECT_RTTI,
        ),
        (RTTI_DX9_DATA, b"NiDX9TextureData\0", RTTI_RENDERER_DATA),
        (RTTI_DATA, b"BSD3DTextureData\0", RTTI_DX9_DATA),
        (RTTI_TEXTURE, b"BSD3DTexture\0", NI_OBJECT_RTTI),
    ] {
        e.mem.write(at, name);
        e.mem.set_u32(record, at);
        e.mem.set_u32(record + 4, parent);
        at += name.len() as u32;
    }
    for (addr, f) in [
        (CODE_TEXTURE_RTTI, texture_rtti as crate::abi::AbiFn),
        (CODE_DATA_RTTI, data_rtti),
        (CODE_WIDTH, width),
        (CODE_HEIGHT, height),
        (CODE_RESET, reset),
    ] {
        if !e.is_registered(addr) {
            e.register(addr, f);
        }
    }
}

/// The texture's slot 2 (`GetRTTI`): `BSD3DTexture`'s record.
fn texture_rtti(_: &mut Engine, _: &[u32]) -> Ret {
    RTTI_TEXTURE.into_ret()
}

/// The data's slot 2 (`GetRTTI`): `BSD3DTextureData`'s record.
fn data_rtti(_: &mut Engine, _: &[u32]) -> Ret {
    RTTI_DATA.into_ret()
}

/// The texture's slot 37 (`GetWidth`): its data's +0xc, 0 without data.
fn width(e: &mut Engine, a: &[u32]) -> Ret {
    data_word(e, a[0], 0xc).into_ret()
}

/// The texture's slot 38 (`GetHeight`): its data's +0x10, 0 without data.
fn height(e: &mut Engine, a: &[u32]) -> Ret {
    data_word(e, a[0], 0x10).into_ret()
}

fn data_word(e: &mut Engine, texture: u32, offset: u32) -> u32 {
    let data = e.mem.u32(texture + 0x24);
    if data == 0 {
        0
    } else {
        e.mem.u32(data + offset)
    }
}

/// The texture held, 0 when none (or before the first).
pub fn held(e: &Engine) -> u32 {
    if e.mem.is_mapped(DATA) {
        e.mem.u32(HELD)
    } else {
        0
    }
}

/// One reference off `object` (`lock xadd -1`), deleted through its slot +4 at the last.
fn release(e: &mut Engine, object: u32) {
    let count = e.mem.u32(object + 4).wrapping_sub(1);
    e.mem.set_u32(object + 4, count);
    if count == 0 {
        e.vcall(object, 4, &crate::args![]);
    }
}

// Translated from Depth Resolve 1.3.0 (DepthResolve.dll, Nexus mod 93991; read, not copied):
// BSShaderManagerEx::GetINTZDepthTexture.
/// The `INTZ` depth texture, made at `width` x `height` when none is held: the device (`011c73b4`'s
/// +0x288) makes a texture (1 level, `D3DUSAGE_DEPTHSTENCIL`, `INTZ`, the default pool); a 0x30-byte
/// `NiTexture` (`00aa13e0`, `00a5c200`) gets the copy of `NiTexture`'s vtable with the plugin's
/// slots (made once), the format preferences 6, 3, 2 at +0x18, joins the texture list (`00a5f7b0`)
/// and gets its data at +0x24 ([`texture_data`]); it is held, counted (the one held before let go).
/// The plugin's creation result is not checked; nor is it here.
pub fn intz_texture(e: &mut Engine, width: u32, height: u32) -> u32 {
    ready(e);
    let held_now = e.mem.u32(HELD);
    if held_now != 0 {
        return held_now;
    }
    let device = e.mem.u32(e.mem.u32(RENDERER) + RENDERER_DEVICE);
    let made = e.with_stack(4, |e, out| {
        let out = out.addr();
        e.mem.set_u32(out, 0);
        e.vcall(
            device,
            CREATE_TEXTURE,
            &crate::args![
                width,
                height,
                1u32,
                USAGE_DEPTH_STENCIL,
                INTZ,
                POOL_DEFAULT,
                out,
                0u32
            ],
        );
        e.mem.u32(out)
    });
    let texture = e.call(OBJECT_ALLOCATE, &crate::args![0x30u32]).u32();
    e.call(OBJECT_NET_CONSTRUCT, &crate::args![texture]);
    e.mem.set_u32(texture, NI_TEXTURE_VTABLE);
    if e.mem.u32(COPIED) == 0 {
        for slot in 0..TEXTURE_VTABLE_BYTES / 4 {
            let word = e.mem.u32(NI_TEXTURE_VTABLE + 4 * slot);
            e.mem.set_u32(TEXTURE_VTABLE + 4 * slot, word);
        }
        e.mem.set_u32(TEXTURE_VTABLE + 8, CODE_TEXTURE_RTTI);
        e.mem.set_u32(TEXTURE_VTABLE + 37 * 4, CODE_WIDTH);
        e.mem.set_u32(TEXTURE_VTABLE + 38 * 4, CODE_HEIGHT);
        e.mem.set_u32(COPIED, 1);
    }
    e.mem.set_u32(texture, TEXTURE_VTABLE);
    e.mem.set_u32(texture + 0x18, 6);
    e.mem.set_u32(texture + 0x1c, 3);
    e.mem.set_u32(texture + 0x20, 2);
    e.call(TEXTURE_LIST_APPEND, &crate::args![texture]);
    let data = texture_data(e, texture, made);
    e.mem.set_u32(texture + 0x24, data);
    let before = e.mem.u32(HELD);
    if before != texture {
        if before != 0 {
            release(e, before);
        }
        e.mem.set_u32(HELD, texture);
        let count = e.mem.u32(texture + 4);
        e.mem.set_u32(texture + 4, count.wrapping_add(1));
    }
    texture
}

// Translated from Depth Resolve 1.3.0: BSD3DTextureData::CreateObject.
/// The texture's data: 0x6c bytes (`00aa13e0`) made by `00e8a260` with the texture and the renderer,
/// given the copy of its vtable with the plugin's slot 2 (copied from the first one made), the
/// Direct3D texture at +0x64, then its slot +0xb0 with the Direct3D texture.
fn texture_data(e: &mut Engine, texture: u32, direct3d: u32) -> u32 {
    let data = e.call(OBJECT_ALLOCATE, &crate::args![0x6cu32]).u32();
    let renderer = e.mem.u32(RENDERER);
    e.call(
        TEXTURE_DATA_CONSTRUCT,
        &crate::args![data, texture, renderer],
    );
    if e.mem.u32(DATA_VTABLE) == 0 {
        let source = e.mem.u32(data);
        for slot in 0..DATA_VTABLE_BYTES / 4 {
            let word = e.mem.u32(source + 4 * slot);
            e.mem.set_u32(DATA_VTABLE + 4 * slot, word);
        }
        e.mem.set_u32(DATA_VTABLE + 8, CODE_DATA_RTTI);
    }
    e.mem.set_u32(data, DATA_VTABLE);
    e.mem.set_u32(data + 0x64, direct3d);
    e.vcall(data, DATA_SET_TEXTURE, &crate::args![direct3d]);
    data
}

/// The screen's size the plugin makes the texture at.
fn screen_size(e: &mut Engine) -> (u32, u32) {
    if e.mem.u8(SIZE_FLAG) != 0 {
        (e.mem.u32(SIZE_WIDTH), e.mem.u32(SIZE_HEIGHT))
    } else {
        let renderer = e.mem.u32(RENDERER);
        let w = e.call(RENDERER_WIDTH, &crate::args![renderer]).u32();
        let h = e.call(RENDERER_HEIGHT, &crate::args![renderer]).u32();
        (w, h)
    }
}

// Translated from Depth Resolve 1.3.0: MessageHandler, kMessage_DeferredInit.
/// xNVSE's deferred start (the first frame, after the plugins' listeners): with Depth Resolve on,
/// the texture at the screen's size, and the reset function registered with the renderer
/// (`0086bae0` with it and 0). Off, nothing.
pub fn deferred_init(e: &mut Engine) {
    if !wanted() {
        return;
    }
    let (w, h) = screen_size(e);
    intz_texture(e, w, h);
    let renderer = e.mem.u32(RENDERER);
    e.call(
        ADD_RESET_FUNCTION,
        &crate::args![renderer, CODE_RESET, 0u32],
    );
}

// Translated from Depth Resolve 1.3.0: the device reset function (`100050c0`, cdecl: before, data).
/// Before a reset the held texture is let go (the default pool does not survive it) and true
/// answered; after it, with the renderer and its device there, the texture is made again at the
/// screen's size and true answered; else false.
fn reset(e: &mut Engine, a: &[u32]) -> Ret {
    if a[0] & 0xff != 0 {
        let held_now = e.mem.u32(HELD);
        if held_now != 0 {
            release(e, held_now);
            e.mem.set_u32(HELD, 0);
        }
        return true.into_ret();
    }
    let renderer = e.mem.u32(RENDERER);
    if renderer == 0 || e.mem.u32(renderer + RENDERER_DEVICE) == 0 {
        return false.into_ret();
    }
    let (w, h) = screen_size(e);
    intz_texture(e, w, h);
    true.into_ret()
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::abi::RetVal;

    /// The Direct3D texture the device double makes.
    const MADE: u32 = 0x0d3d_0000;
    /// The data vtable `00e8a260`'s double installs, and the address of its slot +0xb0's double.
    const DATA_SOURCE_VTABLE: u32 = 0x010e_fb7c;
    const SET_TEXTURE_DOUBLE: u32 = 0x0e00_00b0;
    const DEVICE_CREATE_DOUBLE: u32 = 0x0e00_005c;

    fn calls(e: &Engine, addr: u32) -> Vec<Vec<u32>> {
        let log = e.call_log.as_ref().unwrap();
        log.iter()
            .filter(|c| c.0 == addr)
            .map(|c| c.1.clone())
            .collect()
    }

    /// An engine with the exe's pages the texture reads, a renderer with a device whose
    /// `CreateTexture` makes [`MADE`], and doubles of the exe's functions it calls: the data's slot
    /// +0xb0 takes the texture's size 1280 x 720 from the Direct3D texture.
    fn rig() -> (Engine, u32) {
        let mut e = Engine::new();
        for page in [
            0x011c_7000u32,
            0x0109_b000,
            0x010e_f000,
            0x011f_4000,
            0x011f_9000,
        ] {
            e.map(page, 0x1000);
        }
        for slot in 0..TEXTURE_VTABLE_BYTES / 4 {
            e.mem
                .set_u32(NI_TEXTURE_VTABLE + 4 * slot, 0x00a6_0000 + slot);
        }
        for slot in 0..DATA_VTABLE_BYTES / 4 {
            e.mem
                .set_u32(DATA_SOURCE_VTABLE + 4 * slot, 0x00e9_0000 + slot);
        }
        e.mem
            .set_u32(DATA_SOURCE_VTABLE + DATA_SET_TEXTURE, SET_TEXTURE_DOUBLE);
        let renderer = e.mem.alloc(0x300);
        let device = e.mem.alloc(8);
        let device_vtable = e.mem.alloc(0x100);
        e.mem.set_u32(device, device_vtable);
        e.mem
            .set_u32(device_vtable + CREATE_TEXTURE, DEVICE_CREATE_DOUBLE);
        e.mem.set_u32(renderer + RENDERER_DEVICE, device);
        e.mem.set_u32(RENDERER, renderer);
        e.register(DEVICE_CREATE_DOUBLE, |e, a| {
            e.mem.set_u32(a[7], MADE);
            0u32.into_ret()
        });
        e.register(OBJECT_ALLOCATE, |e, a| {
            let block = e.mem.alloc(a[0]);
            e.mem.write(block, &vec![0xcd; a[0] as usize]);
            block.into_ret()
        });
        e.register(OBJECT_NET_CONSTRUCT, |e, a| {
            e.mem.set_u32(a[0] + 4, 0);
            a[0].into_ret()
        });
        e.register(TEXTURE_LIST_APPEND, |_, _| Ret::default());
        e.register(TEXTURE_DATA_CONSTRUCT, |e, a| {
            e.mem.set_u32(a[0], DATA_SOURCE_VTABLE);
            e.mem.set_u32(a[0] + 8, a[1]);
            e.mem.set_u32(a[0] + 0x60, a[2]);
            a[0].into_ret()
        });
        e.register(SET_TEXTURE_DOUBLE, |e, a| {
            assert_eq!(e.mem.u32(a[0] + 0x64), a[1], "the texture is set first");
            e.mem.set_u32(a[0] + 0xc, 1280);
            e.mem.set_u32(a[0] + 0x10, 720);
            Ret::default()
        });
        e.register(RENDERER_WIDTH, |_, _| 1600u32.into_ret());
        e.register(RENDERER_HEIGHT, |_, _| 900u32.into_ret());
        e.register(ADD_RESET_FUNCTION, |_, _| 0u32.into_ret());
        e.call_log = Some(vec![]);
        (e, renderer)
    }

    fn name(e: &Engine, record: u32) -> Vec<u8> {
        let mut at = e.mem.u32(record);
        let mut out = vec![];
        while e.mem.u8(at) != 0 {
            out.push(e.mem.u8(at));
            at += 1;
        }
        out
    }

    /// The plugin's `GetINTZDepthTexture`: the device makes a 1-level `INTZ` depth-stencil texture in
    /// the default pool; the `NiTexture` around it has the plugin's slots (its RTTI, its data's width
    /// and height), the format preferences 6, 3, 2, joins the texture list and is held once; a
    /// second call answers it again and makes nothing.
    #[test]
    fn the_intz_texture_is_made_once_and_held() {
        let (mut e, renderer) = rig();
        let texture = intz_texture(&mut e, 1280, 720);
        let device = e.mem.u32(renderer + RENDERER_DEVICE);
        let create = calls(&e, DEVICE_CREATE_DOUBLE);
        assert_eq!(create.len(), 1);
        assert_eq!(create[0][..7], [device, 1280, 720, 1, 2, INTZ, 0]);
        assert_eq!(create[0][8], 0);
        assert_eq!(calls(&e, OBJECT_ALLOCATE), vec![vec![0x30], vec![0x6c]]);
        assert_eq!(calls(&e, TEXTURE_LIST_APPEND), vec![vec![texture]]);
        assert_eq!(held(&e), texture);
        assert_eq!(e.mem.u32(texture + 4), 1, "held: one reference");
        assert_eq!(e.mem.u32(texture), TEXTURE_VTABLE);
        for (offset, want) in [(0x18u32, 6u32), (0x1c, 3), (0x20, 2)] {
            assert_eq!(e.mem.u32(texture + offset), want);
        }
        // The copy keeps NiTexture's slots but 2, 37 and 38.
        assert_eq!(e.mem.u32(TEXTURE_VTABLE + 4), 0x00a6_0001);
        assert_eq!(e.mem.u32(TEXTURE_VTABLE + 0xa0), 0x00a6_0028);
        assert_eq!(e.vcall(texture, 37 * 4, &crate::args![]).u32(), 1280);
        assert_eq!(e.vcall(texture, 38 * 4, &crate::args![]).u32(), 720);
        let rtti = e.vcall(texture, 8, &crate::args![]).u32();
        assert_eq!(name(&e, rtti), b"BSD3DTexture");
        assert_eq!(e.mem.u32(rtti + 4), NI_OBJECT_RTTI);
        // The data: made with the texture and the renderer, the Direct3D texture at +0x64, the
        // plugin's RTTI chain BSD3DTextureData, NiDX9TextureData, NiTexture::RendererData, NiObject.
        let data = e.mem.u32(texture + 0x24);
        assert_eq!(
            calls(&e, TEXTURE_DATA_CONSTRUCT),
            vec![vec![data, texture, e.mem.u32(RENDERER)]]
        );
        assert_eq!(e.mem.u32(data + 0x64), MADE);
        assert_eq!(calls(&e, SET_TEXTURE_DOUBLE), vec![vec![data, MADE]]);
        assert_eq!(e.mem.u32(data), DATA_VTABLE);
        assert_eq!(e.mem.u32(DATA_VTABLE + 4), 0x00e9_0001);
        let mut record = e.vcall(data, 8, &crate::args![]).u32();
        let mut chain = vec![];
        while record != NI_OBJECT_RTTI {
            chain.push(String::from_utf8(name(&e, record)).unwrap());
            record = e.mem.u32(record + 4);
        }
        assert_eq!(
            chain,
            [
                "BSD3DTextureData",
                "NiDX9TextureData",
                "NiTexture::RendererData"
            ]
        );
        assert_eq!(intz_texture(&mut e, 64, 64), texture);
        assert_eq!(calls(&e, DEVICE_CREATE_DOUBLE).len(), 1, "made once");
    }

    /// The deferred start: off, nothing; on, the texture at the screen's size (the renderer's size,
    /// or the words `011f9430`/`011f9434` with the byte `011f9426`) and the reset function
    /// registered with the renderer (`0086bae0` with it and 0).
    #[test]
    fn the_deferred_start_makes_the_texture_at_the_screen_s_size() {
        let (mut e, renderer) = rig();
        {
            let _off = for_this_thread(false);
            deferred_init(&mut e);
        }
        assert!(calls(&e, DEVICE_CREATE_DOUBLE).is_empty());
        assert_eq!(held(&e), 0);
        let _on = for_this_thread(true);
        deferred_init(&mut e);
        assert_eq!(calls(&e, DEVICE_CREATE_DOUBLE)[0][1..3], [1600, 900]);
        assert_eq!(
            calls(&e, ADD_RESET_FUNCTION),
            vec![vec![renderer, CODE_RESET, 0]]
        );
        let (mut e, _) = rig();
        e.mem.set_u8(SIZE_FLAG, 1);
        e.mem.set_u32(SIZE_WIDTH, 2560);
        e.mem.set_u32(SIZE_HEIGHT, 1080);
        deferred_init(&mut e);
        assert_eq!(calls(&e, DEVICE_CREATE_DOUBLE)[0][1..3], [2560, 1080]);
    }

    /// The reset function: before a reset the held texture loses its reference (deleted through its
    /// slot +4 at the last) and none is held; after it a new one is made at the screen's size;
    /// without a device it answers false and makes none.
    #[test]
    fn a_device_reset_makes_the_texture_again() {
        let (mut e, renderer) = rig();
        let texture = intz_texture(&mut e, 1600, 900);
        e.register(0x00a6_0001, |_, _| Ret::default());
        assert!(e.call(CODE_RESET, &crate::args![1u32, 0u32]).bool());
        assert_eq!(held(&e), 0);
        assert_eq!(calls(&e, 0x00a6_0001), vec![vec![texture]]);
        assert!(e.call(CODE_RESET, &crate::args![0u32, 0u32]).bool());
        let again = held(&e);
        assert_ne!(again, 0);
        assert_eq!(calls(&e, DEVICE_CREATE_DOUBLE).len(), 2);
        assert_eq!(calls(&e, DEVICE_CREATE_DOUBLE)[1][1..3], [1600, 900]);
        e.mem.set_u32(renderer + RENDERER_DEVICE, 0);
        assert!(e.call(CODE_RESET, &crate::args![1u32, 0u32]).bool());
        assert!(!e.call(CODE_RESET, &crate::args![0u32, 0u32]).bool());
        assert_eq!(held(&e), 0);
    }

    #[test]
    fn depth_resolve_is_off_unless_the_host_turns_it_on() {
        assert!(!wanted());
    }

    #[test]
    fn a_thread_s_choice_is_its_own() {
        assert!(!wanted());
        {
            let _on = for_this_thread(true);
            assert!(wanted());
            let other = std::thread::spawn(wanted).join().unwrap();
            assert!(!other, "another thread keeps the process's choice");
            let _off = for_this_thread(false);
            assert!(!wanted(), "the innermost choice of this thread counts");
        }
        assert!(!wanted());
    }
}
