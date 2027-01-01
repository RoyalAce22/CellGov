use super::*;
use crate::group::interrupt::bitmap::{IrqStateBitmapRegistration, StatusShadowWrite};
use crate::group::interrupt::pause::PausedThread;
use crate::{
    CallerTranslation, ExternalDelivery, ExternalRaise, Hypervisor, RunningThread, RunningThreads,
    SavedMsrs, ThreadInterrupt, ThreadResume,
};
use cellgov_event::UnitId;
use cellgov_mem::{ByteRange, GuestAddr};
use cellgov_ps3_abi::lv1::interrupt::IRQ_MASK_OFFSET;
use cellgov_time::GuestTicks;

/// The logical PPE id of the 4.93 GameOS partition, `bi.pu` at PU index 0.
const PPE_ID: u64 = 1;

/// The `sc` of the kernel's mask update for a record whose state is 3
/// [OFW-4.93 lv2_kernel a:0x800000000000807c].
const MASK_UPDATE_SC: u64 = 0x8000_0000_0000_807c;

/// The bitmap that each named thread registers, in the real mode region.
const BITMAP: u64 = 0x0036_9200;

/// A bit of status doubleword 0, and another one.
const BIT: u64 = 1 << 54;
const OTHER_BIT: u64 = 1 << 53;

/// The kernel's MSR with EE set: SF, EE, IR, DR and RI.
const EE_SET_MSR: u64 = 0x8000_0000_0000_8032;
/// The same MSR with EE clear.
const EE_CLEAR_MSR: u64 = 0x8000_0000_0000_0032;

/// lv1's raise clears bits 48 to 63 of [`EE_SET_MSR`] and keeps SF
/// [OFW-4.93 lv1 a:0x18FC-0x1910], and enters 0x500
/// [OFW-4.93 lv1 a:0x2C3DB8].
const DELIVERY: ExternalRaise = ExternalRaise::Deliver(ExternalDelivery {
    vector: 0x500,
    msr: 0x8000_0000_0000_0000,
});

fn key(thread: u8) -> IrqStateBitmapKey {
    IrqStateBitmapKey {
        ppe_id: PPE_ID,
        thread,
    }
}

/// The mask update that the other thread makes for `thread`.
fn update_of(thread: u8) -> HypercallRequest {
    HypercallRequest {
        unit: UnitId::new(1),
        number: DID_UPDATE_INTERRUPT_MASK,
        inputs: [PPE_ID, u64::from(thread), 0, 0, 0, 0, 0, 0],
        pc: MASK_UPDATE_SC,
        lr: 0,
        thread: Some(1 - thread),
        problem_state: false,
        tick: GuestTicks::ZERO,
        time_base: 0,
    }
}

/// A 4.93 hypervisor in which `thread` registered [`BITMAP`] and its
/// shadow holds `shadow` in doubleword 0.
fn hypervisor(thread: u8, shadow: u64) -> Hypervisor {
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    let registration = IrqStateBitmapRegistration {
        key: key(thread),
        lpar_address: BITMAP,
    };
    hv.apply_change_unchecked(InterruptChange::BitmapRegistered(registration).into());
    let write = StatusShadowWrite {
        key: key(thread),
        index: 0,
        value: shadow,
    };
    hv.apply_change_unchecked(InterruptChange::StatusShadow(write).into());
    hv
}

/// Storage whose [`BITMAP`] holds `mask` in mask doubleword 0.
fn storage(mask: u64) -> GuestMemory {
    let mut storage = GuestMemory::new(0x0037_0000);
    let address = GuestAddr::new(BITMAP + IRQ_MASK_OFFSET);
    let range = ByteRange::new(address, 8).expect("the mask doubleword");
    storage
        .apply_commit(range, &mask.to_be_bytes())
        .expect("the mask write");
    storage
}

/// The disposition of `r` when both threads saved `msr` at their `sc`.
fn dispatch(
    hv: &mut Hypervisor,
    r: &HypercallRequest,
    storage: &GuestMemory,
    msr: u64,
    running: &RunningThreads,
) -> HypercallDisposition {
    let msrs = SavedMsrs([Some(msr); 2]);
    hv.dispatch_signalling(r, CallerTranslation::Loads, storage, &msrs, running)
}

/// The success answer with `change`, `resumed` and `interrupted`.
fn answered(
    change: Option<InterruptChange>,
    resumed: Vec<ThreadResume>,
    interrupted: Vec<ThreadInterrupt>,
) -> HypercallDisposition {
    let mut answer = HypercallAnswer::lv1_status(0, [0; 7]);
    if let Some(change) = change {
        answer.push_change(change);
    }
    answer.resumed = resumed;
    answer.interrupted = interrupted;
    HypercallDisposition::Answered(answer)
}

#[test]
fn an_update_for_a_paused_thread_wakes_it_only_for_a_bit_that_its_shadow_and_mask_share() {
    // The wake check ANDs the shadow with the mask, and a zero result wakes
    // nothing [OFW-4.93 lv1 a:0x2C6B40-0x2C6B84]. The woken thread's return
    // makes the same test and raises by its saved MSR
    // [OFW-4.93 lv1 a:0x18E0-0x1918]. It also writes DEC = 0 where lv1
    // found the decrementer negative [OFW-4.93 lv1 a:0x2C632C-0x2C6374]
    // [OFW-4.93 lv1 a:0x102C-0x1050].
    //
    // The shadow, the mask, the saved MSR, and the raise of the woken
    // thread's return, or `None` for a thread that stays paused.
    let rows = [
        (0, 0, EE_SET_MSR, None),
        (0, BIT, EE_SET_MSR, None),
        (BIT, 0, EE_SET_MSR, None),
        (BIT, OTHER_BIT, EE_SET_MSR, None),
        (BIT, BIT, EE_CLEAR_MSR, Some(ExternalRaise::Mediated)),
        (BIT, BIT | OTHER_BIT, EE_SET_MSR, Some(DELIVERY)),
    ];
    for thread in 0..2u8 {
        for (shadow, mask, msr, woken) in rows {
            let row = format!("thread {thread} shadow {shadow:#x} mask {mask:#x} msr {msr:#x}");
            let mut hv = hypervisor(thread, shadow);
            let paused = PausedThread {
                thread,
                decrementer_wakes: false,
                decrementer_expiry: Some(0),
            };
            hv.apply_change_unchecked(InterruptChange::ThreadPaused(paused).into());
            // The paused thread's slot gives the time base of its wake, at
            // which its decrementer is expired.
            let mut registers = RunningThreads::default();
            registers.0[usize::from(thread)] = Some(RunningThread {
                pc: 0x8000_0000_0007_e8c4,
                msr,
                decrementer: 0x8000_0000,
                time_base: 0,
                tick: GuestTicks::ZERO,
            });
            let disposition =
                dispatch(&mut hv, &update_of(thread), &storage(mask), msr, &registers);
            let expected = match woken {
                None => answered(None, Vec::new(), Vec::new()),
                Some(raise) => answered(
                    Some(InterruptChange::ThreadWoken(thread)),
                    vec![ThreadResume {
                        thread,
                        external: Some(raise),
                        clears_decrementer: true,
                    }],
                    Vec::new(),
                ),
            };
            assert_eq!(disposition, expected, "{row}");
            assert_eq!(
                hv.groups().interrupt().paused().thread(thread),
                woken.is_none().then_some(paused),
                "{row}"
            );
        }
    }
}

#[test]
fn an_update_for_a_running_thread_signals_it_and_its_handler_tests_the_new_mask() {
    // The wake check does nothing for a thread that is not paused
    // [OFW-4.93 lv1 a:0x2C6AFC-0x2C6B18], and the call then sends the
    // interprocessor interrupt [OFW-4.93 lv1 a:0x2E96B4-0x2E96C4]. lv1's
    // handler ANDs the shadow with the mask [OFW-4.93 lv1 a:0x1A84-0x1AD4].
    let rows = [
        (0, BIT, EE_SET_MSR, None),
        (BIT, OTHER_BIT, EE_SET_MSR, None),
        (BIT, BIT, EE_CLEAR_MSR, Some(ExternalRaise::Mediated)),
        (BIT, BIT, EE_SET_MSR, Some(DELIVERY)),
    ];
    for thread in 0..2u8 {
        for (shadow, mask, msr, external) in rows {
            let mut running = RunningThreads::default();
            running.0[usize::from(thread)] = Some(RunningThread {
                pc: 0x8000_0000_0007_e8c4,
                msr,
                decrementer: 0x7FFF_0000,
                time_base: 0,
                tick: GuestTicks::ZERO,
            });
            let disposition = dispatch(
                &mut hypervisor(thread, shadow),
                &update_of(thread),
                &storage(mask),
                msr,
                &running,
            );
            assert_eq!(
                disposition,
                answered(
                    Some(InterruptChange::ThreadSignalled(thread)),
                    Vec::new(),
                    vec![ThreadInterrupt {
                        thread,
                        external,
                        clears_decrementer: false,
                    }],
                ),
                "thread {thread} shadow {shadow:#x} mask {mask:#x} msr {msr:#x}"
            );
        }
    }
}

#[test]
fn an_update_for_a_paused_thread_whose_mask_cellgov_cannot_read_is_a_refusal() {
    let mut hv = hypervisor(0, BIT);
    let paused = PausedThread {
        thread: 0,
        decrementer_wakes: true,
        decrementer_expiry: None,
    };
    hv.apply_change_unchecked(InterruptChange::ThreadPaused(paused).into());
    let before = hv.groups().clone();
    let r = update_of(0);
    // The storage ends where the mask doublewords begin.
    let storage = GuestMemory::new((BITMAP + IRQ_MASK_OFFSET) as usize);
    assert_eq!(
        dispatch(
            &mut hv,
            &r,
            &storage,
            EE_SET_MSR,
            &RunningThreads::default()
        ),
        HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
            number: DID_UPDATE_INTERRUPT_MASK,
            unit: r.unit,
            pc: r.pc,
            what: unmodelled(
                "a raised status shadow bit of a thread whose mask doublewords CellGov holds \
                   no storage for",
            ),
        })
    );
    assert_eq!(hv.groups(), &before);
}
