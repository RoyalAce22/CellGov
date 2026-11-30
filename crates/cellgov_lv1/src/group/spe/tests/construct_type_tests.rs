use super::tests::{after_boot_ports, memory, request};
use super::*;
use cellgov_ps3_abi::lv1::spe::LOGICAL_SPE_TYPE_1;

/// The `sc` of the 4.93 kernel's type 0 call
/// [OFW-4.93 lv2_kernel a:0x80000000000356dc].
const TYPE_0_SC: u64 = 0x8000_0000_0003_56dc;

fn refusal_of(spe_type: u64) -> HypercallDisposition {
    let mut r = request();
    r.pc = TYPE_0_SC;
    r.inputs[6] = spe_type;
    construct(
        &r,
        Some("4.93"),
        &memory(Some(5)),
        after_boot_ports(&LogicalSpeState::default()),
        &HeldRegions::default(),
    )
}

fn what(disposition: &HypercallDisposition) -> &'static str {
    match disposition {
        HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput { what, .. }) => what,
        other => panic!("not an unmodelled-input refusal: {other:?}"),
    }
}

/// lv1's handler has no worker above type 2
/// [OFW-4.93 lv1 a:0x31A684-0x31A6B4].
#[test]
fn a_type_with_no_lv1_worker_is_refused_for_the_unread_checks() {
    for spe_type in [3, u64::MAX] {
        assert_eq!(
            what(&refusal_of(spe_type)),
            "a logical SPE construct of a type with no lv1 worker, after checks that are not read",
            "{spe_type}"
        );
    }
}

#[test]
fn a_type_1_call_at_an_uncaptured_address_is_refused_for_its_spe_id() {
    assert_eq!(
        what(&refusal_of(LOGICAL_SPE_TYPE_1)),
        "a logical SPE construct whose spe id no source gives for its address"
    );
}
