// SPDX-License-Identifier: GPL-3.0-only
//! The port's effect chain (nv-rs#289, #609, #623): an ordered list of effect passes per pass slot
//! ([`crate::pass_slots::Slot`]). **Not 1:1 with FalloutNV.exe**: the game has no such list; with no
//! pass wanted nothing is drawn and the frame is the game's, byte for byte.
//!
//! Each pass declares, as plain data ([`Spec`]):
//! - its slot, and the inputs it reads ([`Input`]: the colour of the frame so far, the depth when the
//!   frame has a readable one, ...); a pass whose input the frame lacks is skipped, said once;
//! - its order: the passes it runs after and before, by name (a name that is not registered is no
//!   constraint); passes without a constraint keep the order they were registered in; a cycle is
//!   refused when the chain is made;
//! - whether it owns its slot alone (a second pass asking for that slot is refused, naming the
//!   owner);
//! - the switch read at each frame that says whether it is wanted now (its own settings, set by the
//!   graphics module that owns it): a pass is switched on and off between frames, with no new
//!   device, and frees what it made while it is off ([`Effect::release`]).
//!
//! The built picture steps (SMAA, [`crate::smaa`]; sharpening, grading, film and lens,
//! [`crate::present_fx`]) are the first passes registered ([`built_in`]); a later effect registers
//! here, not as a call of its own in the device. The HDR seam ([`crate::hdr_combine`]) is not one of
//! them: it replaces a draw of the game inside the HDR step ([`REPLACED`]).

use crate::pass_slots::Slot;

/// What a pass reads besides its own settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    /// The frame's colour as the passes before it left it.
    Colour,
    /// The scene's depth, readable as a texture.
    Depth,
    /// The scene's normals.
    Normals,
    /// The motion of each pixel since the last frame.
    Motion,
    /// The last frame's finished colour.
    PreviousFrame,
    /// The game's eye adaptation (its exposure) for this frame.
    Exposure,
}

impl Input {
    pub fn name(self) -> &'static str {
        match self {
            Input::Colour => "colour",
            Input::Depth => "depth",
            Input::Normals => "normals",
            Input::Motion => "motion",
            Input::PreviousFrame => "previous_frame",
            Input::Exposure => "exposure",
        }
    }

    fn bit(self) -> u8 {
        1 << self as u8
    }
}

/// A set of [`Input`]s: what a frame offers at a slot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Inputs(u8);

impl Inputs {
    /// What every slot offers: the colour of the frame.
    pub const COLOUR: Inputs = Inputs(1);

    pub fn of(inputs: &[Input]) -> Inputs {
        Inputs(inputs.iter().fold(0, |m, i| m | i.bit()))
    }

    pub fn with(self, i: Input) -> Inputs {
        Inputs(self.0 | i.bit())
    }

    pub fn has(self, i: Input) -> bool {
        self.0 & i.bit() != 0
    }

    /// The first of `reads` this set lacks.
    pub fn lacks(self, reads: &[Input]) -> Option<Input> {
        reads.iter().copied().find(|&i| !self.has(i))
    }
}

/// A pass, as data.
#[derive(Debug)]
pub struct Spec {
    /// Its name: unique in the chain, the name the settings' `owns` and the cost notes use.
    pub name: &'static str,
    pub slot: Slot,
    pub reads: &'static [Input],
    /// Names of the passes it runs after and before.
    pub after: &'static [&'static str],
    pub before: &'static [&'static str],
    /// Whether it owns its slot alone.
    pub exclusive: bool,
    /// Whether it is wanted now: read at each frame (the platform asks it too, before it records a
    /// slot's word: [`wanted`]).
    pub wanted: fn() -> bool,
}

/// Times each pass of a chain run by its own name (`NV_WGPU_GPU_TIMES`, [`crate::gpu_times`]).
/// `begin` writes a timestamp into the frame's encoder before the pass and `end` one after it, so
/// the card's time of each pass is listed under its name.
pub trait PassTimer {
    /// The span opened for the pass `name`, or none when this run does not time it.
    fn begin(
        &mut self,
        name: &'static str,
        encoder: &mut wgpu::CommandEncoder,
    ) -> Option<(wgpu::QuerySet, u32)>;
    fn end(&mut self, encoder: &mut wgpu::CommandEncoder, span: (wgpu::QuerySet, u32));
}

/// What a pass draws with: the device, the encoder of the frame, the frame's size and format and
/// number, and the inputs past the colour that the slot has; the timer of the card's times, when
/// they are on.
pub struct Frame<'a> {
    pub device: &'a wgpu::Device,
    pub queue: &'a wgpu::Queue,
    pub encoder: &'a mut wgpu::CommandEncoder,
    pub size: (u32, u32),
    pub format: wgpu::TextureFormat,
    pub number: u32,
    pub depth: Option<&'a wgpu::TextureView>,
    pub timer: Option<&'a mut dyn PassTimer>,
}

/// A pass of the chain.
pub trait Effect: Send {
    fn spec(&self) -> &'static Spec;
    /// `source` (the colour so far) drawn into a frame of `f.size` and `f.format` the pass owns.
    fn draw(
        &mut self,
        f: &mut Frame<'_>,
        source: &wgpu::TextureView,
    ) -> (wgpu::Texture, wgpu::TextureView);
    /// Frees what the pass made; called in a frame it is not wanted in.
    fn release(&mut self) {}
}

/// Why a chain was refused when it was made.
#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    /// Two passes of one name.
    Twice(&'static str),
    /// A pass asked for a slot another pass owns alone (or owns alone a slot that has another pass).
    Owned {
        slot: Slot,
        owner: &'static str,
        asked: &'static str,
    },
    /// The passes' after and before constraints go round, through these passes.
    Cycle(Vec<&'static str>),
}

/// The passes, in slot order.
#[derive(Default)]
pub struct Chain {
    effects: Vec<Box<dyn Effect>>,
    /// Per slot, the indices of its passes in running order.
    order: Vec<(Slot, Vec<usize>)>,
    /// Passes skipped for a missing input, said once each.
    skipped: Vec<&'static str>,
    said: Vec<String>,
}

const SLOTS: [Slot; 3] = [Slot::AfterWorld, Slot::BeforeInterface, Slot::AtPresent];

impl Chain {
    /// The chain of `effects`, in registration order where no constraint says otherwise.
    pub fn new(effects: Vec<Box<dyn Effect>>) -> Result<Chain, Refused> {
        let specs: Vec<&'static Spec> = effects.iter().map(|e| e.spec()).collect();
        let order = order(&specs)?;
        Ok(Chain {
            effects,
            order,
            skipped: Vec::new(),
            said: Vec::new(),
        })
    }

    /// The names of `slot`'s passes in running order.
    pub fn names(&self, slot: Slot) -> Vec<&'static str> {
        self.slot(slot)
            .iter()
            .map(|&i| self.effects[i].spec().name)
            .collect()
    }

    /// Whether a pass of `slot` is wanted now.
    pub fn wanted(&self, slot: Slot) -> bool {
        self.slot(slot)
            .iter()
            .any(|&i| (self.effects[i].spec().wanted)())
    }

    fn slot(&self, slot: Slot) -> &[usize] {
        self.order
            .iter()
            .find(|(s, _)| *s == slot)
            .map_or(&[], |(_, v)| v.as_slice())
    }

    /// `slot`'s wanted passes run over `source`, each reading the last one's frame; `None` when none
    /// ran (nothing is drawn: the frame stays as it is). Passes not wanted free what they made; a
    /// pass reading an input `offered` lacks is skipped.
    pub fn run(
        &mut self,
        slot: Slot,
        f: &mut Frame<'_>,
        offered: Inputs,
        source: &wgpu::TextureView,
    ) -> Option<(wgpu::Texture, wgpu::TextureView)> {
        let order = self.slot(slot).to_vec();
        let mut out: Option<(wgpu::Texture, wgpu::TextureView)> = None;
        for i in order {
            let spec = self.effects[i].spec();
            if !(spec.wanted)() {
                self.effects[i].release();
                continue;
            }
            let offered = if f.depth.is_some() {
                offered.with(Input::Depth)
            } else {
                offered
            };
            if let Some(missing) = offered.lacks(spec.reads) {
                if !self.skipped.contains(&spec.name) {
                    self.skipped.push(spec.name);
                    self.said.push(format!(
                        "effect chain: {} skipped, the frame has no {} at this slot",
                        spec.name,
                        missing.name()
                    ));
                }
                continue;
            }
            let from = out.as_ref().map_or(source, |(_, v)| v);
            let span = match f.timer.as_deref_mut() {
                Some(t) => t.begin(spec.name, f.encoder),
                None => None,
            };
            let next = self.effects[i].draw(f, from);
            if let (Some(t), Some(span)) = (f.timer.as_deref_mut(), span) {
                t.end(f.encoder, span);
            }
            out = Some(next);
        }
        out
    }

    /// Frees what `slot`'s passes made (a frame in which none of them is wanted).
    pub fn release(&mut self, slot: Slot) {
        for i in self.slot(slot).to_vec() {
            self.effects[i].release();
        }
    }

    /// What the chain has to say since it was last asked (one line per skipped pass).
    pub fn take_said(&mut self) -> Vec<String> {
        std::mem::take(&mut self.said)
    }
}

/// The running order per slot of `specs`: after and before constraints, else registration order.
fn order(specs: &[&'static Spec]) -> Result<Vec<(Slot, Vec<usize>)>, Refused> {
    for (i, a) in specs.iter().enumerate() {
        if specs[..i].iter().any(|b| b.name == a.name) {
            return Err(Refused::Twice(a.name));
        }
    }
    let mut out = Vec::new();
    for slot in SLOTS {
        let members: Vec<usize> = (0..specs.len())
            .filter(|&i| specs[i].slot == slot)
            .collect();
        let owner = members.iter().find(|&&i| specs[i].exclusive);
        if let Some((&o, &other)) =
            owner.and_then(|o| members.iter().find(|&&i| i != *o).map(|other| (o, other)))
        {
            return Err(Refused::Owned {
                slot,
                owner: specs[o].name,
                asked: specs[other].name,
            });
        }
        // `a` must run before `b`.
        let first = |a: usize, b: usize| {
            specs[b].after.contains(&specs[a].name) || specs[a].before.contains(&specs[b].name)
        };
        let mut left = members.clone();
        let mut sorted = Vec::new();
        while !left.is_empty() {
            let Some(k) = left
                .iter()
                .position(|&b| !left.iter().any(|&a| a != b && first(a, b)))
            else {
                return Err(Refused::Cycle(
                    left.iter().map(|&i| specs[i].name).collect(),
                ));
            };
            sorted.push(left.remove(k));
        }
        if !sorted.is_empty() {
            out.push((slot, sorted));
        }
    }
    Ok(out)
}

/// The built-in passes' specs, in registration order.
pub static BUILT_IN: &[&Spec] = &[&crate::smaa::SPEC, &crate::present_fx::SPEC];

/// What the port draws in place of one of the game's own draws: declared by a graphics module as a
/// pass, but no pass of a slot (it has no place in an order, and the frame is not copied for it).
/// The HDR seam ([`crate::hdr_combine`]) is the one there is: the tone curve and the bloom's
/// strength go into the HDR step's last pass, which the device draws itself while one is chosen.
pub static REPLACED: &[&str] = &crate::hdr_combine::PASSES;

/// The built-in passes.
pub fn built_in() -> Chain {
    Chain::new(vec![
        Box::new(crate::smaa::Effect::default()),
        Box::new(crate::present_fx::Effect::default()),
    ])
    .expect("the built-in passes make a chain")
}

/// Whether a built-in pass of `slot` is wanted now (asked by the platform before it records a slot's
/// word, so a run without them records nothing).
pub fn wanted(slot: Slot) -> bool {
    BUILT_IN.iter().any(|s| s.slot == slot && (s.wanted)())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};

    fn yes() -> bool {
        true
    }
    fn no() -> bool {
        false
    }

    macro_rules! spec {
        ($name:literal, $slot:expr, after $after:expr, before $before:expr) => {{
            static S: Spec = Spec {
                name: $name,
                slot: $slot,
                reads: &[Input::Colour],
                after: $after,
                before: $before,
                exclusive: false,
                wanted: yes,
            };
            &S
        }};
    }

    fn names(specs: &[&'static Spec], slot: Slot) -> Vec<&'static str> {
        order(specs)
            .expect("ordered")
            .into_iter()
            .find(|(s, _)| *s == slot)
            .map(|(_, v)| v.into_iter().map(|i| specs[i].name).collect())
            .unwrap_or_default()
    }

    #[test]
    fn passes_keep_their_registration_order_without_constraints() {
        let a = spec!("a", Slot::BeforeInterface, after & [], before & []);
        let b = spec!("b", Slot::BeforeInterface, after & [], before & []);
        let c = spec!("c", Slot::BeforeInterface, after & [], before & []);
        assert_eq!(names(&[a, b, c], Slot::BeforeInterface), ["a", "b", "c"]);
    }

    #[test]
    fn after_and_before_order_the_passes() {
        let a = spec!("a", Slot::BeforeInterface, after & ["c"], before & []);
        let b = spec!("b", Slot::BeforeInterface, after & [], before & ["c"]);
        let c = spec!("c", Slot::BeforeInterface, after & [], before & []);
        assert_eq!(names(&[a, b, c], Slot::BeforeInterface), ["b", "c", "a"]);
    }

    #[test]
    fn a_name_not_registered_is_no_constraint_and_slots_are_apart() {
        let a = spec!(
            "a",
            Slot::BeforeInterface,
            after & ["later_effect"],
            before & []
        );
        let b = spec!("b", Slot::AtPresent, after & [], before & ["a"]);
        let specs = [a, b];
        assert_eq!(names(&specs, Slot::BeforeInterface), ["a"]);
        assert_eq!(names(&specs, Slot::AtPresent), ["b"]);
        assert!(names(&specs, Slot::AfterWorld).is_empty());
    }

    #[test]
    fn a_cycle_is_refused() {
        let a = spec!("a", Slot::AtPresent, after & ["b"], before & []);
        let b = spec!("b", Slot::AtPresent, after & ["a"], before & []);
        let c = spec!("c", Slot::AtPresent, after & [], before & []);
        assert_eq!(order(&[c, a, b]), Err(Refused::Cycle(vec!["a", "b"])));
    }

    #[test]
    fn a_name_twice_is_refused() {
        let a = spec!("a", Slot::AtPresent, after & [], before & []);
        let b = spec!("a", Slot::BeforeInterface, after & [], before & []);
        assert_eq!(order(&[a, b]), Err(Refused::Twice("a")));
    }

    #[test]
    fn an_exclusive_slot_has_one_owner() {
        static OWNER: Spec = Spec {
            name: "owner",
            slot: Slot::AfterWorld,
            reads: &[Input::Colour, Input::Depth],
            after: &[],
            before: &[],
            exclusive: true,
            wanted: yes,
        };
        let other = spec!("other", Slot::AfterWorld, after & [], before & []);
        let elsewhere = spec!("elsewhere", Slot::AtPresent, after & [], before & []);
        let refused = Err(Refused::Owned {
            slot: Slot::AfterWorld,
            owner: "owner",
            asked: "other",
        });
        assert_eq!(order(&[&OWNER, other]), refused);
        assert_eq!(order(&[other, &OWNER]), refused);
        assert!(order(&[&OWNER, elsewhere]).is_ok());
    }

    #[test]
    fn inputs_say_what_a_frame_lacks() {
        let offered = Inputs::COLOUR;
        assert_eq!(offered.lacks(&[Input::Colour]), None);
        assert_eq!(
            offered.lacks(&[Input::Colour, Input::Depth]),
            Some(Input::Depth)
        );
        assert_eq!(offered.with(Input::Depth).lacks(&[Input::Depth]), None);
        assert_eq!(
            Inputs::of(&[Input::Normals, Input::Motion]).lacks(&[Input::Exposure]),
            Some(Input::Exposure)
        );
    }

    #[test]
    fn the_built_in_passes_make_a_chain_smaa_first() {
        let chain = built_in();
        assert_eq!(
            chain.names(Slot::BeforeInterface),
            ["smaa", "picture steps"]
        );
        assert!(chain.names(Slot::AfterWorld).is_empty());
        assert!(chain.names(Slot::AtPresent).is_empty());
        for s in BUILT_IN {
            assert_eq!(
                s.reads,
                &[Input::Colour],
                "{} reads the colour only",
                s.name
            );
        }
    }

    // On the GPU: a pass that fills its frame with one colour and writes its name down.

    struct Fill {
        spec: &'static Spec,
        colour: wgpu::Color,
        ran: Arc<Mutex<Vec<&'static str>>>,
        released: Arc<Mutex<u32>>,
        frame: Option<(wgpu::Texture, wgpu::TextureView)>,
    }

    impl Effect for Fill {
        fn spec(&self) -> &'static Spec {
            self.spec
        }

        fn draw(
            &mut self,
            f: &mut Frame<'_>,
            _source: &wgpu::TextureView,
        ) -> (wgpu::Texture, wgpu::TextureView) {
            self.ran.lock().unwrap().push(self.spec.name);
            let texture = f.device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d {
                    width: f.size.0,
                    height: f.size.1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: f.format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            let view = texture.create_view(&Default::default());
            f.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(self.colour),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            self.frame = Some((texture.clone(), view.clone()));
            (texture, view)
        }

        fn release(&mut self) {
            if self.frame.take().is_some() {
                *self.released.lock().unwrap() += 1;
            }
        }
    }

    fn device() -> Option<(wgpu::Device, wgpu::Queue)> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::PRIMARY,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let adapter =
            crate::device::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                force_fallback_adapter: false,
                compatible_surface: None,
                apply_limit_buckets: false,
            }))
            .ok()?;
        crate::device::block_on(adapter.request_device(&Default::default())).ok()
    }

    const W: u32 = 8;
    const H: u32 = 4;
    const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Bgra8Unorm;

    /// A game frame: every pixel different.
    fn game_frame(device: &wgpu::Device, queue: &wgpu::Queue) -> (wgpu::Texture, Vec<u8>) {
        let size = wgpu::Extent3d {
            width: W,
            height: H,
            depth_or_array_layers: 1,
        };
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_DST
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let bytes: Vec<u8> = (0..W * H * 4).map(|i| (i * 7 + 3) as u8).collect();
        queue.write_texture(
            texture.as_image_copy(),
            &bytes,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(W * 4),
                rows_per_image: Some(H),
            },
            size,
        );
        (texture, bytes)
    }

    /// `chain` run at the slot before the interface over a game frame, then the frame the device
    /// would show (the chain's, else the game's), read back.
    fn shown(device: &wgpu::Device, queue: &wgpu::Queue, chain: &mut Chain) -> (Vec<u8>, Vec<u8>) {
        let (game, bytes) = game_frame(device, queue);
        let mut encoder = device.create_command_encoder(&Default::default());
        let out = {
            let mut f = Frame {
                device,
                queue,
                encoder: &mut encoder,
                size: (W, H),
                format: FORMAT,
                number: 1,
                depth: None,
                timer: None,
            };
            chain.run(
                Slot::BeforeInterface,
                &mut f,
                Inputs::COLOUR,
                &game.create_view(&Default::default()),
            )
        };
        let shown = out.as_ref().map_or(&game, |(t, _)| t);
        let row = (W * 4).div_ceil(256) * 256;
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(row * H),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            shown.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: Some(H),
                },
            },
            wgpu::Extent3d {
                width: W,
                height: H,
                depth_or_array_layers: 1,
            },
        );
        queue.submit([encoder.finish()]);
        buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("the read-back");
        let data = buffer.slice(..).get_mapped_range().expect("mapped");
        let mut out = Vec::new();
        for y in 0..H {
            let p = (y * row) as usize;
            out.extend_from_slice(&data[p..p + (W * 4) as usize]);
        }
        (out, bytes)
    }

    /// Records the names of the passes a run asks to time (it gives no timestamps: the query set
    /// is the card's own, which a test does not make).
    #[derive(Default)]
    struct Names {
        begun: Vec<&'static str>,
    }

    impl PassTimer for Names {
        fn begin(
            &mut self,
            name: &'static str,
            _encoder: &mut wgpu::CommandEncoder,
        ) -> Option<(wgpu::QuerySet, u32)> {
            self.begun.push(name);
            None
        }

        fn end(&mut self, _encoder: &mut wgpu::CommandEncoder, _span: (wgpu::QuerySet, u32)) {
            unreachable!("no span is given back, so none is ended");
        }
    }

    static ON: AtomicBool = AtomicBool::new(true);
    fn switched() -> bool {
        ON.load(Ordering::Relaxed)
    }

    #[test]
    fn an_empty_chain_and_a_chain_of_unwanted_passes_leave_the_frame_byte_for_byte() {
        let Some((device, queue)) = device() else {
            eprintln!("no GPU adapter: skipped");
            return;
        };
        let mut empty = Chain::new(Vec::new()).expect("empty");
        let (out, game) = shown(&device, &queue, &mut empty);
        assert_eq!(out, game);

        static OFF: Spec = Spec {
            name: "off",
            slot: Slot::BeforeInterface,
            reads: &[Input::Colour],
            after: &[],
            before: &[],
            exclusive: false,
            wanted: no,
        };
        let ran = Arc::new(Mutex::new(Vec::new()));
        let mut chain = Chain::new(vec![Box::new(Fill {
            spec: &OFF,
            colour: wgpu::Color::RED,
            ran: ran.clone(),
            released: Arc::default(),
            frame: None,
        })])
        .expect("one pass");
        let (out, game) = shown(&device, &queue, &mut chain);
        assert_eq!(out, game);
        assert!(ran.lock().unwrap().is_empty());

        // The built-in passes at their original values draw nothing either (their values are
        // shared with other tests of the crate, which may set them: read, not set, here).
        if !wanted(Slot::BeforeInterface) {
            let (out, game) = shown(&device, &queue, &mut built_in());
            assert_eq!(out, game);
        }
    }

    /// A pass that reads the depth is skipped (said once) in a frame without a depth copy, and runs
    /// in one that has it (the copy is the frame's depth at the slot, [`Frame::depth`]).
    #[test]
    fn a_pass_reading_depth_runs_only_where_the_frame_has_a_depth_copy() {
        let Some((device, queue)) = device() else {
            eprintln!("no GPU adapter: skipped");
            return;
        };
        static DEPTH: Spec = Spec {
            name: "reads depth",
            slot: Slot::BeforeInterface,
            reads: &[Input::Colour, Input::Depth],
            after: &[],
            before: &[],
            exclusive: false,
            wanted: yes,
        };
        let ran = Arc::new(Mutex::new(Vec::new()));
        let mut chain = Chain::new(vec![Box::new(Fill {
            spec: &DEPTH,
            colour: wgpu::Color::GREEN,
            ran: ran.clone(),
            released: Arc::default(),
            frame: None,
        })])
        .expect("one pass");
        let (game, _) = game_frame(&device, &queue);
        let view = game.create_view(&Default::default());
        let run = |chain: &mut Chain, depth: Option<&wgpu::TextureView>| {
            let mut encoder = device.create_command_encoder(&Default::default());
            let mut f = Frame {
                device: &device,
                queue: &queue,
                encoder: &mut encoder,
                size: (W, H),
                format: FORMAT,
                number: 1,
                depth,
                timer: None,
            };
            chain.run(Slot::BeforeInterface, &mut f, Inputs::COLOUR, &view);
            queue.submit([encoder.finish()]);
        };

        run(&mut chain, None);
        assert!(ran.lock().unwrap().is_empty(), "no copy: skipped");
        let said = chain.take_said();
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].contains("depth") && said[0].contains("reads depth"));

        run(&mut chain, Some(&view));
        assert_eq!(*ran.lock().unwrap(), ["reads depth"], "with the copy: runs");
        assert!(chain.take_said().is_empty(), "nothing said");
    }

    #[test]
    fn each_pass_of_a_run_is_timed_under_its_own_name() {
        let Some((device, queue)) = device() else {
            eprintln!("no GPU adapter: skipped");
            return;
        };
        static ONE: Spec = Spec {
            name: "one",
            slot: Slot::BeforeInterface,
            reads: &[Input::Colour],
            after: &[],
            before: &[],
            exclusive: false,
            wanted: yes,
        };
        static TWO: Spec = Spec {
            name: "two",
            slot: Slot::BeforeInterface,
            reads: &[Input::Colour],
            after: &["one"],
            before: &[],
            exclusive: false,
            wanted: yes,
        };
        let ran = Arc::new(Mutex::new(Vec::new()));
        let fill = |spec| -> Box<dyn Effect> {
            Box::new(Fill {
                spec,
                colour: wgpu::Color::GREEN,
                ran: ran.clone(),
                released: Arc::default(),
                frame: None,
            })
        };
        let mut chain = Chain::new(vec![fill(&TWO), fill(&ONE)]).expect("two passes");
        let (game, _) = game_frame(&device, &queue);
        let view = game.create_view(&Default::default());
        let mut names = Names::default();
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let mut f = Frame {
                device: &device,
                queue: &queue,
                encoder: &mut encoder,
                size: (W, H),
                format: FORMAT,
                number: 1,
                depth: None,
                timer: Some(&mut names),
            };
            chain.run(Slot::BeforeInterface, &mut f, Inputs::COLOUR, &view);
        }
        queue.submit([encoder.finish()]);
        assert_eq!(names.begun, ["one", "two"], "the spans, in running order");
    }

    #[test]
    fn the_passes_run_in_order_and_switch_on_and_off_between_frames() {
        let Some((device, queue)) = device() else {
            eprintln!("no GPU adapter: skipped");
            return;
        };
        static FIRST: Spec = Spec {
            name: "first",
            slot: Slot::BeforeInterface,
            reads: &[Input::Colour],
            after: &[],
            before: &[],
            exclusive: false,
            wanted: yes,
        };
        static LAST: Spec = Spec {
            name: "last",
            slot: Slot::BeforeInterface,
            reads: &[Input::Colour],
            after: &["first"],
            before: &[],
            exclusive: false,
            wanted: switched,
        };
        static DEEP: Spec = Spec {
            name: "deep",
            slot: Slot::BeforeInterface,
            reads: &[Input::Colour, Input::Depth],
            after: &[],
            before: &[],
            exclusive: false,
            wanted: yes,
        };
        let ran = Arc::new(Mutex::new(Vec::new()));
        let released = Arc::new(Mutex::new(0));
        let fill = |spec, colour| -> Box<dyn Effect> {
            Box::new(Fill {
                spec,
                colour,
                ran: ran.clone(),
                released: released.clone(),
                frame: None,
            })
        };
        // Registered last first: the constraint puts it after.
        let mut chain = Chain::new(vec![
            fill(&LAST, wgpu::Color::BLUE),
            fill(&DEEP, wgpu::Color::WHITE),
            fill(&FIRST, wgpu::Color::RED),
        ])
        .expect("three passes");
        assert_eq!(
            chain.names(Slot::BeforeInterface),
            ["deep", "first", "last"]
        );

        ON.store(true, Ordering::Relaxed);
        let (out, _) = shown(&device, &queue, &mut chain);
        assert_eq!(*ran.lock().unwrap(), ["first", "last"], "deep has no depth");
        assert_eq!(
            &out[..4],
            &[255, 0, 0, 255],
            "blue (B8G8R8A8): the last pass's"
        );
        let said = chain.take_said();
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].contains("deep") && said[0].contains("depth"));

        // Switched off between frames: the next frame is the first pass's, its frame freed.
        ON.store(false, Ordering::Relaxed);
        ran.lock().unwrap().clear();
        for _ in 0..100 {
            let (out, _) = shown(&device, &queue, &mut chain);
            assert_eq!(&out[..4], &[0, 0, 255, 255], "red: the first pass's");
        }
        assert_eq!(ran.lock().unwrap().len(), 100);
        assert_eq!(*released.lock().unwrap(), 1, "freed once, not made again");
        assert!(chain.take_said().is_empty(), "said once");

        // And on again.
        ON.store(true, Ordering::Relaxed);
        let (out, _) = shown(&device, &queue, &mut chain);
        assert_eq!(&out[..4], &[255, 0, 0, 255]);
    }
}
