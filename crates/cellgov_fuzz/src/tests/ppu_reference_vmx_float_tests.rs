use super::capture::{captured_probes, convert_units, file_name};
use super::support::{
    assert_files_current, assert_floor, assert_one_bit_change_fails, captured, committed_set,
    fixtures, VR, VSCR,
};
use super::vmx::{mnemonic, vscr_before};
use super::vmx_float::*;
use crate::ppu_reference::ReferenceField;

#[test]
fn each_vector_float_file_is_its_captures_converted() {
    assert_files_current(|| {
        let conversion = convert_units(&captured_probes(), &VMX_FLOAT_UNITS);
        VMX_FLOAT_UNITS
            .into_iter()
            .map(move |unit| captured(file_name(unit), vmx_float_set(unit, &conversion)))
    });
}

#[test]
fn each_vector_float_set_meets_the_floor_of_its_unit() {
    assert_floor(VMX_FLOAT_UNITS, |unit| {
        float_missing(unit, &committed_set(unit))
    });
}

#[test]
fn a_one_bit_change_to_an_expected_vr_or_vscr_fails_each_vector_float_file() {
    assert_one_bit_change_fails(VMX_FLOAT_UNITS.into_iter().map(file_name), &[VR, VSCR]);
}

#[test]
fn the_vscr_an_mtvscr_loads_is_the_splat_an_earlier_vspltisw_wrote() {
    let set = committed_set("vnmsubfp");
    let v = set
        .vectors
        .iter()
        .find(|v| v.name == "ppu_vmx_gap_edges-vnmsubfp_keeps_sat")
        .expect("the vector that loads the VSCR from a vspltisw");
    let at = v
        .words
        .iter()
        .position(|&w| mnemonic(w).as_deref() == Some("vnmsubfp"))
        .expect("a vnmsubfp word");
    // vnmsubfp leaves the VSCR alone, so the console's read-back is the
    // VSCR the mtvscr loaded: SAT set, NJ clear.
    let ReferenceField::Value { value } = &v.expected.state.vscr else {
        panic!("the expected VSCR is a value");
    };
    assert_eq!(*value, 1);
    assert_eq!(vscr_before(v, at), *value);
}

#[test]
fn a_record_compare_that_leaves_the_seeded_cr6_shows_no_cr6_outcome() {
    let mut set = committed_set("vcmpeqfp");
    assert!(
        !float_missing("vcmpeqfp", &set).contains(&"cr6:mixed".to_owned()),
        "vcmpeqfp: the committed set shows no mixed outcome"
    );
    let mut changed = 0;
    for v in &mut set.vectors {
        let seed = v.initial_state.cr;
        let ReferenceField::Value { value } = &mut v.expected.state.cr else {
            panic!("the expected CR is a value");
        };
        // Only a record compare with a mixed outcome ends with CR6 zero.
        if (*value >> 4) & 0xf == 0 {
            *value |= seed & 0xf0;
            changed += 1;
        }
    }
    assert!(
        changed > 0,
        "vcmpeqfp: no record compare ends with CR6 zero"
    );
    assert!(float_missing("vcmpeqfp", &set).contains(&"cr6:mixed".to_owned()));
}

#[test]
fn the_pending_list_is_empty() {
    let pending =
        std::fs::read_to_string(fixtures().join("pending.txt")).expect("pending.txt reads");
    let listed: Vec<&str> = pending
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    assert!(listed.is_empty(), "still pending: {listed:?}");
}
