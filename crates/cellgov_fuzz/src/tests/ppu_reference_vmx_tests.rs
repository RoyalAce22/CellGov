use super::capture::{captured_probes, convert_units, file_name};
use super::support::{
    assert_changes_fail, assert_files_current, assert_floor, assert_one_bit_change_fails,
    assert_pending_lacks, captured, committed, committed_set, missing, VR, VSCR,
};
use super::vmx::*;
use crate::ppu_reference::ReferenceField;

fn units() -> impl Iterator<Item = &'static str> {
    VMX_UNITS.into_iter().chain(VMX_MEMORY_UNITS)
}

#[test]
fn each_vector_file_is_its_captures_converted() {
    assert_files_current(|| {
        let wanted: Vec<&str> = units().collect();
        let conversion = convert_units(&captured_probes(), &wanted);
        units()
            .map(move |unit| (file_name(unit), vmx_set(unit, &conversion)))
            .chain([
                ("facility_vscr.json".to_owned(), vscr_facility_set()),
                ("facility_vrsave.json".to_owned(), vrsave_facility_set()),
            ])
            .map(|(name, set)| captured(name, set))
    });
}

#[test]
fn each_vector_set_meets_the_floor_of_its_unit() {
    assert_floor(units(), |unit| {
        let floor = vmx_floor(unit);
        missing(vmx_required(floor), &committed_set(unit), |v| {
            vmx_features(floor, unit, v)
        })
    });
}

#[test]
fn a_one_bit_change_to_an_expected_vr_or_vscr_fails_each_vector_file() {
    assert_one_bit_change_fails(
        units()
            .map(file_name)
            .chain(["facility_vscr.json".to_owned()]),
        &[VR, VSCR],
    );
}

#[test]
fn a_changed_expected_vrsave_or_gpr_fails_the_vrsave_facility_file() {
    let set = committed("facility_vrsave.json");
    assert_eq!(set.vectors.len(), 3, "facility_vrsave.json: vector count");
    for vector in &set.vectors {
        assert_changes_fail(
            &vector.name,
            vector,
            &[
                ("VRSAVE", |v| {
                    let ReferenceField::Value { value } = &mut v.expected.state.vrsave else {
                        panic!("the expected VRSAVE is a value");
                    };
                    *value ^= 1;
                }),
                ("r3", |v| {
                    let ReferenceField::Value { value } = &mut v.expected.state.gpr else {
                        panic!("the expected GPRs are a value");
                    };
                    value[3] ^= 1 << 40;
                }),
            ],
        );
    }
}

#[test]
fn a_case_whose_end_rests_on_an_unloaded_vscr_or_whose_vscr_write_is_unread_is_skipped() {
    use super::capture::{skip_reason, Skip, ENTRY_VSCR, MEMORY_BASE};
    use cellgov_testkit::console_cases::{parse_table, Run};
    let run = Run {
        slots: [0; 4],
        xer: 0,
        cr: 0,
        fpscr: 0,
    };
    const SATURATES: &str = "v1=0x01000100_01000100_01000100_01000100";
    const FITS: &str = "v1=0x00010002_00030004_00050006_00070008";
    // mfvscr v4; vpkshss v3,v1,v2; mtvscr v5 then vpkshss then mfvscr v4.
    let rows = [
        ("0x10800604", FITS, "v4", Err(Skip::UnloadedVscr)),
        ("0x1061118e", SATURATES, "v3", Err(Skip::UnloadedVscr)),
        ("0x1061118e", FITS, "v3", Ok(())),
        (
            "0x10002e44,0x1061118e",
            SATURATES,
            "v3",
            Err(Skip::WritesUnrecorded),
        ),
        (
            "0x10002e44,0x1061118e,0x10800604",
            SATURATES,
            "v3,v4",
            Ok(()),
        ),
    ];
    for (words, input, record, want) in rows {
        let text = format!(
            "id\tasm\twords\tinputs\trecord\tmay_end_process\n\
             c\t-\t{words}\t{input},v5=0x10000\t{record}\t0\n"
        );
        let cases = parse_table(&text).expect("the row parses");
        let mut start = cases[0].initial(0, MEMORY_BASE);
        start.vscr = ENTRY_VSCR;
        let got = skip_reason(&cases[0], &start, &[run, run]);
        assert_eq!(got, want, "{words} with {input} recording {record}");
    }
}

#[test]
fn no_vector_unit_of_this_module_is_pending() {
    assert_pending_lacks(units());
}
