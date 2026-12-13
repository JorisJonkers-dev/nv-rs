//! The audio family: `FalloutAudioMedia`'s per-channel statics, the critical section that guards
//! them, and the queries and setters the game makes under it (`fallout_audio/falloutaudiomedia.rs`,
//! [`media`]), the radio (`fallout_audio/falloutradio.rs`, [`radio`]): its station and receiver
//! lists, the periodic update, the Pip-Boy radio, the station update that plays responses, the
//! save and load, and the `RadioConvTask`; and `BSAudio` (`bsaudio/bsaudio.rs`, [`bsaudio`]): the
//! singleton's fields, its listener forwarding, the channel volumes and the manager forwarders.
//!
//! The functions here run on the main thread and on the two media threads, so the row says
//! [`Threads::Both`]. The media part is integer and flag work, exact; the radio's x87 maths is
//! written over [`Real`](crate::native::Real), so it runs at the thread's precision (see
//! [`radio`]).

use engine_core::typed::{Family, FamilyId, Threads};
use engine_core::AbiFn;

pub mod bsaudio;
pub mod bsaudiomanager;
pub mod media;
pub mod radio;

/// This family's bit.
// Fork: 55 in slaterain/nv-rs#1501; the fork's 55 is slaterain/nv-rs#1517's (55-58 there),
// so #1501's four families take 64-67, numbers upstream's 64-bit flag word cannot give out.
pub const FAMILY: FamilyId = FamilyId::new(64);

/// `NV_TYPED=audio`.
pub static AUDIO: Family = Family {
    name: "audio",
    id: FAMILY,
    past_gate: true,
    threads: Threads::Both,
    stage2: false,
    // Fork: without the functions kept on the fork's translations.
    funcs: || crate::kept::registered(funcs()),
};

/// The family's functions, by exe address.
#[rustfmt::skip]
fn funcs() -> Vec<(u32, AbiFn)> {
    media::funcs()
        .into_iter()
        .chain(radio::funcs())
        .chain(bsaudio::funcs())
        .chain(bsaudiomanager::funcs())
        .collect()
}
