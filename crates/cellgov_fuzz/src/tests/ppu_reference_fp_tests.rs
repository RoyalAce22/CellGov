use super::capture::{captured_probes, convert_units, file_name};
use super::fp::*;
use super::support::{
    assert_files_current, assert_floor, assert_one_bit_change_fails, assert_pending_lacks,
    captured, committed_set, missing,
};
use crate::ppu_reference::ReferenceField;

#[test]
fn each_floating_point_file_is_its_captures_converted() {
    assert_files_current(|| {
        let conversion = convert_units(&captured_probes(), &FP_UNITS);
        FP_UNITS
            .into_iter()
            .map(move |unit| (file_name(unit), fp_set(unit, &conversion)))
            .chain([("facility_fpscr.json".to_owned(), fpscr_facility_set())])
            .map(|(name, set)| captured(name, set))
    });
}

#[test]
fn each_floating_point_set_meets_the_floor_of_its_unit() {
    assert_floor(FP_UNITS, |unit| {
        let floor = fp_floor(unit);
        missing(fp_required(&floor), &committed_set(unit), |v| {
            fp_features(&floor, unit, v)
        })
    });
}

#[test]
fn a_status_bit_another_word_sets_is_not_credited_to_the_unit() {
    assert!(
        super::capture::reference_has_captures(),
        "no PPU probe has a capture under the reference profile"
    );
    let conversion = convert_units(&captured_probes(), &["fadd"]);
    let name = "ppu_mcrfs_ox-overflow-vxsnan-then-mcrfs0";
    let vector = conversion.candidates["fadd"]
        .iter()
        .find(|v| v.name == name)
        .unwrap_or_else(|| panic!("{name} is a fadd candidate"));
    assert!(vector.words.len() > 1, "{name} has several words");
    let shown = fp_features(&fp_floor("fadd"), "fadd", vector);
    assert!(
        !shown.contains("sets:vxsnan"),
        "{name} credits fadd with the VXSNAN that mtfsb1 set: {shown:?}"
    );
}

#[test]
fn a_one_bit_change_to_an_expected_fpr_cr_or_fpscr_fails_each_floating_point_file() {
    assert_one_bit_change_fails(
        FP_UNITS.into_iter().map(file_name),
        &[
            ("FRT", |v| {
                let frt = ((v.words[0] >> 21) & 31) as usize;
                let ReferenceField::Value { value } = &mut v.expected.state.fpr else {
                    panic!("the expected FPRs are a value");
                };
                value[frt] ^= 1;
            }),
            ("CR", |v| {
                let ReferenceField::Value { value } = &mut v.expected.state.cr else {
                    panic!("the expected CR is a value");
                };
                *value ^= 1;
            }),
            ("FPSCR", |v| {
                let ReferenceField::Value { value } = &mut v.expected.state.fpscr else {
                    panic!("the expected FPSCR is a value");
                };
                *value ^= 0x0000_0008;
            }),
        ],
    );
}

#[test]
fn no_floating_point_unit_is_pending() {
    assert_pending_lacks(FP_UNITS);
}
