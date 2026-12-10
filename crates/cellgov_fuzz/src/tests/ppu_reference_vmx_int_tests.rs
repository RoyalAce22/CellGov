use super::capture::{captured_probes, convert_units, file_name};
use super::support::{
    assert_files_current, assert_floor, assert_one_bit_change_fails, assert_pending_lacks,
    captured, committed_set, VR, VSCR,
};
use super::vmx_int::*;

#[test]
fn each_vector_integer_file_is_its_captures_converted() {
    assert_files_current(|| {
        let conversion = convert_units(&captured_probes(), &VMX_INT_UNITS);
        VMX_INT_UNITS
            .into_iter()
            .map(move |unit| captured(file_name(unit), vmx_int_set(unit, &conversion)))
    });
}

#[test]
fn each_vector_integer_set_meets_the_floor_of_its_unit() {
    assert_floor(VMX_INT_UNITS, |unit| {
        int_missing(unit, &committed_set(unit))
    });
}

#[test]
fn a_one_bit_change_to_an_expected_vr_or_vscr_fails_each_vector_integer_file() {
    assert_one_bit_change_fails(VMX_INT_UNITS.into_iter().map(file_name), &[VR, VSCR]);
}

#[test]
fn no_vector_integer_unit_is_pending() {
    assert_pending_lacks(VMX_INT_UNITS);
}
