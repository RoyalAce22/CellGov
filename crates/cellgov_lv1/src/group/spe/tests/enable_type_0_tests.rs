use super::tests::{held, refused, request};
use super::*;
use crate::group::spe::id_checks::{
    hold_type_0_spes, shadow_pages, shadow_write, status_write, type_0_calls,
};
use crate::group::spe::TransitionNotifier;
use crate::Hypervisor;
use cellgov_ps3_abi::lv1::call::{DESTRUCT_LOGICAL_SPE, SET_SPE_TRANSITION_NOTIFIER};

/// `LV1_WRONG_STATE` (-11) marked for r3 [OFW-4.93 lv1 a:0x2FBE18-0x2FBE38].
const WRONG_STATE_R3: u64 = 0x0000_0001_FFFF_FFF5;

/// `LV1_BUSY` (-9) marked for r4 [OFW-4.93 lv1 a:0x2FBE94-0x2FBEA4].
const BUSY_R3: u64 = 0x0000_0002_FFFF_FFF7;

/// A hypervisor at 4.93 that holds the six type 0 SPEs of the kernel's
/// boot, none enabled.
fn with_type_0_spes() -> Hypervisor {
    let mut hv = held();
    hold_type_0_spes(&mut hv);
    hv
}

/// The disposition of the call `r`, with storage for each shadow page.
fn dispatch(hv: &mut Hypervisor, r: &HypercallRequest) -> HypercallDisposition {
    hv.dispatch_with(r, &shadow_pages())
}

fn answered(r3: u64) -> HypercallDisposition {
    HypercallDisposition::Answered(HypercallAnswer::lv1_status(r3, []))
}

/// The answer that gives the SPE `spe` the physical SPU `spu`: the eight
/// zeros in lv1's order [OFW-4.93 lv1 a:0x2FC138-0x2FC17C], then the
/// status 3 that the 4.93 kernel waits for
/// [OFW-4.93 lv2_kernel a:0x80000000000358e0-0x80000000000358ec].
fn enabled(spe: u64, spu: u64) -> HypercallDisposition {
    let mut answer = HypercallAnswer::lv1_status(0, []);
    let r = request(spe, spu);
    for offset in [0x610, 0x620, 0x800, 0x810, 0xC00, 0x140, 0x148, 0x150] {
        answer.effects.push(shadow_write(&r, spe, offset, 0));
    }
    answer.effects.push(status_write(&r, spe, 3));
    answer.push_change(SpeChange::Enabled(EnabledSpe { spe, spu }));
    HypercallDisposition::Answered(answer)
}

#[test]
fn the_kernels_six_calls_answer_0_and_give_each_spe_the_spu_of_its_loop_index() {
    // The method returns 0 after it gives the SPE its SPU
    // [OFW-4.93 lv1 a:0x2FBE40-0x2FBE88].
    let mut hv = with_type_0_spes();
    let calls = type_0_calls();
    assert_eq!(calls.len(), 6);
    let mut expected = BTreeMap::new();
    for (spu, call) in (0u64..).zip(calls) {
        let d = dispatch(&mut hv, &request(call.id, spu));
        assert_eq!(d, enabled(call.id, spu), "SPU {spu}");
        let HypercallDisposition::Answered(answer) = &d else {
            panic!("SPU {spu}: {d:?}");
        };
        assert_eq!(answer.outputs(), Some([0; 7]), "SPU {spu}");
        expected.insert(call.id, EnabledSpe { spe: call.id, spu });
        assert_eq!(
            hv.groups().spe().enabled().enabled(),
            &expected,
            "SPU {spu}"
        );
    }
}

/// The doubleword at +184 of the SPE `id` of `hv`.
fn flags(hv: &Hypervisor, id: u64) -> Option<u64> {
    let spe = hv.groups().spe().spes().spe(id).expect("a held SPE");
    hv.groups().spe().enabled().flags("4.93", spe)
}

#[test]
fn an_enable_changes_the_flags_that_a_notifier_call_reads_for_that_spe_only() {
    // The type 0 worker's value [OFW-4.93 lv1 a:0x2FB7B8-0x2FB7D8] and the
    // enable method's value [OFW-4.93 lv1 a:0x2FBC98-0x2FBCAC].
    let constructed = Some(0x0001_0000_0000_0000);
    let mut hv = with_type_0_spes();
    let calls = type_0_calls();
    let (first, second) = (calls[0].id, calls[1].id);
    assert_eq!(flags(&hv, first), constructed);
    assert_eq!(dispatch(&mut hv, &request(first, 0)), enabled(first, 0));
    assert_eq!(flags(&hv, first), Some(0x0001_0003_0000_0000));
    assert_eq!(flags(&hv, second), constructed);
    let mut clear = request(first, 0);
    clear.number = SET_SPE_TRANSITION_NOTIFIER;
    let mut cleared = HypercallAnswer::lv1_status(0, []);
    cleared.push_change(SpeChange::NotifierCleared(first));
    assert_eq!(
        dispatch(&mut hv, &clear),
        HypercallDisposition::Answered(cleared)
    );
}

#[test]
fn a_second_call_on_an_enabled_spe_gets_wrong_state_for_each_spu() {
    // The method tests +184 before it reads r4
    // [OFW-4.93 lv1 a:0x2FBDBC-0x2FBDE4].
    let mut hv = with_type_0_spes();
    let id = type_0_calls()[0].id;
    assert_eq!(dispatch(&mut hv, &request(id, 2)), enabled(id, 2));
    let before = hv.clone();
    for spu in [2, 3, 6, u64::MAX] {
        assert_eq!(
            dispatch(&mut hv, &request(id, spu)),
            answered(WRONG_STATE_R3),
            "SPU {spu:#x}"
        );
    }
    assert_eq!(hv, before);
}

#[test]
fn an_spu_that_another_spe_holds_is_busy_until_a_destruct_of_that_spe() {
    // The reservation returns 4 for a held SPU [OFW-4.93 lv1 a:0x3175E8-0x3175FC],
    // and the type 0 teardown gives the SPU back
    // [OFW-4.93 lv1 a:0x2FB4E4] [OFW-4.93 lv1 a:0x317808].
    let mut hv = with_type_0_spes();
    let calls = type_0_calls();
    let (first, second) = (calls[0].id, calls[1].id);
    assert_eq!(dispatch(&mut hv, &request(first, 0)), enabled(first, 0));
    let before = hv.clone();
    assert_eq!(dispatch(&mut hv, &request(second, 0)), answered(BUSY_R3));
    assert_eq!(hv, before);
    let mut destroy = request(first, 0);
    destroy.number = DESTRUCT_LOGICAL_SPE;
    let d = dispatch(&mut hv, &destroy);
    assert!(matches!(d, HypercallDisposition::Answered(_)), "{d:?}");
    assert!(hv.groups().spe().enabled().enabled().is_empty());
    assert_eq!(dispatch(&mut hv, &request(second, 0)), enabled(second, 0));
}

#[test]
fn an_spu_past_the_consoles_six_is_refused() {
    let mut hv = with_type_0_spes();
    let id = type_0_calls()[0].id;
    let before = hv.groups().clone();
    for spu in [6, 7, 1 << 32, u64::MAX] {
        let r = request(id, spu);
        assert_eq!(
            dispatch(&mut hv, &r),
            refused(
                &r,
                "an SPE enable call for a physical SPU that no console boot gave a type 0 SPE"
            ),
            "SPU {spu:#x}"
        );
    }
    assert_eq!(hv.groups(), &before);
}

#[test]
fn a_type_0_spe_with_no_storage_for_its_shadow_page_is_refused() {
    let mut hv = with_type_0_spes();
    let before = hv.groups().clone();
    let r = request(type_0_calls()[0].id, 0);
    assert_eq!(
        hv.dispatch(&r),
        refused(
            &r,
            "an SPE whose shadow page's register copies CellGov holds no storage for"
        )
    );
    assert_eq!(hv.groups(), &before);
}

#[test]
fn a_type_0_spe_is_refused_only_when_its_notifier_takes_an_event_of_the_call() {
    // The method sends the events 2 [OFW-4.93 lv1 a:0x2FBE74-0x2FBE78] and
    // 4 [OFW-4.93 lv1 a:0x2FBD14-0x2FBD34], each only to a notifier whose
    // mask shares a bit with it [OFW-4.93 lv1 a:0x2F9988-0x2F9998].
    let calls = type_0_calls();
    let (id, other) = (calls[0].id, calls[1].id);
    for (mask, sends) in [(0, false), (1, false), (2, true), (4, true), (7, true)] {
        let mut hv = with_type_0_spes();
        let notifier = TransitionNotifier {
            spe: id,
            port: 4,
            mask,
        };
        hv.apply_change_unchecked(SpeChange::NotifierSet(notifier).into());
        let r = request(id, 0);
        let expected = if sends {
            refused(
                &r,
                "an SPE enable call on an SPE whose transition notifier takes an event of the call, which CellGov does not send",
            )
        } else {
            enabled(id, 0)
        };
        assert_eq!(dispatch(&mut hv, &r), expected, "mask {mask}");
        assert_eq!(
            hv.groups().spe().notifiers().notifiers().get(&id),
            Some(&notifier),
            "mask {mask}"
        );
        assert_eq!(
            dispatch(&mut hv, &request(other, 1)),
            enabled(other, 1),
            "mask {mask}"
        );
    }
}
