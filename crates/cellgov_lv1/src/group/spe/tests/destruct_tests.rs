use super::*;
use crate::group::spe::{
    id_checks, EnabledSpe, EnabledSpeState, InterruptMask, LogicalSpe, RunTimeout, SpeSlbEntry,
    TransitionNotifier,
};
use crate::{
    answered_numbers, EventReceivePort, Hypervisor, IrqStateBitmapKey, IrqStateBitmapRegistration,
    StatusShadowWrite,
};
use cellgov_event::UnitId;
use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::lv1::spe::{game_os_spe_call, GameOsSpeCall};
use cellgov_time::GuestTicks;

/// The 4.93 kernel's boot SPE construct
/// [OFW-4.93 lv2_kernel a:0x800000000004f188], with the ids that the
/// capture `lv2_logical_spe_object` reads.
pub(super) fn boot_spe() -> &'static GameOsSpeCall {
    game_os_spe_call("4.93", 0x8000_0000_0004_f188).expect("the boot SPE's ids")
}

/// The kernel's call with `spe_id` in r3, at the 4.93 kernel's `sc` of
/// hypercall 54 [OFW-4.93 lv2_kernel a:0x8000000000035D90-0x8000000000035D98].
pub(super) fn request(spe_id: u64) -> HypercallRequest {
    HypercallRequest {
        unit: UnitId::new(1),
        number: DESTRUCT_LOGICAL_SPE,
        inputs: [spe_id, 0, 0, 0, 0, 0, 0, 0],
        pc: 0x8000_0000_0003_5d98,
        lr: 0,
        thread: Some(1),
        problem_state: false,
        tick: GuestTicks::new(63_190),
        time_base: 0,
    }
}

fn refused(r: &HypercallRequest, what: &'static str) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
        number: DESTRUCT_LOGICAL_SPE,
        unit: r.unit,
        pc: r.pc,
        what: unmodelled(what),
    })
}

fn no_entry() -> HypercallDisposition {
    HypercallDisposition::Answered(HypercallAnswer::lv1_status(0x0000_0001_FFFF_FFFA, []))
}

/// A hypervisor at 4.93 that holds the boot SPE, its outlets, and each
/// boot object below them.
pub(super) fn held() -> Hypervisor {
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    let top = boot_spe().outlets.into_iter().max().expect("an outlet");
    hv.hold_boot_objects_below(boot_spe().id.max(top) + 1);
    hv
}

/// lv1's answer for the boot SPE when no outlet is connected. The answer
/// sets r3 to 0 and clears r4 to r10. lv1 then removes the SPE, releases
/// its id, and removes the outlets of classes 0, 1 and 2
/// [OFW-4.93 lv1 a:0x2FB168-0x2FB194].
pub(super) fn destructed() -> HypercallAnswer {
    let mut answer = HypercallAnswer::lv1_status(0, []);
    answer.push_change(SpeChange::Destructed(boot_spe().id));
    answer.push_change(InterruptChange::IdReleased(boot_spe().id));
    for outlet in boot_spe().outlets {
        answer.push_change(InterruptChange::OutletDestructed(outlet));
    }
    answer
}

#[test]
fn a_held_type_1_spe_answers_0_with_its_removal_and_its_outlets_removal_in_lv1s_order() {
    let mut hv = held();
    let d = hv.dispatch(&request(boot_spe().id));
    let HypercallDisposition::Answered(answer) = &d else {
        panic!("{d:?}");
    };
    assert_eq!(answer.r3, 0);
    assert_eq!(answer.outputs(), Some([0; 7]));
    assert_eq!(d, HypercallDisposition::Answered(destructed()));
}

#[test]
fn the_dispatched_call_removes_the_spe_and_its_outlets_and_releases_their_ids() {
    let mut hv = held();
    let id = boot_spe().id;
    hv.apply_change_unchecked(SpeChange::RunTimeoutSet(RunTimeout { spe: id, limit: 9 }).into());
    for class in 0..3 {
        let mask = InterruptMask {
            spe: id,
            class,
            mask: 1,
        };
        hv.apply_change_unchecked(SpeChange::InterruptMaskSet(mask).into());
    }
    hv.dispatch(&request(id));
    let spe = hv.groups().spe();
    assert!(spe.spes().spe(id).is_none());
    assert!(spe.timeouts().timeouts().is_empty());
    assert!(spe.masks().masks().is_empty());
    let ports = hv.event_receive_ports();
    assert!(ports.is_released(id));
    for outlet in boot_spe().outlets {
        assert!(ports.outlet(outlet).is_none(), "outlet {outlet}");
        assert!(ports.is_released(outlet), "outlet {outlet}");
    }
}

#[test]
fn the_run_timeout_masks_and_slb_entries_of_another_spe_are_kept_by_a_destruct() {
    let mut hv = held();
    let id = boot_spe().id;
    let other = LogicalSpe {
        id: id + 100,
        spe_type: 1,
        vas_id: 2,
        area: 0x0000_4c00_0038_0000,
        shadow: 0x0000_3000_0000_7000,
        shadow_real: 0x1100_1000,
    };
    let other_timeout = RunTimeout {
        spe: other.id,
        limit: 7,
    };
    let other_mask = InterruptMask {
        spe: other.id,
        class: 1,
        mask: 2,
    };
    let other_slb_entry = SpeSlbEntry {
        spe: other.id,
        index: 3,
        esid: 5,
        vsid: 6,
    };
    let slb_entry = SpeSlbEntry {
        spe: id,
        index: 3,
        esid: 0x3800_0000,
        vsid: 0x400,
    };
    hv.apply_change_unchecked(SpeChange::SlbEntrySet(slb_entry).into());
    hv.apply_change_unchecked(SpeChange::SlbEntrySet(other_slb_entry).into());
    hv.apply_change_unchecked(SpeChange::Constructed(other).into());
    hv.apply_change_unchecked(SpeChange::RunTimeoutSet(other_timeout).into());
    hv.apply_change_unchecked(SpeChange::InterruptMaskSet(other_mask).into());
    hv.apply_change_unchecked(SpeChange::RunTimeoutSet(RunTimeout { spe: id, limit: 9 }).into());
    for class in 0..3 {
        let mask = InterruptMask {
            spe: id,
            class,
            mask: 1,
        };
        hv.apply_change_unchecked(SpeChange::InterruptMaskSet(mask).into());
    }
    let d = hv.dispatch(&request(id));
    assert!(matches!(d, HypercallDisposition::Answered(_)), "{d:?}");
    let spe = hv.groups().spe();
    assert!(spe.spes().spe(id).is_none());
    assert_eq!(spe.spes().spe(other.id), Some(&other));
    assert_eq!(
        spe.timeouts().timeouts(),
        &std::collections::BTreeMap::from([(other.id, other_timeout)])
    );
    assert_eq!(
        spe.masks().masks(),
        &std::collections::BTreeMap::from([((other.id, 1), other_mask)])
    );
    assert_eq!(
        spe.slb().entries(),
        &std::collections::BTreeMap::from([((other.id, 3), other_slb_entry)])
    );
}

#[test]
fn a_second_call_on_the_destroyed_spe_or_its_outlet_gets_no_entry() {
    // A second call finds the id released, which fails the handler's object
    // step [OFW-4.93 lv1 a:0x2FD7C4-0x2FD7E8]; so does a call on one of the
    // destroyed outlets.
    let mut hv = held();
    hv.dispatch(&request(boot_spe().id));
    let before = hv.clone();
    assert_eq!(hv.dispatch(&request(boot_spe().id)), no_entry());
    assert_eq!(hv.dispatch(&request(boot_spe().outlets[2])), no_entry());
    assert_eq!(hv, before);
}

#[test]
fn a_connected_outlet_has_its_plugs_bit_cleared_before_its_removal() {
    const BITMAP: u64 = 0x0036_9200;
    const PLUG: u8 = 9;
    const PLUG_BIT: u64 = 1 << 54;
    // lv1's outlet destroy clears the plug's bit of a connected outlet
    // [OFW-4.93 lv1 a:0x2DFECC], as hypercall 121 does.
    let key = IrqStateBitmapKey {
        ppe_id: 1,
        thread: 1,
    };
    let outlet = boot_spe().outlets[1];
    let mut hv = held();
    let changes = [
        InterruptChange::BitmapRegistered(IrqStateBitmapRegistration {
            key,
            lpar_address: BITMAP,
        }),
        InterruptChange::OutletPlugConnect(EventReceivePort {
            id: outlet,
            connection: Some(key),
            plug: PLUG,
        }),
        InterruptChange::StatusShadow(StatusShadowWrite {
            key,
            index: 0,
            value: PLUG_BIT | 1,
        }),
    ];
    for change in changes {
        hv.apply_change_unchecked(change.into());
    }
    let storage = GuestMemory::new(0x0037_0000);
    let d = hv.dispatch_with(&request(boot_spe().id), &storage);
    let HypercallDisposition::Answered(answer) = &d else {
        panic!("{d:?}");
    };
    assert_eq!(answer.r3, 0);
    assert_eq!(hv.irq_state_bitmaps().shadow(key)[0], 1);
    assert!(hv.event_receive_ports().is_released(outlet));
    assert_ne!(answer, &destructed());
    let at = |change: InterruptChange| {
        let change = StateChange::from(change);
        answer.changes.iter().position(|c| *c == change)
    };
    let write = StatusShadowWrite {
        key,
        index: 0,
        value: 1,
    };
    let cleared = at(InterruptChange::StatusShadow(write)).expect("the plug's clear");
    let removed = at(InterruptChange::OutletDestructed(outlet)).expect("the outlet's removal");
    assert!(
        cleared < removed,
        "clear at {cleared}, removal at {removed}"
    );
}

#[test]
fn two_outlets_on_one_threads_plugs_both_have_their_bits_cleared() {
    const BITMAP: u64 = 0x0036_9200;
    // lv1 destroys the outlets one after another
    // [OFW-4.93 lv1 a:0x2FB17C-0x2FB194], so the second clear keeps the bit
    // that the first one cleared in their shared status doubleword.
    let key = IrqStateBitmapKey {
        ppe_id: 1,
        thread: 1,
    };
    let mut hv = held();
    hv.apply_change_unchecked(
        InterruptChange::BitmapRegistered(IrqStateBitmapRegistration {
            key,
            lpar_address: BITMAP,
        })
        .into(),
    );
    for (outlet, plug) in [(boot_spe().outlets[0], 9), (boot_spe().outlets[1], 10)] {
        let connected = EventReceivePort {
            id: outlet,
            connection: Some(key),
            plug,
        };
        hv.apply_change_unchecked(InterruptChange::OutletPlugConnect(connected).into());
    }
    let shadow = StatusShadowWrite {
        key,
        index: 0,
        value: (1 << 54) | (1 << 53) | 1,
    };
    hv.apply_change_unchecked(InterruptChange::StatusShadow(shadow).into());
    let storage = GuestMemory::new(0x0037_0000);
    let d = hv.dispatch_with(&request(boot_spe().id), &storage);
    let HypercallDisposition::Answered(answer) = &d else {
        panic!("{d:?}");
    };
    assert_eq!(hv.irq_state_bitmaps().shadow(key)[0], 1);
    let last_write = answer.effects.iter().rev().find_map(|effect| match effect {
        cellgov_effects::Effect::SharedWriteIntent { range, bytes, .. }
            if range.start().raw() == BITMAP =>
        {
            Some(bytes.bytes().to_vec())
        }
        _ => None,
    });
    assert_eq!(last_write, Some(1u64.to_be_bytes().to_vec()));
}

#[test]
fn an_id_of_a_port_an_outlet_an_address_space_or_a_released_id_gets_no_entry() {
    id_checks::assert_non_spe_ids_get_no_entry(held, request, false);
}

#[test]
fn an_id_that_names_no_held_object_is_refused() {
    id_checks::assert_unheld_id_refused(
        held,
        request,
        "an SPE destruct call whose spe id names no object CellGov holds",
    );
}

#[test]
fn a_type_2_spe_is_refused() {
    id_checks::assert_spe_type_refused(
        held,
        request,
        2,
        "an SPE destruct call on an SPE whose type's teardown no read gives",
    );
}

#[test]
fn a_type_0_spe_answers_0_with_a_type_1_spes_removals_and_an_enabled_one_clears_its_status() {
    // The type 0 teardown writes the status 0, drops the notifier's port,
    // destroys the regions and gives back the SPU
    // [OFW-4.93 lv1 a:0x2FB454-0x2FB4E4]. The destroy
    // method around it is the one of a type 1 SPE.
    let call = id_checks::type_0_calls()[2];
    let rows = [(false, false), (false, true), (true, false), (true, true)];
    for (enabled, notified) in rows {
        let row = format!("enabled {enabled}, notified {notified}");
        let mut hv = held();
        id_checks::hold_type_0_spes(&mut hv);
        if enabled {
            let spu = EnabledSpe {
                spe: call.id,
                spu: 2,
            };
            hv.apply_change_unchecked(SpeChange::Enabled(spu).into());
        }
        if notified {
            let notifier = TransitionNotifier {
                spe: call.id,
                port: 4,
                mask: 7,
            };
            hv.apply_change_unchecked(SpeChange::NotifierSet(notifier).into());
        }
        let mut expected = HypercallAnswer::lv1_status(0, []);
        if enabled {
            let cleared = id_checks::status_write(&request(call.id), call.id, 0);
            expected.effects.push(cleared);
        }
        if notified {
            expected.push_change(SpeChange::NotifierCleared(call.id));
        }
        expected.push_change(SpeChange::Destructed(call.id));
        expected.push_change(InterruptChange::IdReleased(call.id));
        for outlet in call.outlets {
            expected.push_change(InterruptChange::OutletDestructed(outlet));
        }
        assert_eq!(
            hv.dispatch_with(&request(call.id), &id_checks::shadow_pages()),
            HypercallDisposition::Answered(expected),
            "{row}"
        );
        let spe = hv.groups().spe();
        assert!(spe.spes().spe(call.id).is_none(), "{row}");
        assert!(spe.notifiers().notifiers().is_empty(), "{row}");
        assert_eq!(spe.enabled(), &EnabledSpeState::default(), "{row}");
    }
}

#[test]
fn a_firmware_whose_handler_is_not_read_is_refused() {
    let what = "an SPE destruct call at a firmware whose lv1 handler is not read";
    let r = request(boot_spe().id);
    let hv = held();
    let state = PlugState {
        spaces: hv.address_spaces(),
        spes: hv.groups().spe().spes(),
        bitmaps: hv.irq_state_bitmaps(),
        ports: hv.event_receive_ports(),
        storage: &GuestMemory::new(0),
    };
    for firmware in [None, Some("4.92"), Some("3.55")] {
        assert_eq!(
            destruct(&r, firmware, &state, hv.groups().spe()),
            refused(&r, what),
            "{firmware:?}"
        );
    }
}

/// The handler reads only r3 [OFW-4.93 lv1 a:0x2FD684-0x2FD6A4].
#[test]
fn r4_to_r10_do_not_change_the_answer() {
    let mut r = request(boot_spe().id);
    r.inputs[1..].copy_from_slice(&[u64::MAX, 1, 2, 3, 4, 5, 1 << 63]);
    assert_eq!(
        held().dispatch(&r),
        HypercallDisposition::Answered(destructed())
    );
}

#[test]
fn the_hypervisor_dispatches_54_to_the_spe_group() {
    assert!(answered_numbers().contains(&DESTRUCT_LOGICAL_SPE));
}
