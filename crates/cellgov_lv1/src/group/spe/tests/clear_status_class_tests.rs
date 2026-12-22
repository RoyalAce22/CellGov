use super::tests::{held, request};
use super::*;
use cellgov_ps3_abi::lv1::ppe::game_os_logical_ppe_id;

#[test]
fn the_logical_ppe_id_gets_no_entry_for_each_class_and_keeps_the_state() {
    // The logical PPE is an entry of the partition's object table whose
    // class doubleword at +48 is not the SPE class. So it fails the
    // handler's class step [OFW-4.93 lv1 a:0x2FE118-0x2FE120], which returns
    // `LV1_NO_ENTRY` marked for r3 [OFW-4.93 lv1 a:0x2FE128-0x2FE134].
    let mut hv = held();
    let ppe_id = game_os_logical_ppe_id("4.93").expect("the logical PPE id");
    assert!(hv.groups().spe().spes().spe(ppe_id).is_none());
    for class in 0..3 {
        let before = hv.clone();
        let d = hv.dispatch(&request(ppe_id, class, u64::MAX));
        assert_eq!(
            d,
            HypercallDisposition::Answered(HypercallAnswer::lv1_status(0x0000_0001_FFFF_FFFA, [])),
            "class {class}"
        );
        assert_eq!(hv, before, "class {class}");
    }
}
