//! The new lighting's objects made ahead on a thread of the device's own (port-added). While the
//! player can switch the new lighting while playing (`crate::scene_light::allow_switch`), what its
//! parts draw with is made off the frame: the ambient occlusion's pipelines and the sun shadows'
//! thin casters' pipeline at the device's start, the occlusion's pipeline for each screen-sized
//! target the game makes, the counter's and the note's drawing once the window's frame is known;
//! the first time a part is switched on, the sun shadows' maps, the occlusion's half-resolution
//! textures and the multisampled depth surfaces made readable. The device asks for a [`Job`] and
//! takes what is made at its next `Present` ([`Worker::take`]); a part runs from the frame after
//! what it needs is there, so no frame waits for the driver at a switch. Pipelines are made with
//! the device's pipeline cache.

use crate::{frame_rate, scene_light, sun_shadow};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};

/// What the thread makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Job {
    /// The sun shadows' thin casters' pipeline ([`sun_shadow::thin_pipeline`]).
    Thin,
    /// What the ambient occlusion needs ([`scene_light::Need`]).
    Ao(scene_light::Need),
    /// The sun shadows' maps ([`sun_shadow::Gpu::new`]), with the characters' layers or not.
    SunMaps(bool),
    /// The counter's and the notes' drawing for the window format, the notes for a glyph height
    /// ([`frame_rate::Overlay`]).
    Overlay(wgpu::TextureFormat, u32),
    /// A multisampled depth surface made again, readable: the surface's texture id, its size,
    /// format and samples.
    Depth(u64, u32, u32, wgpu::TextureFormat, u32),
}

/// What a [`Job`] made.
pub(crate) enum Made {
    Thin(wgpu::RenderPipeline),
    Ao(scene_light::Ahead),
    /// The maps and how long they took to make.
    SunMaps(Box<sun_shadow::Gpu>, std::time::Duration),
    Overlay(Box<frame_rate::Overlay>),
    Depth(wgpu::Texture, wgpu::TextureView),
    /// wgpu refused it (said in the log once by the device).
    Refused(String),
}

/// The thread and what it was asked for and has not answered yet. `H` is what the thread holds and
/// hands back at its end, `M` what a job makes (the device's objects and [`Made`]; others in tests).
pub(crate) struct Worker<H: Send + 'static = Held, M: Send + 'static = Made> {
    jobs: Option<mpsc::Sender<Job>>,
    thread: Option<std::thread::JoinHandle<H>>,
    /// Set when the worker is dropped: the thread starts no job still queued.
    stop: Arc<AtomicBool>,
    made: mpsc::Receiver<(Job, M)>,
    asked: HashSet<Job>,
}

/// What the thread was given, handed back at its end so that the last reference to the device is
/// dropped by whoever drops the [`Worker`], not by a thread the process may be leaving.
type Held = (wgpu::Device, wgpu::Queue, Option<wgpu::PipelineCache>);

/// The notes the window shows after a switch (all four states').
fn notes() -> [&'static str; 4] {
    scene_light::Parts::EVERY.map(scene_light::Parts::note)
}

/// Makes `job` on the calling thread (the worker's), with the driver's `cache`.
fn make(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    cache: Option<&wgpu::PipelineCache>,
    job: Job,
) -> Made {
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let made = match job {
        Job::Thin => Made::Thin(sun_shadow::thin_pipeline(device, cache)),
        Job::Ao(need) => Made::Ao(scene_light::make(device, cache, need)),
        Job::SunMaps(characters) => {
            let started = std::time::Instant::now();
            let gpu = sun_shadow::Gpu::new(device, characters);
            Made::SunMaps(Box::new(gpu), started.elapsed())
        }
        Job::Overlay(format, glyph) => {
            let mut o = frame_rate::Overlay::new(device, format, cache);
            o.prepare_notes(device, queue, glyph, &notes());
            Made::Overlay(Box::new(o))
        }
        Job::Depth(_, width, height, format, samples) => {
            crate::made_here::texture();
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d {
                    width: width.max(1),
                    height: height.max(1),
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: samples,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let view = texture.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2),
                aspect: wgpu::TextureAspect::DepthOnly,
                ..Default::default()
            });
            Made::Depth(texture, view)
        }
    };
    match crate::device::block_on(scope.pop()) {
        None => made,
        Some(e) => Made::Refused(e.to_string()),
    }
}

impl Worker {
    /// The thread, for `device` and `queue` (none when it cannot be started: the device then makes
    /// what it needs itself, as without the switch).
    pub(crate) fn start(
        device: wgpu::Device,
        queue: wgpu::Queue,
        cache: Option<wgpu::PipelineCache>,
    ) -> Option<Worker> {
        Worker::spawn((device, queue, cache), |(device, queue, cache), job| {
            make(device, queue, cache.as_ref(), job)
        })
    }
}

impl<H: Send + 'static, M: Send + 'static> Worker<H, M> {
    /// The thread, holding `held` and making each job with `make` until the worker is dropped.
    fn spawn(held: H, make: impl Fn(&H, Job) -> M + Send + 'static) -> Option<Self> {
        let (jobs, asked) = mpsc::channel::<Job>();
        let (tx, made) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let thread = std::thread::Builder::new()
            .name("nv-wgpu-lighting".into())
            .spawn(move || {
                // Ends with the worker (its sender dropped).
                for job in asked {
                    if stopped.load(Ordering::Acquire) {
                        break;
                    }
                    let m = make(&held, job);
                    if tx.send((job, m)).is_err() {
                        break;
                    }
                }
                held
            })
            .ok()?;
        Some(Worker {
            jobs: Some(jobs),
            thread: Some(thread),
            stop,
            made,
            asked: HashSet::new(),
        })
    }

    /// Asks for `job` unless it is on its way.
    pub(crate) fn ask(&mut self, job: Job) {
        if self.asked.insert(job) && !matches!(&self.jobs, Some(j) if j.send(job).is_ok()) {
            self.asked.remove(&job);
        }
    }

    /// Whether a job `of` this kind is on its way.
    pub(crate) fn waits_for(&self, of: impl Fn(&Job) -> bool) -> bool {
        self.asked.iter().any(of)
    }

    /// What is made by now (never waited for).
    pub(crate) fn take(&mut self) -> Vec<(Job, M)> {
        let done: Vec<(Job, M)> = self.made.try_iter().collect();
        for (job, _) in &done {
            self.asked.remove(job);
        }
        done
    }

    /// Tests: waits until everything asked for is made.
    pub(crate) fn wait(&mut self) -> Vec<(Job, M)> {
        let mut done = Vec::new();
        while !self.asked.is_empty() {
            let Ok((job, m)) = self.made.recv() else {
                break;
            };
            self.asked.remove(&job);
            done.push((job, m));
        }
        done
    }
}

impl<H: Send + 'static, M: Send + 'static> Drop for Worker<H, M> {
    /// Ends the thread and waits for it (the job it is on is finished first, the ones queued are
    /// not started), then drops what it held here.
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        self.jobs = None;
        if let Some(t) = self.thread.take() {
            drop(t.join());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use std::thread::{self, ThreadId};

    /// Notes the thread it is dropped on.
    struct Probe(Arc<Mutex<Option<ThreadId>>>);

    impl Drop for Probe {
        fn drop(&mut self) {
            *self.0.lock().unwrap() = Some(thread::current().id());
        }
    }

    /// What the thread held (the device's objects in the game) is dropped by the thread that drops
    /// the worker, after the worker's thread has ended, never by the worker's thread itself.
    #[test]
    fn what_the_thread_held_is_dropped_where_the_worker_is() {
        let dropped_on = Arc::new(Mutex::new(None));
        let mut w =
            Worker::<Probe, u8>::spawn(Probe(dropped_on.clone()), |_, _| 1).expect("thread");
        w.ask(Job::Thin);
        assert_eq!(w.wait().len(), 1);
        drop(w);
        assert_eq!(*dropped_on.lock().unwrap(), Some(thread::current().id()));
    }

    /// The job in progress is finished when the worker is dropped; the ones still queued are not
    /// started.
    #[test]
    fn queued_jobs_are_not_started_once_the_worker_is_dropped() {
        let started = Arc::new(Mutex::new(Vec::new()));
        let (release, wait) = mpsc::channel::<()>();
        let (began, first) = mpsc::channel::<()>();
        let wait = Mutex::new(wait);
        let seen = started.clone();
        let mut w = Worker::<(), ()>::spawn((), move |_, job| {
            seen.lock().unwrap().push(job);
            if job == Job::Thin {
                let _ = began.send(());
                let _ = wait.lock().unwrap().recv();
            }
        })
        .expect("thread");
        w.ask(Job::Thin);
        first.recv().unwrap();
        w.ask(Job::SunMaps(true));
        w.ask(Job::SunMaps(false));
        let stop = w.stop.clone();
        let dropper = thread::spawn(move || drop(w));
        while !stop.load(Ordering::Acquire) {
            thread::yield_now();
        }
        release.send(()).unwrap();
        dropper.join().unwrap();
        assert_eq!(*started.lock().unwrap(), vec![Job::Thin]);
    }
}
