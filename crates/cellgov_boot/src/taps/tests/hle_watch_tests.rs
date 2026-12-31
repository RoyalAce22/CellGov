//! The HLE return watch's record layouts and header, and the record
//! stream a call to a watched function produces.

use std::collections::BTreeMap;

use cellgov_event::UnitId;
use cellgov_ppu::instruction::PpuInstruction;
use cellgov_ppu::state::PpuState;

use super::wire::*;
use super::{Binding, HleWatch, HleWatchSpec, RAW_PC_ID_BIT};
use crate::taps::RecordFile;

fn spec(nids: &[u32], raw_pcs: &[(u32, &str)]) -> HleWatchSpec {
    HleWatchSpec {
        nids: nids.to_vec(),
        raw_pcs: raw_pcs
            .iter()
            .map(|(pc, n)| (*pc, (*n).to_string()))
            .collect(),
        path: "w".into(),
    }
}

fn gpr() -> [u64; 32] {
    let mut g = [0u64; 32];
    for (i, r) in g.iter_mut().enumerate() {
        *r = 0x1000 + i as u64;
    }
    g
}

fn le32(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn le64(bytes: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap())
}

#[test]
fn an_entry_record_carries_r3_to_r10_after_the_fixed_fields() {
    let rec = entry(
        7,
        0xAABB_CCDD,
        0x0010_0000,
        0x0010_0000,
        0x0020_0004,
        &gpr(),
    );
    assert_eq!(rec.len(), ENTRY_LEN);
    assert_eq!(rec[0], KIND_ENTRY);
    assert_eq!(le64(&rec, 1), 7);
    assert_eq!(le32(&rec, 9), 0xAABB_CCDD);
    assert_eq!(le32(&rec, 13), 0x0010_0000);
    assert_eq!(le32(&rec, 17), 0x0010_0000);
    assert_eq!(le32(&rec, 21), 0x0020_0004);
    for (i, arg) in (3..=10).enumerate() {
        assert_eq!(le64(&rec, 25 + 8 * i), 0x1000 + arg, "r{arg}");
    }
}

#[test]
fn an_exit_record_pairs_to_its_entry_and_carries_r3() {
    let rec = exit(9, 0x1234_5678, 7, 0x0020_0004, 0xCAFE);
    assert_eq!(rec.len(), EXIT_LEN);
    assert_eq!(rec[0], KIND_EXIT);
    assert_eq!(le64(&rec, 1), 9);
    assert_eq!(le32(&rec, 9), 0x1234_5678);
    assert_eq!(le64(&rec, 13), 7);
    assert_eq!(le32(&rec, 21), 0x0020_0004);
    assert_eq!(le64(&rec, 25), 0xCAFE);
}

#[test]
fn body_records_have_their_declared_lengths_and_kinds() {
    let g = gpr();
    let sc = body_syscall(1, 2, 3, 0x81, 0x100, &g);
    assert_eq!((sc.len(), sc[0]), (BODY_SYSCALL_LEN, KIND_BODY_SYSCALL));
    assert_eq!(le32(&sc, 21), 0x81, "syscall number precedes pc");
    assert_eq!(le32(&sc, 25), 0x100);
    assert_eq!(le64(&sc, 29), 0x1003, "first arg is r3");

    let ret = body_syscall_return(4, 2, 3, 0x81, 0x104, 0xFFFF_FFFF_8001_0002);
    assert_eq!(
        (ret.len(), ret[0]),
        (BODY_SYSCALL_RETURN_LEN, KIND_BODY_SYSCALL_RETURN)
    );
    assert_eq!(le64(&ret, 29), 0xFFFF_FFFF_8001_0002);

    let call = body_call(5, 2, 3, 0x108, 0x0030_0000, &g);
    assert_eq!((call.len(), call[0]), (BODY_CALL_LEN, KIND_BODY_CALL));
    assert_eq!(le32(&call, 21), 0x108);
    assert_eq!(le32(&call, 25), 0x0030_0000, "target follows pc");
    assert_eq!(le64(&call, 29), 0x1003, "first arg is r3");
}

#[test]
fn a_resolution_record_caps_the_name_at_255_bytes() {
    let short = resolution(0xA, 0xB, "sys_ppu_thread_create");
    assert_eq!(short[0], KIND_RESOLUTION);
    assert_eq!(
        short.len(),
        RESOLUTION_HEAD_LEN + "sys_ppu_thread_create".len()
    );
    assert_eq!(
        short[RESOLUTION_HEAD_LEN - 1],
        "sys_ppu_thread_create".len() as u8
    );
    assert_eq!(&short[RESOLUTION_HEAD_LEN..], b"sys_ppu_thread_create");

    let long_name = "x".repeat(300);
    let long = resolution(0xA, 0xB, &long_name);
    assert_eq!(long.len(), RESOLUTION_HEAD_LEN + 255);
    assert_eq!(long[RESOLUTION_HEAD_LEN - 1], 255);
}

#[test]
fn the_header_lists_nids_then_raw_pc_ids() {
    let spec = spec(&[0xAA], &[(0x10, "f")]);
    let h = spec.header();
    assert_eq!(&h[0..4], b"CGHW");
    assert_eq!(le32(&h, 4), 1);
    assert_eq!(le32(&h, 8), 2);
    assert_eq!(le32(&h, 12), 0xAA);
    assert_eq!(le32(&h, 16), 0x8000_0010);
}

const ENTRY_PC: u64 = 0x1_0000;
const RETURN_PC: u64 = 0x2_0004;

fn watch(spec: &HleWatchSpec) -> HleWatch<Vec<u8>> {
    HleWatch::new(spec, RecordFile::over(Vec::new(), &[]).unwrap())
}

fn at(pc: u64, lr: u64) -> PpuState {
    let mut s = PpuState::new();
    s.pc = pc;
    s.set_lr(lr);
    for r in 3..=11 {
        s.set_gpr(r, 0x100 + r as u64);
    }
    s
}

/// Split a record stream into `(kind, bytes)` by each kind's length.
fn records(mut bytes: &[u8]) -> Vec<(u8, Vec<u8>)> {
    let mut out = Vec::new();
    while let Some(&kind) = bytes.first() {
        let len = match kind {
            KIND_ENTRY => ENTRY_LEN,
            KIND_EXIT => EXIT_LEN,
            KIND_BODY_SYSCALL => BODY_SYSCALL_LEN,
            KIND_BODY_SYSCALL_RETURN => BODY_SYSCALL_RETURN_LEN,
            KIND_BODY_CALL => BODY_CALL_LEN,
            KIND_RESOLUTION => RESOLUTION_HEAD_LEN + bytes[RESOLUTION_HEAD_LEN - 1] as usize,
            other => panic!("unknown record kind {other}"),
        };
        out.push((kind, bytes[..len].to_vec()));
        bytes = &bytes[len..];
    }
    out
}

#[test]
fn a_watched_call_records_entry_body_events_and_exit_in_order() {
    let spec = spec(&[], &[(0x10000, "f")]);
    let mut w = watch(&spec);
    let sc = PpuInstruction::Sc { lev: 0 };
    let bl = PpuInstruction::B {
        offset: 0x100,
        aa: false,
        link: true,
    };
    // Entry at the watched PC, a bl inside the body, an sc and the
    // instruction after it, then the return to the caller.
    w.dispatch(
        UnitId::new(0),
        &PpuInstruction::Consumed,
        &at(ENTRY_PC, RETURN_PC),
    );
    w.dispatch(UnitId::new(0), &bl, &at(ENTRY_PC + 4, RETURN_PC));
    w.dispatch(UnitId::new(0), &sc, &at(ENTRY_PC + 8, RETURN_PC));
    w.dispatch(
        UnitId::new(0),
        &PpuInstruction::Consumed,
        &at(ENTRY_PC + 12, RETURN_PC),
    );
    w.dispatch(UnitId::new(0), &PpuInstruction::Consumed, &at(RETURN_PC, 0));

    let recs = records(&w.into_inner());
    let kinds: Vec<u8> = recs.iter().map(|(k, _)| *k).collect();
    assert_eq!(
        kinds,
        vec![
            KIND_RESOLUTION,
            KIND_ENTRY,
            KIND_BODY_CALL,
            KIND_BODY_SYSCALL,
            KIND_BODY_SYSCALL_RETURN,
            KIND_EXIT
        ]
    );
    let entry_no = le64(&recs[1].1, 1);
    assert_eq!(
        le32(&recs[2].1, 25),
        (ENTRY_PC + 4 + 0x100) as u32,
        "bl target"
    );
    assert_eq!(le64(&recs[3].1, 13), entry_no, "sc pairs to the entry");
    assert_eq!(
        le32(&recs[4].1, 25),
        (ENTRY_PC + 12) as u32,
        "sc returns at pc + 4"
    );
    assert_eq!(le64(&recs[5].1, 13), entry_no, "exit pairs to the entry");
    assert_eq!(le32(&recs[5].1, 21), RETURN_PC as u32);
}

#[test]
fn a_call_to_a_shared_entry_has_each_record_under_every_watched_id() {
    let spec = spec(&[0xBB, 0xAA], &[(0x10000, "f")]);
    let mut w = watch(&spec);
    let bound = w.bind(
        &exports(&[("libA", 0xAA, 0x9000), ("libB", 0xBB, 0x9100)]),
        |_| Some(ENTRY_PC as u32),
    );
    assert!(
        matches!(&bound[..], [Binding::Watched(_), Binding::Watched(_)]),
        "{bound:?}"
    );
    let bl = PpuInstruction::B {
        offset: 0x100,
        aa: false,
        link: true,
    };
    let sc = PpuInstruction::Sc { lev: 0 };
    let other = PpuInstruction::Consumed;
    for (insn, pc) in [
        (&other, ENTRY_PC),
        (&bl, ENTRY_PC + 4),
        (&sc, ENTRY_PC + 8),
        (&other, ENTRY_PC + 12),
        (&other, RETURN_PC),
        (&other, RETURN_PC),
    ] {
        w.dispatch(UnitId::new(0), insn, &at(pc, RETURN_PC));
    }

    let recs = records(&w.into_inner());
    let calls: Vec<(u8, u64, u32)> = recs
        .iter()
        .filter(|(kind, _)| *kind != KIND_RESOLUTION)
        .map(|(kind, rec)| (*kind, le64(rec, 1), le32(rec, 9)))
        .collect();
    let kinds = [
        KIND_ENTRY,
        KIND_BODY_CALL,
        KIND_BODY_SYSCALL,
        KIND_BODY_SYSCALL_RETURN,
        KIND_EXIT,
    ];
    let ids = [0xAA, 0xBB, 0x10000 | RAW_PC_ID_BIT];
    let expected: Vec<(u8, u64, u32)> = kinds
        .into_iter()
        .flat_map(|kind| ids.map(|id| (kind, id)))
        .zip(0..)
        .map(|((kind, id), record_no)| (kind, record_no, id))
        .collect();
    assert_eq!(calls, expected);

    let after_entry: Vec<u64> = recs
        .iter()
        .filter(|(kind, _)| ![KIND_RESOLUTION, KIND_ENTRY].contains(kind))
        .map(|(_, rec)| le64(rec, 13))
        .collect();
    assert_eq!(
        after_entry,
        [0, 1, 2].repeat(4),
        "each record pairs to the entry record of its own ID"
    );
}

#[test]
fn interleaved_units_return_to_their_own_watched_calls() {
    let spec = spec(&[], &[(0x10000, "f")]);
    let mut w = watch(&spec);
    let first = UnitId::new(1);
    let second = UnitId::new(2);
    let first_return = 0x20000;
    let second_return = 0x30000;

    w.dispatch(
        first,
        &PpuInstruction::Consumed,
        &at(ENTRY_PC, first_return),
    );
    w.dispatch(
        second,
        &PpuInstruction::Consumed,
        &at(ENTRY_PC, second_return),
    );
    w.dispatch(first, &PpuInstruction::Consumed, &at(first_return, 0));
    w.dispatch(second, &PpuInstruction::Consumed, &at(second_return, 0));

    let recs = records(&w.into_inner());
    let kinds: Vec<u8> = recs.iter().map(|(kind, _)| *kind).collect();
    assert_eq!(
        kinds,
        vec![
            KIND_RESOLUTION,
            KIND_ENTRY,
            KIND_ENTRY,
            KIND_EXIT,
            KIND_EXIT
        ]
    );
    assert_eq!(le64(&recs[3].1, 13), le64(&recs[1].1, 1));
    assert_eq!(le64(&recs[4].1, 13), le64(&recs[2].1, 1));
}

#[test]
fn body_events_outside_a_watched_call_write_nothing() {
    let spec = spec(&[], &[(0x10000, "f")]);
    let mut w = watch(&spec);
    w.dispatch(
        UnitId::new(0),
        &PpuInstruction::Sc { lev: 0 },
        &at(0x3_0000, 0),
    );
    let recs = records(&w.into_inner());
    assert_eq!(recs.len(), 1, "only the raw-PC resolution record");
}

fn exports(pairs: &[(&str, u32, u32)]) -> BTreeMap<String, BTreeMap<u32, u32>> {
    let mut map: BTreeMap<String, BTreeMap<u32, u32>> = BTreeMap::new();
    for &(lib, nid, opd) in pairs {
        map.entry(lib.to_string()).or_default().insert(nid, opd);
    }
    map
}

#[test]
fn a_nid_one_library_exports_resolves_through_its_opd() {
    let spec = spec(&[0xAA], &[]);
    let mut w = watch(&spec);
    let lines = w.bind(&exports(&[("libA", 0xAA, 0x9000)]), |opd| {
        (opd == 0x9000).then_some(ENTRY_PC as u32)
    });
    let [Binding::Watched(line)] = &lines[..] else {
        panic!("{lines:?}");
    };
    assert!(line.starts_with("resolved NID 0x000000aa"), "{line}");

    w.dispatch(
        UnitId::new(0),
        &PpuInstruction::Consumed,
        &at(ENTRY_PC, RETURN_PC),
    );
    let kinds: Vec<u8> = records(&w.into_inner()).iter().map(|(k, _)| *k).collect();
    assert_eq!(kinds, vec![KIND_RESOLUTION, KIND_ENTRY]);
}

#[test]
fn a_nid_with_no_single_mapped_entry_stays_unwatched() {
    let entry = Some(ENTRY_PC as u32);
    type Set<'a> = &'a [(&'a str, u32, u32)];
    let rows: [(Set<'_>, Option<u32>, &str); 3] = [
        (
            &[("libA", 0xAA, 0x9000)],
            None,
            "NID 0x000000aa OPD at 0x00009000 not mapped",
        ),
        (
            &[("_cellAudio", 0xAA, 0x9000), ("cellAudio", 0xAA, 0x9100)],
            entry,
            "NID 0x000000aa is exported by 2 libraries (_cellAudio, cellAudio); it names no \
             single function, so it is not watched",
        ),
        (
            &[("libA", 0xBB, 0x9000)],
            entry,
            "NID 0x000000aa not present in firmware export table",
        ),
    ];
    for (set, code, line) in rows {
        let spec = spec(&[0xAA], &[]);
        let mut w = watch(&spec);
        let bindings = w.bind(&exports(set), |_| code);
        assert_eq!(bindings, [Binding::Unwatched(line.to_string())], "{line}");
        w.dispatch(
            UnitId::new(0),
            &PpuInstruction::Consumed,
            &at(ENTRY_PC, RETURN_PC),
        );
        assert!(w.into_inner().is_empty(), "{line}");
    }
}

#[test]
fn a_nid_resolves_once_across_firmware_sets() {
    let spec = spec(&[0xAA], &[]);
    let mut w = watch(&spec);
    w.bind(&exports(&[("libA", 0xAA, 0x9000)]), |_| Some(0x1000));
    let same = w.bind(&exports(&[("libA", 0xAA, 0x9000)]), |_| Some(0x1000));
    assert!(same.is_empty(), "{same:?}");
    let moved = w.bind(&exports(&[("libA", 0xAA, 0x9000)]), |_| Some(0x2000));
    let [Binding::Unwatched(line)] = &moved[..] else {
        panic!("{moved:?}");
    };
    assert!(
        line.contains("0x00001000") && line.contains("0x00002000 is not watched"),
        "{line}"
    );
    let kinds: Vec<u8> = records(&w.into_inner()).iter().map(|(k, _)| *k).collect();
    assert_eq!(kinds, vec![KIND_RESOLUTION]);
}

#[test]
fn a_nid_listed_twice_binds_and_reports_once() {
    let spec = spec(&[0xAA, 0xAA], &[]);
    let mut w = watch(&spec);
    let lines = w.bind(&exports(&[("libA", 0xAA, 0x9000)]), |_| Some(0x1000));
    assert_eq!(lines.len(), 1, "{lines:?}");
    let kinds: Vec<u8> = records(&w.into_inner()).iter().map(|(k, _)| *k).collect();
    assert_eq!(kinds, vec![KIND_RESOLUTION]);
}

#[test]
fn a_retried_entry_instruction_records_one_entry_and_one_exit() {
    let spec = spec(&[], &[(0x10000, "f")]);
    let mut w = watch(&spec);
    let store = PpuInstruction::Consumed;
    // A full store buffer sends the entry instruction back once.
    w.dispatch(UnitId::new(0), &store, &at(ENTRY_PC, RETURN_PC));
    w.dispatch(UnitId::new(0), &store, &at(ENTRY_PC, RETURN_PC));
    w.dispatch(UnitId::new(0), &store, &at(ENTRY_PC + 4, RETURN_PC));
    w.dispatch(UnitId::new(0), &store, &at(RETURN_PC, 0));
    // A second visit to the return PC finds no stale frame to pop.
    w.dispatch(UnitId::new(0), &store, &at(RETURN_PC, 0));
    let kinds: Vec<u8> = records(&w.into_inner()).iter().map(|(k, _)| *k).collect();
    assert_eq!(kinds, vec![KIND_RESOLUTION, KIND_ENTRY, KIND_EXIT]);
}

#[test]
fn a_recursive_call_after_a_body_event_is_a_second_entry() {
    let spec = spec(&[], &[(0x10000, "f")]);
    let mut w = watch(&spec);
    let bl = PpuInstruction::B {
        offset: -4,
        aa: false,
        link: true,
    };
    w.dispatch(
        UnitId::new(0),
        &PpuInstruction::Consumed,
        &at(ENTRY_PC, RETURN_PC),
    );
    w.dispatch(UnitId::new(0), &bl, &at(ENTRY_PC + 4, RETURN_PC));
    w.dispatch(
        UnitId::new(0),
        &PpuInstruction::Consumed,
        &at(ENTRY_PC, ENTRY_PC + 8),
    );
    let kinds: Vec<u8> = records(&w.into_inner()).iter().map(|(k, _)| *k).collect();
    assert_eq!(
        kinds,
        vec![KIND_RESOLUTION, KIND_ENTRY, KIND_BODY_CALL, KIND_ENTRY]
    );
}

#[test]
fn the_header_is_its_golden_bytes() {
    assert_eq!(
        spec(&[0xE6F2_C1E7], &[(0x10010, "f")]).header(),
        [
            b'C', b'G', b'H', b'W', 1, 0, 0, 0, 2, 0, 0, 0, // magic, version, id count
            0xE7, 0xC1, 0xF2, 0xE6, // the NID
            0x10, 0x00, 0x01, 0x80, // the raw PC's synthetic id
        ]
    );
    assert_eq!(0x10010 | RAW_PC_ID_BIT, 0x8001_0010);
}

#[test]
fn each_record_is_its_golden_bytes() {
    let mut g = [0u64; 32];
    for (r, v) in g.iter_mut().enumerate().skip(3).take(8) {
        *v = 0x0101_0101_0101_0101 * r as u64;
    }
    let args: Vec<u8> = (3u64..=10)
        .flat_map(|r| (0x0101_0101_0101_0101 * r).to_le_bytes())
        .collect();
    let with_args = |fixed: &[u8]| [fixed, &args].concat();

    assert_eq!(
        resolution(0x1122_3344, 0x5566_7788, "ab"),
        [3, 0x44, 0x33, 0x22, 0x11, 0x88, 0x77, 0x66, 0x55, 2, b'a', b'b']
    );
    assert_eq!(
        entry(1, 0xA, 0xB, 0xC, 0xD, &g),
        with_args(&[
            1, 1, 0, 0, 0, 0, 0, 0, 0, // kind, record
            0xA, 0, 0, 0, 0xB, 0, 0, 0, 0xC, 0, 0, 0, 0xD, 0, 0, 0, // nid, entry, pc, lr
        ])
    );
    assert_eq!(
        exit(2, 0xA, 1, 0xC, 0x0102_0304_0506_0708),
        [
            2, 2, 0, 0, 0, 0, 0, 0, 0, // kind, record
            0xA, 0, 0, 0, // nid
            1, 0, 0, 0, 0, 0, 0, 0, // entry record
            0xC, 0, 0, 0, // pc
            8, 7, 6, 5, 4, 3, 2, 1, // r3
        ]
    );
    assert_eq!(
        body_syscall(3, 0xA, 1, 0x81, 0xC, &g),
        with_args(&[
            4, 3, 0, 0, 0, 0, 0, 0, 0, 0xA, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0x81, 0, 0, 0, 0xC, 0,
            0, 0,
        ])
    );
    assert_eq!(
        body_syscall_return(4, 0xA, 1, 0x81, 0x10, 0xFF),
        [
            5, 4, 0, 0, 0, 0, 0, 0, 0, 0xA, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0x81, 0, 0, 0, 0x10,
            0, 0, 0, 0xFF, 0, 0, 0, 0, 0, 0, 0,
        ]
    );
    assert_eq!(
        body_call(5, 0xA, 1, 0xC, 0x3000, &g),
        with_args(&[
            6, 5, 0, 0, 0, 0, 0, 0, 0, 0xA, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0xC, 0, 0, 0, 0x00,
            0x30, 0, 0,
        ])
    );
}

#[test]
fn a_backward_absolute_bl_records_its_target_in_32_bits() {
    let mut w = watch(&spec(&[], &[(0x10000, "f")]));
    w.dispatch(
        UnitId::new(0),
        &PpuInstruction::Consumed,
        &at(ENTRY_PC, RETURN_PC),
    );
    let bla = PpuInstruction::B {
        offset: -0x100,
        aa: true,
        link: true,
    };
    w.dispatch(UnitId::new(0), &bla, &at(ENTRY_PC + 4, RETURN_PC));
    let recs = records(&w.into_inner());
    assert_eq!(recs[2].0, KIND_BODY_CALL);
    assert_eq!(
        le32(&recs[2].1, 25),
        0xFFFF_FF00,
        "the low 32 bits of EXTS(LI||00)"
    );
}
