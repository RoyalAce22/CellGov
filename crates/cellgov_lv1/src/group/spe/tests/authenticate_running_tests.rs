//! What the other hypercalls answer for a type 1 SPE that runs a request.

use super::tests::{boot_spe, held, request, BLOCK};
use super::*;
use crate::group::spe::id_checks::shadow_pages;
use crate::group::spe::shadow::{region_page, SpeRegionPage};
use crate::Hypervisor;
use cellgov_ps3_abi::lv1::call::{
    CLEAR_SPE_INTERRUPT_STATUS, DESTRUCT_LOGICAL_SPE, DISABLE_SPE_EXECUTION_LOCKED,
    GET_SPE_INTERRUPT_STATUS, LOGICAL_SPU_SET_RUN_TIMEOUT, SET_SPE_INTERRUPT_MASK,
};

/// A 4.93 hypervisor whose boot SPE runs a request.
fn running() -> Hypervisor {
    let mut hv = held();
    let started = hv.dispatch_with(&request(boot_spe().id), &shadow_pages());
    assert!(
        matches!(started, HypercallDisposition::Answered(_)),
        "{started:?}"
    );
    hv
}

/// The call `number` on the boot SPE with `inputs` from r4.
fn call(number: u64, inputs: [u64; 2]) -> HypercallRequest {
    let mut r = request(boot_spe().id);
    r.number = number;
    r.inputs = [boot_spe().id, inputs[0], inputs[1], 0, 0, 0, 0, 0];
    r
}

#[test]
fn a_call_that_needs_the_physical_spu_of_a_running_spe_is_refused() {
    let rows = [
        (
            DISABLE_SPE_EXECUTION_LOCKED,
            "an SPE execution disable on an SPE that runs a request, whose SPU_Status word lv1 copies to the shadow page and no source gives",
        ),
        (
            DESTRUCT_LOGICAL_SPE,
            "an SPE destruct call on an SPE that runs a request, whose end CellGov does not model",
        ),
        (
            SET_SPE_INTERRUPT_MASK,
            "an SPE interrupt mask call on an SPE that runs a request, whose physical SPU CellGov does not hold",
        ),
    ];
    for (number, what) in rows {
        let mut hv = running();
        let before = hv.groups().clone();
        let r = call(number, [0, 1]);
        let d = hv.dispatch_with(&r, &shadow_pages());
        assert_eq!(d, refuse(&r, what), "hypercall {number}");
        assert_eq!(hv.groups(), &before, "hypercall {number}");
    }
    // The tests of these two calls hold the text of their refusals. A
    // refusal carries no effect.
    for number in [CLEAR_SPE_INTERRUPT_STATUS, GET_SPE_INTERRUPT_STATUS] {
        let mut hv = running();
        let before = hv.groups().clone();
        let d = hv.dispatch_with(&call(number, [0, 1]), &shadow_pages());
        assert!(
            matches!(d, HypercallDisposition::Refused(_)),
            "hypercall {number}: {d:?}"
        );
        assert_eq!(hv.groups(), &before, "hypercall {number}");
    }
}

#[test]
fn a_running_spe_gets_the_status_of_the_first_check_that_fails() {
    // The worker of hypercall 61 checks the class before it reads r3
    // [OFW-4.93 lv1 a:0x2FE340]. A second request on the SPE gets
    // `LV1_WRONG_STATE` [OFW-4.93 lv1 a:0x3156F0-0x315700]
    // [OFW-4.93 lv1 a:0x315738-0x31575C], and so does the method of hypercall
    // 138 for a started SPE [OFW-4.93 lv1 a:0x31568C-0x3156AC].
    let rows = [
        (SET_SPE_INTERRUPT_MASK, [3, 0], 0x2_FFFF_FFEF),
        (
            AUTHENTICATE_PROGRAM_SEGMENT,
            [BLOCK + 0x100, 2],
            0x1_FFFF_FFF5,
        ),
        (LOGICAL_SPU_SET_RUN_TIMEOUT, [5, 0], 0x1_FFFF_FFF5),
    ];
    for (number, inputs, r3) in rows {
        let mut hv = running();
        let before = hv.clone();
        let d = hv.dispatch_with(&call(number, inputs), &shadow_pages());
        assert_eq!(d, status(r3), "hypercall {number}");
        assert_eq!(hv, before, "hypercall {number}");
    }
}

#[test]
fn a_page_in_the_area_of_a_running_spe_is_refused() {
    let hv = running();
    let group = hv.groups().spe();
    let spe = group.spes().spe(boot_spe().id).expect("the boot SPE");
    assert_eq!(
        region_page("4.93", group, spe.area + 0x4_0000, 12, 0),
        Some(SpeRegionPage::Refused(
            "a valid entry whose page lies in the area of an SPE that runs a request, \
             whose physical SPU CellGov does not hold"
        ))
    );
}
