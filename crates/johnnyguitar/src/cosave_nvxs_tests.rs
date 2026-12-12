//! Tests of the earlier fork crate's misc stats record (`NVXS`) read at a load: a save blob of each
//! kind (only `NVXS`, only `JGMS`, both) through JohnnyGuitar's load callback.

use super::*;
use crate::cosave::{kind, load, save};
use crate::systems::test_forms::*;
use nvse::cosave::{Chunk, Reader};
use nvse::plugins::Records;

/// JohnnyGuitar installed, its stats "Kills" and "Hats" made (as a mod makes them at the main
/// menu), the co-save's file list today's.
fn game() -> Engine {
    let (mut e, _) = engine(true);
    if !e.mem.is_mapped(0x011c_3000) {
        e.map(0x011c_3000, 0x1000);
    }
    misc_stats::init(&e, b"Kills");
    misc_stats::init(&e, b"Hats");
    e
}

/// An `NVXS` record's data as the earlier crate wrote it: u32 count, then u32 name length, name,
/// i32 value.
fn nvxs_record(stats: &[(&[u8], i32)]) -> Vec<u8> {
    let mut out = (stats.len() as u32).to_le_bytes().to_vec();
    for (name, value) in stats {
        out.extend_from_slice(&(name.len() as u32).to_le_bytes());
        out.extend_from_slice(name);
        out.extend_from_slice(&value.to_le_bytes());
    }
    out
}

/// A `JGMS` record's data: u16 count, then u16 name length, name, i32 value.
fn jgms_record(stats: &[(&[u8], i32)]) -> Vec<u8> {
    let mut out = (stats.len() as u16).to_le_bytes().to_vec();
    for (name, value) in stats {
        out.extend_from_slice(&(name.len() as u16).to_le_bytes());
        out.extend_from_slice(name);
        out.extend_from_slice(&value.to_le_bytes());
    }
    out
}

fn chunk(kind: u32, data: Vec<u8>) -> Chunk {
    Chunk {
        kind,
        version: 1,
        data,
    }
}

/// Loads a co-save holding JohnnyGuitar's section with `chunks`.
fn load_section(e: &mut Engine, chunks: &[Chunk]) {
    let file = nvse::cosave::write(&[nvse::cosave::Plugin {
        opcode_base: crate::OPCODE_BASE,
        chunks: chunks.to_vec(),
    }]);
    let mut r = Reader::open(&file).unwrap();
    r.next_plugin().unwrap().unwrap();
    load(e, &mut r).unwrap();
}

fn saved(e: &mut Engine) -> Vec<Chunk> {
    let mut r = Records::default();
    save(e, &mut r);
    r.chunks
}

/// The record type is the earlier crate's `'NVXS'`: the bytes `SXVN` in the file.
#[test]
fn record_type() {
    assert_eq!(KIND.to_le_bytes(), *b"SXVN");
}

/// A save of the earlier crate: its counters come back for the stats made (a stat not made is
/// dropped, as from a `JGMS` record), and the next save writes them as `JGMS`, the `NVXS` record
/// not carried.
#[test]
fn an_nvxs_only_save_gives_its_counters() {
    let mut e = game();
    let other = chunk(nvse::cosave::tag(b"JGXX"), vec![4, 5]);
    let legacy = chunk(
        KIND,
        nvxs_record(&[(b"Hats", 3), (b"Kills", 12), (b"Unmade", 7)]),
    );
    load_section(&mut e, &[other.clone(), legacy]);
    assert_eq!(misc_stats::get(&e, b"Kills"), 12);
    assert_eq!(misc_stats::get(&e, b"Hats"), 3);
    assert_eq!(misc_stats::get(&e, b"Unmade"), -1);
    assert_eq!(
        saved(&mut e),
        vec![
            chunk(
                kind::MISC_STATS,
                jgms_record(&[(b"Hats", 3), (b"Kills", 12)])
            ),
            other,
        ]
    );
}

/// A save of JohnnyGuitar's layout reads as before.
#[test]
fn a_jgms_only_save_reads_as_before() {
    let mut e = game();
    load_section(
        &mut e,
        &[chunk(kind::MISC_STATS, jgms_record(&[(b"Kills", 5)]))],
    );
    assert_eq!(misc_stats::get(&e, b"Kills"), 5);
    assert_eq!(misc_stats::get(&e, b"Hats"), 0);
}

/// With both records the `JGMS` one holds the newer values: the `NVXS` record is ignored and
/// dropped, whichever comes first.
#[test]
fn jgms_wins_over_nvxs() {
    for nvxs_first in [true, false] {
        let mut e = game();
        let jgms = chunk(kind::MISC_STATS, jgms_record(&[(b"Kills", 5)]));
        let legacy = chunk(KIND, nvxs_record(&[(b"Kills", 99), (b"Hats", 2)]));
        let chunks = if nvxs_first {
            [legacy, jgms.clone()]
        } else {
            [jgms.clone(), legacy]
        };
        load_section(&mut e, &chunks);
        assert_eq!(misc_stats::get(&e, b"Kills"), 5, "{nvxs_first}");
        assert_eq!(misc_stats::get(&e, b"Hats"), 0, "{nvxs_first}");
        assert_eq!(
            saved(&mut e),
            vec![chunk(
                kind::MISC_STATS,
                jgms_record(&[(b"Hats", 0), (b"Kills", 5)])
            )]
        );
    }
}

/// A record cut short or with bytes past its last stat gives nothing, as the earlier crate read
/// it; another version of the type is carried as any record not read.
#[test]
fn a_bad_nvxs_record_gives_nothing() {
    let whole = nvxs_record(&[(b"Kills", 12)]);
    let mut longer = whole.clone();
    longer.push(0);
    for data in [whole[..whole.len() - 1].to_vec(), longer] {
        assert_eq!(decode(&data), None);
        let mut e = game();
        load_section(&mut e, &[chunk(KIND, data)]);
        assert_eq!(misc_stats::get(&e, b"Kills"), 0);
    }
    let mut e = game();
    let newer = Chunk {
        kind: KIND,
        version: 2,
        data: whole,
    };
    load_section(&mut e, std::slice::from_ref(&newer));
    assert_eq!(misc_stats::get(&e, b"Kills"), 0);
    assert!(saved(&mut e).contains(&newer));
}
