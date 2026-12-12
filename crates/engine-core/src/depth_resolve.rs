// SPDX-License-Identifier: GPL-3.0-only
//! Depth Resolve (nv-rs#520, a fork setting: `shaders.depth_resolve`, taken only with
//! `shaders.reversed_depth`). The NVSE plugin Depth Resolve (its DLL and its shaders are read here, not
//! copied) makes the game's depth readable to the shaders of its pack: the scene's depth is copied into an
//! `INTZ` texture (the layer answers AMD's RESZ request, `crates/d3d9-wgpu/src/resz.rs`) and the game's
//! passes that read depth take it from there. The engine loads no plugin DLL, so with the setting on it
//! makes the plugin's changes to the exe itself; off, nothing here runs and the frame is the game's.
//! Depth Resolve is written by pr0bability and published under the GPL-3.0; its credit and licence are
//! in `crates/engine-core/NOTICE-depth-resolve`.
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
//!   stays clear (`main_p2.rs`);
//! - the accumulator's order: the calls of `00b65c60` at `00b6657d` and `00b665ac` go to the plugin's
//!   `FinishAccumulating_Standard_PostResolveDepth` ([`finish`]), which copies the depth into the
//!   texture through RESZ ([`resolve_depth`]) before the alpha geometry, and the alpha render at the
//!   end of `00b65ae0` (`00b65c43`, `00b65c4c`, seven `nop`s each) goes (`engine-bs`,
//!   `bsshaderaccumulator.rs`, and the typed draw family's `first_half` and `second_half`).
//!
//! The plugin's post-depth effect list (`kPostDepthEffects`) is empty in the port: nothing adds to it.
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

// ---- the copy into the texture and the accumulator's finish ----

/// `IDirect3DDevice9`'s `SetRenderState` (slot 57), `GetRenderState` (58), `SetTexture` (65) and
/// `DrawPrimitiveUP` (83); `D3DRS_POINTSIZE`, `D3DPT_POINTLIST` and the RESZ request.
const SET_RENDER_STATE: u32 = 0xe4;
const GET_RENDER_STATE: u32 = 0xe8;
const SET_TEXTURE: u32 = 0x104;
const DRAW_PRIMITIVE_UP: u32 = 0x14c;
const POINT_SIZE: u32 = 0x9a;
const POINT_LIST: u32 = 1;
const RESZ: u32 = 0x7fa0_5000;
/// The texture data's slot +0x9c: its Direct3D texture.
const DATA_DIRECT3D_TEXTURE: u32 = 0x9c;
/// The render state calls the plugin makes around its point (cdecl, two words each; `00b97e30` is
/// the one it reaches as `00b97de0 + 0x50`) and after it (`004eced0`, `00714a60`; cdecl, one word).
const STATE_00B97DE0: u32 = 0x00b9_7de0;
const STATE_00B97E30: u32 = 0x00b9_7e30;
const STATE_00B98380: u32 = 0x00b9_8380;
const STATE_004ECED0: u32 = 0x004e_ced0;
const STATE_00714A60: u32 = 0x0071_4a60;

// Translated from Depth Resolve 1.3.0: BSShaderAccumulatorEx::ResolveDepth, its RESZ path (the
// port's layer answers RESZ; the NVAPI path is not taken).
/// Copies the bound depth into the `INTZ` texture: the texture at sampler 0, the render states
/// `00b97de0`, `00b97e30` and `00b98380` with (0, 0), the point size kept, one point drawn
/// (`DrawPrimitiveUP`, a point list of one zero vertex, stride 12), `004eced0(0)`, `00714a60(0)`,
/// `00b97de0(1, 0)`, then the point size set to the RESZ request and back to the kept value: the
/// layer copies the depth at that request (`crates/d3d9-wgpu/src/resz.rs`).
pub fn resolve_depth(e: &mut Engine) {
    let device = e.mem.u32(e.mem.u32(RENDERER) + RENDERER_DEVICE);
    let texture = intz_texture(e, 0, 0);
    let data = e.mem.u32(texture + 0x24);
    let direct3d = e.vcall(data, DATA_DIRECT3D_TEXTURE, &crate::args![]).u32();
    e.vcall(device, SET_TEXTURE, &crate::args![0u32, direct3d]);
    e.call(STATE_00B97DE0, &crate::args![0u32, 0u32]);
    e.call(STATE_00B97E30, &crate::args![0u32, 0u32]);
    e.call(STATE_00B98380, &crate::args![0u32, 0u32]);
    e.with_stack(0x10, |e, frame| {
        let saved = frame.addr();
        let vertex = saved + 4;
        e.vcall(device, GET_RENDER_STATE, &crate::args![POINT_SIZE, saved]);
        for word in 0..3 {
            e.mem.set_u32(vertex + 4 * word, 0);
        }
        e.vcall(
            device,
            DRAW_PRIMITIVE_UP,
            &crate::args![POINT_LIST, 1u32, vertex, 12u32],
        );
        e.call(STATE_004ECED0, &crate::args![0u32]);
        e.call(STATE_00714A60, &crate::args![0u32]);
        e.call(STATE_00B97DE0, &crate::args![1u32, 0u32]);
        e.vcall(device, SET_RENDER_STATE, &crate::args![POINT_SIZE, RESZ]);
        let kept = e.mem.u32(saved);
        e.vcall(device, SET_RENDER_STATE, &crate::args![POINT_SIZE, kept]);
    });
}

/// What the accumulator's finish uses: the water reflection's source target and its borrowed copy
/// (`011f9438`, `011f943c`), the texture manager and the image-space manager (`011f91a8`,
/// `011f91ac`), and the exe's functions `00b65c60` calls (thiscall on the accumulator: `00b650c0`
/// the alpha group, `00b63120` a listed pass type, `00b63770` the pass types, `00b639e0` a register
/// group; `00b6b790` the targets' end, `00b6e110` the borrow, `00b97550` the image-space effect,
/// `00b6b260` a target's render target, `00b6b8d0` the target switch, `004e9bb0` the camera to the
/// renderer, `00b6da10` the return, `00b97fa0` alpha blending).
const REFLECTION_SOURCE: u32 = 0x011f_9438;
const REFLECTION_COPY: u32 = 0x011f_943c;
const TEXTURE_MANAGER: u32 = 0x011f_91a8;
const IMAGE_SPACE_MANAGER: u32 = 0x011f_91ac;
const ALPHA_GROUP: u32 = 0x00b6_50c0;
const LISTED_PASS: u32 = 0x00b6_3120;
const PASS_TYPES: u32 = 0x00b6_3770;
const REGISTER_GROUP: u32 = 0x00b6_39e0;
const END_TARGETS: u32 = 0x00b6_b790;
const BORROW: u32 = 0x00b6_e110;
const IMAGE_SPACE_EFFECT: u32 = 0x00b9_7550;
const RENDER_TARGET_OF: u32 = 0x00b6_b260;
const SET_RENDER_TARGET: u32 = 0x00b6_b8d0;
const CAMERA_TO_RENDERER: u32 = 0x004e_9bb0;
const GIVE_BACK: u32 = 0x00b6_da10;
const ALPHA_BLEND: u32 = 0x00b9_7fa0;

fn pass_types(e: &mut Engine, accumulator: u32, low: u32, high: u32) {
    e.call(
        PASS_TYPES,
        &crate::args![accumulator, low, high, 0u32, 0xffff_ffffu32],
    );
}

// Translated from Depth Resolve 1.3.0: BSShaderAccumulatorEx::FinishAccumulating_Standard_PostResolveDepth.
/// Render mode 0's finish while Depth Resolve is on (the plugin's calls at `00b6657d` and `00b665ac`
/// go here instead of `00b65c60`): with +0x38 set and a water reflection source, the depth is copied
/// into the texture ([`resolve_depth`]; the plugin's post-depth effect list is empty, as nothing in
/// the port adds to it). Then the alpha group `00b65ae0` no longer draws (`+0x167 == 0`), and
/// `00b65c60`'s own steps: with +0x38 and a pass of 0x288..0x2ce listed the reflection copied (the
/// targets ended, the copy borrowed once, effect 0x22, the source's target made current) and the
/// camera handed to the renderer (`011c73b4`, as the plugin reads it); the pass types 0x288..0x289,
/// 0x28a..0x2ab, 0x2ac..0x2ce; with +0x38 the depth copied again (with a source) and the copy given
/// back; register group 9 (flag 1), the other alpha group, alpha blending off twice, the types
/// 0x2cf..0x2d7 and register group 1.
pub fn finish(e: &mut Engine, accumulator: u32) {
    let renderer = e.mem.u32(RENDERER);
    let source = e.mem.u32(REFLECTION_SOURCE);
    let copies = |e: &Engine| e.mem.u8(accumulator + 0x38) != 0;
    if copies(e) && source != 0 {
        resolve_depth(e);
    }
    let late = e.mem.u8(accumulator + 0x167);
    e.call(
        ALPHA_GROUP,
        &crate::args![accumulator, u32::from(late == 0)],
    );
    if copies(e)
        && e.call(LISTED_PASS, &crate::args![accumulator, 0x288u32, 0x2ceu32])
            .bool()
    {
        if source != 0 {
            e.call(END_TARGETS, &crate::args![]);
            let mut copy = e.mem.u32(REFLECTION_COPY);
            if copy == 0 {
                let manager = e.mem.u32(TEXTURE_MANAGER);
                copy = e
                    .call(
                        BORROW,
                        &crate::args![manager, renderer, 5u32, 0u32, 0u32, 0u32],
                    )
                    .u32();
                e.mem.set_u32(REFLECTION_COPY, copy);
            }
            let image_space = e.mem.u32(IMAGE_SPACE_MANAGER);
            e.call(
                IMAGE_SPACE_EFFECT,
                &crate::args![image_space, 0x22u32, renderer, source, copy, 0u32, 1u32],
            );
            let target = e.call(RENDER_TARGET_OF, &crate::args![source]).u32();
            e.call(SET_RENDER_TARGET, &crate::args![0u32, target]);
        }
        let camera = e.mem.u32(accumulator + 8);
        e.call(CAMERA_TO_RENDERER, &crate::args![renderer, camera]);
    }
    pass_types(e, accumulator, 0x288, 0x289);
    pass_types(e, accumulator, 0x28a, 0x2ab);
    pass_types(e, accumulator, 0x2ac, 0x2ce);
    if copies(e) {
        if source != 0 {
            resolve_depth(e);
        }
        if copies(e) {
            let manager = e.mem.u32(TEXTURE_MANAGER);
            let copy = e.mem.u32(REFLECTION_COPY);
            e.call(GIVE_BACK, &crate::args![manager, copy]);
            e.mem.set_u32(REFLECTION_COPY, 0);
        }
    }
    e.call(REGISTER_GROUP, &crate::args![accumulator, 9u32, 1u32]);
    let late = e.mem.u8(accumulator + 0x167);
    e.call(ALPHA_GROUP, &crate::args![accumulator, u32::from(late)]);
    e.call(ALPHA_BLEND, &crate::args![0u32, 0u32]);
    e.call(ALPHA_BLEND, &crate::args![0u32, 0u32]);
    pass_types(e, accumulator, 0x2cf, 0x2d7);
    e.call(REGISTER_GROUP, &crate::args![accumulator, 1u32, 0u32]);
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

    /// The device's slots the copy uses, as doubles.
    fn device_doubles(e: &mut Engine, device: u32) {
        let vtable = e.mem.u32(device);
        for (slot, double) in [
            (SET_TEXTURE, 0x0e00_0104u32),
            (GET_RENDER_STATE, 0x0e00_00e8),
            (SET_RENDER_STATE, 0x0e00_00e4),
            (DRAW_PRIMITIVE_UP, 0x0e00_014c),
        ] {
            e.mem.set_u32(vtable + slot, double);
        }
        e.register(0x0e00_0104, |_, _| 0u32.into_ret());
        e.register(0x0e00_00e4, |_, _| 0u32.into_ret());
        e.register(0x0e00_014c, |e, a| {
            assert_eq!(
                [e.mem.u32(a[3]), e.mem.u32(a[3] + 4), e.mem.u32(a[3] + 8)],
                [0, 0, 0],
                "one zero vertex"
            );
            0u32.into_ret()
        });
        e.register(0x0e00_00e8, |e, a| {
            e.mem.set_u32(a[2], 0x3f80_0000);
            0u32.into_ret()
        });
        e.register(SET_TEXTURE_DOUBLE + 0x100, |_, _| MADE.into_ret());
        e.mem.set_u32(
            DATA_VTABLE + DATA_DIRECT3D_TEXTURE,
            SET_TEXTURE_DOUBLE + 0x100,
        );
        for state in [
            STATE_00B97DE0,
            STATE_00B97E30,
            STATE_00B98380,
            STATE_004ECED0,
            STATE_00714A60,
        ] {
            e.register(state, |_, _| Ret::default());
        }
    }

    /// The plugin's `ResolveDepth` (its RESZ path): the texture at sampler 0, the states, the point
    /// size kept, one point drawn, then the RESZ request and the kept size, in that order.
    #[test]
    fn the_depth_is_copied_through_a_resz_request() {
        let (mut e, renderer) = rig();
        let device = e.mem.u32(renderer + RENDERER_DEVICE);
        intz_texture(&mut e, 1600, 900);
        device_doubles(&mut e, device);
        e.call_log = Some(vec![]);
        resolve_depth(&mut e);
        let log: Vec<(u32, Vec<u32>)> = e.call_log.take().unwrap();
        let order: Vec<u32> = log.iter().map(|c| c.0).collect();
        assert_eq!(
            order,
            [
                SET_TEXTURE_DOUBLE + 0x100,
                0x0e00_0104,
                STATE_00B97DE0,
                STATE_00B97E30,
                STATE_00B98380,
                0x0e00_00e8,
                0x0e00_014c,
                STATE_004ECED0,
                STATE_00714A60,
                STATE_00B97DE0,
                0x0e00_00e4,
                0x0e00_00e4,
            ]
        );
        assert_eq!(log[1].1, [device, 0, MADE]);
        assert_eq!(log[2].1, [0, 0]);
        assert_eq!(log[5].1[..2], [device, POINT_SIZE]);
        assert_eq!(log[6].1[..3], [device, POINT_LIST, 1]);
        assert_eq!(log[6].1[4], 12);
        assert_eq!(log[7].1, [0]);
        assert_eq!(log[9].1, [1, 0]);
        assert_eq!(log[10].1, [device, POINT_SIZE, RESZ]);
        assert_eq!(
            log[11].1,
            [device, POINT_SIZE, 0x3f80_0000],
            "the kept size"
        );
    }

    /// The plugin's finish: with +0x38 and a reflection source the depth is copied first, then the
    /// alpha group 00b65ae0 no longer draws, then 00b65c60's steps with a second copy before the
    /// borrowed target goes back.
    #[test]
    fn the_finish_copies_the_depth_before_the_alpha_geometry() {
        let (mut e, renderer) = rig();
        let device = e.mem.u32(renderer + RENDERER_DEVICE);
        intz_texture(&mut e, 1600, 900);
        device_doubles(&mut e, device);
        let accumulator = e.mem.alloc(0x200);
        e.mem.set_u8(accumulator + 0x38, 1);
        e.mem.set_u8(accumulator + 0x167, 0);
        e.mem.set_u32(accumulator + 8, 0xca3e_0000);
        e.mem.set_u32(REFLECTION_SOURCE, 0x5005_0000);
        e.mem.set_u32(TEXTURE_MANAGER, 0x7a0a_0000);
        e.mem.set_u32(IMAGE_SPACE_MANAGER, 0x15a0_0000);
        for f in [
            ALPHA_GROUP,
            PASS_TYPES,
            REGISTER_GROUP,
            END_TARGETS,
            IMAGE_SPACE_EFFECT,
            SET_RENDER_TARGET,
            CAMERA_TO_RENDERER,
            GIVE_BACK,
            ALPHA_BLEND,
        ] {
            e.register(f, |_, _| Ret::default());
        }
        e.register(LISTED_PASS, |_, _| true.into_ret());
        e.register(BORROW, |_, _| 0xc0b1_0000u32.into_ret());
        e.register(RENDER_TARGET_OF, |_, _| 0x7a76_0000u32.into_ret());
        e.call_log = Some(vec![]);
        finish(&mut e, accumulator);
        let log: Vec<(u32, Vec<u32>)> = e.call_log.take().unwrap();
        let wanted = [
            0x0e00_00e4,
            ALPHA_GROUP,
            LISTED_PASS,
            END_TARGETS,
            BORROW,
            IMAGE_SPACE_EFFECT,
            RENDER_TARGET_OF,
            SET_RENDER_TARGET,
            CAMERA_TO_RENDERER,
            PASS_TYPES,
            GIVE_BACK,
            REGISTER_GROUP,
            ALPHA_BLEND,
            PASS_TYPES,
        ];
        let seen: Vec<(u32, Vec<u32>)> =
            log.into_iter().filter(|c| wanted.contains(&c.0)).collect();
        let order: Vec<u32> = seen.iter().map(|c| c.0).collect();
        let resz = 0x0e00_00e4;
        assert_eq!(
            order,
            [
                resz,
                resz,
                ALPHA_GROUP,
                LISTED_PASS,
                END_TARGETS,
                BORROW,
                IMAGE_SPACE_EFFECT,
                RENDER_TARGET_OF,
                SET_RENDER_TARGET,
                CAMERA_TO_RENDERER,
                PASS_TYPES,
                PASS_TYPES,
                PASS_TYPES,
                resz,
                resz,
                GIVE_BACK,
                REGISTER_GROUP,
                ALPHA_GROUP,
                ALPHA_BLEND,
                ALPHA_BLEND,
                PASS_TYPES,
                REGISTER_GROUP,
            ]
        );
        let renderer = e.mem.u32(RENDERER);
        assert_eq!(seen[2].1, [accumulator, 1], "the alpha group 00b65ae0 left");
        assert_eq!(seen[3].1, [accumulator, 0x288, 0x2ce]);
        assert_eq!(seen[5].1, [0x7a0a_0000, renderer, 5, 0, 0, 0]);
        assert_eq!(
            seen[6].1,
            [0x15a0_0000, 0x22, renderer, 0x5005_0000, 0xc0b1_0000, 0, 1]
        );
        assert_eq!(seen[8].1, [0, 0x7a76_0000]);
        assert_eq!(seen[9].1, [renderer, 0xca3e_0000]);
        assert_eq!(seen[10].1, [accumulator, 0x288, 0x289, 0, 0xffff_ffff]);
        assert_eq!(seen[15].1, [0x7a0a_0000, 0xc0b1_0000]);
        assert_eq!(e.mem.u32(REFLECTION_COPY), 0);
        assert_eq!(seen[16].1, [accumulator, 9, 1]);
        assert_eq!(seen[17].1, [accumulator, 0]);
        assert_eq!(seen[20].1, [accumulator, 0x2cf, 0x2d7, 0, 0xffff_ffff]);
        assert_eq!(seen[21].1, [accumulator, 1, 0]);

        // Without +0x38 nothing is copied and no reflection step runs.
        e.mem.set_u8(accumulator + 0x38, 0);
        e.call_log = Some(vec![]);
        finish(&mut e, accumulator);
        let log = e.call_log.take().unwrap();
        assert!(!log
            .iter()
            .any(|c| c.0 == resz || c.0 == LISTED_PASS || c.0 == GIVE_BACK));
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
