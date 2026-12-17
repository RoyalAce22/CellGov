use super::tests::peek_field;
use super::*;
use crate::lv1::memory::{region_address, REGION_SIZE_EXP_SHIFT};

/// The size exponent of a type 0 SPE's area: 512 KB.
const AREA_EXP: u32 = 19;

/// The size of a type 0 SPE's second area: 4 KB, from the page shift 12
/// in r7 of the kernel's call [OFW-4.93 lv2_kernel a:0x80000000000356b4].
const SECOND_AREA_BYTES: u64 = 0x1000;

fn captured(field: &str) -> u64 {
    peek_field(LOGICAL_SPE_TYPE_0_CAPTURE, "type_0_objects.tsv", field)
}

fn type_0_calls() -> Vec<&'static GameOsSpeCall> {
    game_os_spe_calls_at("4.93", 0x8000_0000_0003_56dc).collect()
}

/// The stock TOC slot holds the array's address
/// [OFW-4.93 lv2_kernel a:0x8000000000348bc8], and the word at +0 is
/// `bi.spun`, the count of the kernel's loop
/// [OFW-4.93 lv2_kernel a:0x8000000000038794-0x80000000000387c8].
#[test]
fn each_type_0_call_has_the_captured_spe_id_in_loop_order() {
    assert_eq!(captured("array"), 0x8000_0000_003d_e0c8, "stock slot");
    let calls = type_0_calls();
    assert!(!calls.is_empty());
    assert_eq!(calls.len() as u64, captured("counts") >> 32, "bi.spun");
    for (n, call) in calls.iter().enumerate() {
        assert_eq!(call.spe_type, LOGICAL_SPE_TYPE_0);
        assert_eq!(call.id, captured(&format!("spe_{n}_id")), "SPE {n}");
        assert_eq!(
            captured(&format!("spe_{n}_index")) >> 32,
            n as u64,
            "SPE {n}: the loop's index"
        );
    }
}

/// The kernel keeps the outlet id of each class that `get_spe_irq_outlet`
/// returns [OFW-4.93 lv2_kernel a:0x8000000000035770-0x800000000003579c].
#[test]
fn each_type_0_calls_outlets_have_the_captured_ids_after_its_spe_id() {
    let calls = type_0_calls();
    assert!(!calls.is_empty());
    assert_eq!(calls.len() as u64, captured("counts") >> 32, "bi.spun");
    for (n, call) in calls.iter().enumerate() {
        let captured_outlets = [0, 1, 2].map(|class| captured(&format!("spe_{n}_outlet_{class}")));
        assert_eq!(call.outlets, captured_outlets, "SPE {n}");
        assert_eq!(
            call.outlets,
            [call.id + 1, call.id + 2, call.id + 3],
            "SPE {n}"
        );
    }
}

#[test]
fn each_type_0_area_takes_a_counter_value_and_its_second_area_the_next() {
    let calls = type_0_calls();
    assert!(!calls.is_empty());
    assert_eq!(calls.len() as u64, captured("counts") >> 32, "bi.spun");
    for n in 0..calls.len() {
        let area = captured(&format!("spe_{n}_area"));
        assert_eq!(
            area >> REGION_SIZE_EXP_SHIFT,
            u64::from(AREA_EXP),
            "SPE {n}"
        );
        let counter = (area & ((1 << REGION_SIZE_EXP_SHIFT) - 1)) >> AREA_EXP;
        assert_eq!(region_address(LOGICAL_SPE_AREA_SIZE, counter), Some(area));
        assert_eq!(
            region_address(SECOND_AREA_BYTES, counter + 1),
            Some(captured(&format!("spe_{n}_shadow"))),
            "SPE {n}: the second area"
        );
        assert_eq!(captured(&format!("spe_{n}_r7")), 0, "SPE {n}: r7");
    }
}

#[test]
fn the_first_type_0_spes_problem_and_priv2_addresses_are_the_type_1_offsets() {
    let area = captured("spe_0_area");
    assert_eq!(captured("spe_0_problem"), area + LOGICAL_SPE_PROBLEM_OFFSET);
    assert_eq!(captured("spe_0_priv2"), area + LOGICAL_SPE_PRIV2_OFFSET);
}
