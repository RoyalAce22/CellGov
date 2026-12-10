use super::capture::*;
use super::floor::{features, floor, required};
use super::support::{
    assert_files_current, assert_floor, assert_one_bit_change_fails, assert_pending_lacks,
    committed_set, missing,
};
use crate::ppu_reference::{replay_reference, ReferenceField};

#[test]
fn each_converted_file_is_its_captures_converted() {
    assert_files_current(|| {
        let wanted: Vec<&str> = units().collect();
        let conversion = convert_units(&captured_probes(), &wanted);
        units().map(move |unit| {
            let candidates = conversion.candidates.get(unit).cloned().unwrap_or_default();
            assert!(!candidates.is_empty(), "{unit}: no captured case");
            (file_name(unit), unit_set(unit, &candidates))
        })
    });
}

#[test]
fn the_converter_skips_only_other_units_and_the_cases_it_cannot_represent() {
    assert!(
        reference_has_captures(),
        "no PPU probe has a capture under the reference profile"
    );
    let skipped: Vec<(Skip, usize)> = skips(&captured_probes()).into_iter().collect();
    // - WritesUnrecorded: the lswx case that copies the buffer's address
    //   into a register it does not record, and the 14 stfs cases of the
    //   older float probes that record one data doubleword of the region.
    //   The other 219 are cases of the older vector probes: a vspltisw
    //   that fills a VR the case does not record, or an mtvscr with no
    //   mfvscr read-back after the words.
    // - Ended: the tdi and twi cases that trapped; the lq and lswi cases,
    //   whose address move is an `or`; the four invalid or unmapped lswx
    //   forms; and the lwz and stw cases at a null or low address. Each
    //   one ended the console run.
    // - OtherUnit: among others, the three cases of the branch probe whose
    //   one word is a branch, the 1153 b and bc cases of the condition
    //   bit probe, whose first word is a branch, the 95 addi cases of
    //   the add and subtract sweep, since addi is not one of its units,
    //   and for the same reason the 48 addi cases of the first fixed-point
    //   edge-cross probe.
    // - Memory: the 144 store cases of the vector load and store sweep,
    //   which record the doublewords around a block past the data region.
    //   Also the 128 floating-point store cases of the store offset and
    //   FPSCR-state probe that record a doubleword past the data region,
    //   and the 64 cases of the floating-point store edge-cross probe,
    //   which store into the buffer past the data region.
    // - Refused: the 142 load cases of that sweep whose address lies past
    //   the data region; its lvsl and lvsr cases and its two aligned right
    //   loads touch no storage and convert. Also the 22 doubleword-misaligned
    //   floating-point load cases whose doubleword ends past the data
    //   region, and the 56 cases of the floating-point load edge-cross
    //   probe, whose address lies past the data region.
    // - Flow: the two bcctr probes that move SPRs around a branch, the six
    //   cases of the branch probe that move LR or CTR around a branch, and
    //   the bl case of the condition bit probe, which moves LR around it.
    assert_eq!(
        skipped,
        [
            (Skip::OtherUnit, 1337),
            (Skip::Memory, 336),
            (Skip::Refused, 220),
            (Skip::WritesUnrecorded, 234),
            (Skip::Ended, 11),
            (Skip::Flow, 9)
        ]
    );
}

#[test]
fn an_ended_floating_point_access_starts_from_the_fprs_its_case_loads() {
    assert!(
        reference_has_captures(),
        "no PPU probe has a capture under the reference profile"
    );
    use cellgov_testkit::console_cases::{table, Reg};
    let probes: Vec<String> = captured_probes()
        .into_iter()
        .filter(|p| p.starts_with("ppu_may_trap_stf") || p.starts_with("ppu_may_trap_lf"))
        .collect();
    let conversion = convert(&probes);
    let vectors: Vec<_> = conversion.candidates.values().flatten().collect();
    let mut checked = 0;
    for probe in &probes {
        let [case] = &table(probe)[..] else {
            panic!("{probe}: one case");
        };
        // The console loads the inputs and a preset for each recorded
        // register no input names.
        let loads = case.loads(0);
        let want: Vec<(u8, u64)> = loads
            .iter()
            .filter_map(|&(r, v)| match r {
                Reg::Fpr(n) if v != 0 => Some((n, v as u64)),
                _ => None,
            })
            .collect();
        assert!(!want.is_empty(), "{probe}: the case loads no FPR");
        let id = probe.trim_start_matches("ppu_may_trap_").replace('_', "-");
        let v = vectors
            .iter()
            .find(|v| v.name == id)
            .unwrap_or_else(|| panic!("{probe}: no vector {id}"));
        let have: Vec<(u8, u64)> = v.initial_state.fpr.iter().map(|(&n, &x)| (n, x)).collect();
        assert_eq!(have, want, "{probe}");
        for &(r, x) in &loads {
            if let Reg::Gpr(n) = r {
                assert_eq!(
                    v.initial_state.gpr.get(&n),
                    Some(&(x as u64)),
                    "{probe} r{n}"
                );
            }
        }
        checked += 1;
    }
    assert_eq!(checked, 27);
}

#[test]
fn a_case_that_leaves_a_changed_fpr_or_data_unrecorded_or_records_past_the_data_is_skipped() {
    use cellgov_testkit::console_cases::{parse_table, Run};
    let run = Run {
        slots: [0; 4],
        xer: 0,
        cr: 0,
        fpscr: 0,
    };
    // stw r3,0(r10); stfd f1,0(r10) then add r3,r4,r5; fadd f3,f1,f2.
    let rows = [
        ("0x906a0000", "m0", Err(Skip::WritesUnrecorded)),
        ("0x906a0000", "m0,m8", Ok(())),
        ("0x906a0000", "m0,m8,m16", Err(Skip::Memory)),
        ("0xd82a0000,0x7c642a14", "r3", Err(Skip::WritesUnrecorded)),
        ("0xd82a0000,0x7c642a14", "r3,m0,m8", Ok(())),
        ("0xfc61102a", "-", Err(Skip::WritesUnrecorded)),
        ("0xfc61102a", "f3", Ok(())),
    ];
    for (words, record, want) in rows {
        let text = format!(
            "id\tasm\twords\tinputs\trecord\tmay_end_process\n\
             c\t-\t{words}\tmem=0x0102030405060708,r3=0x1,f1=0x3ff0000000000000\t{record}\t0\n"
        );
        let cases = parse_table(&text).expect("the row parses");
        let start = cases[0].initial(0, MEMORY_BASE);
        let got = skip_reason(&cases[0], &start, &[run, run]);
        assert_eq!(got, want, "{words} recording {record}");
    }
}

#[test]
fn each_converted_set_meets_the_floor_of_its_unit() {
    assert_floor(units(), |unit| {
        let f = floor(unit);
        missing(required(&f), &committed_set(unit), |v| {
            features(&f, unit, v)
        })
    });
}

#[test]
fn a_one_bit_change_to_an_expected_gpr_fails_each_converted_file() {
    assert_one_bit_change_fails(
        units().map(file_name),
        &[("GPR", |v| {
            let ReferenceField::Value { value } = &mut v.expected.state.gpr else {
                panic!("the expected GPRs are a value");
            };
            value[3] ^= 1;
        })],
    );
}

#[test]
fn a_stored_byte_expected_at_its_start_value_fails_each_converted_store_file() {
    let stores: Vec<&str> = MEMORY_UNITS.into_iter().filter(|u| is_store(u)).collect();
    assert_eq!(stores.len(), 28);
    for unit in stores {
        let mut set = committed_set(unit);
        // The first vector whose store changes a data byte, and that byte.
        let found = set.vectors.iter().enumerate().find_map(|(i, v)| {
            let ReferenceField::Value { value } = &v.expected.memory else {
                return None;
            };
            let at = value
                .iter()
                .zip(&v.initial_memory)
                .position(|(a, b)| a != b)?;
            Some((i, at))
        });
        let Some((index, at)) = found else {
            panic!("{unit}: no vector stores a changed byte");
        };
        let vector = &mut set.vectors[index];
        assert!(
            replay_reference(&vector.to_artifact())
                .expect("replays")
                .is_match(),
            "{unit}: the unchanged vector does not match"
        );
        let start = vector.initial_memory[at];
        let ReferenceField::Value { value } = &mut vector.expected.memory else {
            unreachable!("the vector was found by its expected data");
        };
        value[at] = start;
        let replay = replay_reference(&vector.to_artifact()).expect("replays");
        assert!(
            !replay.is_match(),
            "{unit}: byte {at} at its start value still matches"
        );
    }
}

#[test]
fn no_converted_unit_is_pending() {
    assert_pending_lacks(units());
}
