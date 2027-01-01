use super::*;
use crate::group::interrupt::bitmap::{
    IrqStateBitmapRegistration, IrqStateBitmapState, StatusShadowWrite,
};
use crate::{answered_numbers, Hypervisor};
use cellgov_event::UnitId;
use cellgov_mem::lanes::{contribution, LaneIndex};
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_ps3_abi::lv1::interrupt::IRQ_MASK_OFFSET;
use cellgov_time::GuestTicks;

/// A bitmap address in the real mode region, 8-byte aligned.
const BITMAP: u64 = 0x0036_9200;

/// Plug 9 is bit 63 - 9 of status doubleword 0 (`plug_status_bit`).
const PLUG_9_BIT: u64 = 1 << 54;

/// The 4.93 bitmap state where thread 0 registered [`BITMAP`] and holds
/// [`PLUG_9_BIT`] in its status shadow.
fn raised_on_thread_0() -> IrqStateBitmapState {
    let key = IrqStateBitmapKey {
        ppe_id: game_os_logical_ppe_id("4.93").expect("the 4.93 logical PPE id"),
        thread: 0,
    };
    let mut bitmaps = IrqStateBitmapState::default();
    bitmaps.register(IrqStateBitmapRegistration {
        key,
        lpar_address: BITMAP,
    });
    bitmaps.write_shadow(StatusShadowWrite {
        key,
        index: 0,
        value: PLUG_9_BIT,
    });
    bitmaps
}

/// Storage that holds `mask` in mask doubleword 0 of [`BITMAP`].
fn masked(mask: u64) -> GuestMemory {
    let mut storage = GuestMemory::new(0x0037_0000);
    let range =
        ByteRange::new(GuestAddr::new(BITMAP + IRQ_MASK_OFFSET), 8).expect("the mask doubleword");
    storage
        .apply_commit(range, &mask.to_be_bytes())
        .expect("the mask write");
    storage
}

/// The `sc` of the 4.93 kernel's idle thread
/// [OFW-4.93 lv2_kernel a:0x8000000000265184].
const IDLE_SC: u64 = 0x8000_0000_0026_5184;

fn request(caller: Option<u8>, mode: u64) -> HypercallRequest {
    let mut inputs = [0; 8];
    inputs[0] = mode;
    HypercallRequest {
        unit: UnitId::new(1),
        number: PAUSE,
        inputs,
        pc: IDLE_SC,
        lr: 0,
        thread: caller,
        problem_state: false,
        tick: GuestTicks::new(26_159),
        time_base: 0,
    }
}

/// The disposition of `r` from a unit that gives no registers.
fn pause(
    r: &HypercallRequest,
    firmware: Option<&str>,
    bitmaps: &IrqStateBitmapState,
    storage: &GuestMemory,
) -> HypercallDisposition {
    super::pause(r, firmware, bitmaps, storage, None)
}

fn paused_answer(thread: u8, decrementer_wakes: bool) -> HypercallDisposition {
    let mut answer = HypercallAnswer::lv1_status(0, [0; 7]);
    answer.push_change(InterruptChange::ThreadPaused(PausedThread {
        thread,
        decrementer_wakes,
        decrementer_expiry: None,
    }));
    answer.pauses_caller = true;
    HypercallDisposition::Answered(answer)
}

fn refused(r: &HypercallRequest, what: &'static str) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
        number: PAUSE,
        unit: r.unit,
        pc: r.pc,
        what: unmodelled(what),
    })
}

#[test]
fn mode_0_pauses_the_caller_with_its_decrementer_wake_and_answers_r3_0() {
    for thread in 0..2u8 {
        let r = request(Some(thread), PAUSE_MODE_DECREMENTER_WAKES);
        assert_eq!(
            pause(
                &r,
                Some("4.93"),
                &IrqStateBitmapState::default(),
                &GuestMemory::new(0)
            ),
            paused_answer(thread, true),
            "thread {thread}"
        );
    }
}

#[test]
fn mode_1_pauses_the_caller_with_no_decrementer_wake() {
    let r = request(Some(1), PAUSE_MODE_DECREMENTER_IGNORED);
    assert_eq!(
        pause(
            &r,
            Some("4.93"),
            &IrqStateBitmapState::default(),
            &GuestMemory::new(0)
        ),
        paused_answer(1, false)
    );
}

#[test]
fn a_pause_keeps_the_time_base_at_which_the_caller_s_decrementer_becomes_negative() {
    // [PPC-Book3 p:81 s:6.3] A Decrementer exception exists while bit 0 of the DEC is 1.
    // A decrementer of 0 gets that bit at the next tick.
    // For a negative decrementer, only mode 1 pauses
    // [OFW-4.93 lv1 a:0x2C6924-0x2C692C].
    let positive = [(0x7FFF_FFFF, 0x8000_0100), (1, 0x102), (0, 0x101)];
    let negative = [(0xFFFF_FFFF, 0x100), (0x8000_0000, 0x100)];
    let ignored = [&positive[..], &negative[..]].concat();
    let modes = [
        (PAUSE_MODE_DECREMENTER_WAKES, positive.to_vec()),
        (PAUSE_MODE_DECREMENTER_IGNORED, ignored),
    ];
    for (mode, rows) in modes {
        for (decrementer, expiry) in rows {
            let registers = RunningThread {
                pc: IDLE_SC,
                msr: 0,
                decrementer,
                time_base: 0x100,
                tick: GuestTicks::ZERO,
            };
            let disposition = super::pause(
                &request(Some(1), mode),
                Some("4.93"),
                &IrqStateBitmapState::default(),
                &GuestMemory::new(0),
                Some(registers),
            );
            let mut answer = HypercallAnswer::lv1_status(0, [0; 7]);
            answer.push_change(InterruptChange::ThreadPaused(PausedThread {
                thread: 1,
                decrementer_wakes: mode == PAUSE_MODE_DECREMENTER_WAKES,
                decrementer_expiry: Some(expiry),
            }));
            answer.pauses_caller = true;
            assert_eq!(
                disposition,
                HypercallDisposition::Answered(answer),
                "mode {mode} decrementer {decrementer:#x}"
            );
        }
    }
}

#[test]
fn the_answer_ignores_r4_to_r10() {
    let mut r = request(Some(0), 0);
    r.inputs[1..].copy_from_slice(&[4, 5, 6, 7, 8, 9, 10]);
    assert_eq!(
        pause(
            &r,
            Some("4.93"),
            &IrqStateBitmapState::default(),
            &GuestMemory::new(0)
        ),
        paused_answer(0, true)
    );
}

#[test]
fn a_mode_other_than_0_and_1_gets_lv1s_illegal_parameter_value_and_no_pause() {
    for mode in [2, 3, 0x1_0000_0000, 0x1_0000_0001, u64::MAX] {
        let r = request(Some(0), mode);
        let disposition = pause(
            &r,
            Some("4.93"),
            &IrqStateBitmapState::default(),
            &GuestMemory::new(0),
        );
        assert!(
            matches!(&disposition, HypercallDisposition::Answered(a) if !a.pauses_caller),
            "{mode:#x}: {disposition:?}"
        );
        assert_eq!(
            disposition,
            HypercallDisposition::Answered(HypercallAnswer::lv1_status(PAUSE_MODE_R3, [0; 7])),
            "{mode:#x}"
        );
    }
}

#[test]
fn a_pause_from_a_unit_with_no_hardware_thread_is_a_refusal() {
    let r = request(None, 0);
    assert_eq!(
        pause(
            &r,
            Some("4.93"),
            &IrqStateBitmapState::default(),
            &GuestMemory::new(0)
        ),
        refused(&r, "a pause from a unit that names no hardware thread")
    );
}

#[test]
fn a_pause_at_a_firmware_whose_handler_is_not_read_is_a_refusal() {
    for mode in [PAUSE_MODE_DECREMENTER_WAKES, 2] {
        let r = request(Some(0), mode);
        for firmware in [None, Some("4.92"), Some("1.50")] {
            assert_eq!(
                pause(
                    &r,
                    firmware,
                    &IrqStateBitmapState::default(),
                    &GuestMemory::new(0)
                ),
                refused(&r, "a pause at a firmware whose lv1 handler is not read"),
                "{firmware:?} mode {mode}"
            );
        }
    }
}

#[test]
fn the_hypervisor_answers_9_and_keeps_each_paused_thread() {
    assert!(answered_numbers().contains(&PAUSE));
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    let empty = hv.sync_term();
    hv.dispatch(&request(Some(1), 0));
    hv.dispatch(&request(Some(0), 1));
    let paused: Vec<_> = hv.groups().interrupt().paused().threads().collect();
    assert_eq!(
        paused,
        [
            PausedThread {
                thread: 0,
                decrementer_wakes: false,
                decrementer_expiry: None,
            },
            PausedThread {
                thread: 1,
                decrementer_wakes: true,
                decrementer_expiry: None,
            },
        ]
    );
    assert_eq!(hv.groups().interrupt().paused().thread(1), Some(paused[1]));
    assert_ne!(hv.sync_term(), empty);
}

#[test]
fn an_illegal_mode_leaves_the_hypervisor_unchanged() {
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    let before = hv.clone();
    hv.dispatch(&request(Some(0), 2));
    assert_eq!(hv, before);
}

#[test]
fn a_shadow_bit_that_the_mask_holds_ends_the_call_with_r3_0_and_no_pause() {
    for mode in [PAUSE_MODE_DECREMENTER_WAKES, PAUSE_MODE_DECREMENTER_IGNORED] {
        let r = request(Some(0), mode);
        assert_eq!(
            pause(&r, Some("4.93"), &raised_on_thread_0(), &masked(PLUG_9_BIT)),
            HypercallDisposition::Answered(HypercallAnswer::lv1_status(0, [0; 7])),
            "mode {mode}"
        );
    }
}

#[test]
fn a_masked_shadow_bit_or_a_bit_of_another_thread_lets_the_caller_pause() {
    let r = request(Some(0), PAUSE_MODE_DECREMENTER_WAKES);
    assert_eq!(
        pause(
            &r,
            Some("4.93"),
            &raised_on_thread_0(),
            &masked(!PLUG_9_BIT)
        ),
        paused_answer(0, true)
    );
    let r = request(Some(1), PAUSE_MODE_DECREMENTER_WAKES);
    assert_eq!(
        pause(&r, Some("4.93"), &raised_on_thread_0(), &masked(PLUG_9_BIT)),
        paused_answer(1, true)
    );
}

#[test]
fn a_raised_bit_whose_mask_doublewords_lie_past_storage_is_a_refusal() {
    // Bitmap registration checks only the status doublewords. The registered
    // bitmap can therefore have mask doublewords past storage.
    let r = request(Some(0), PAUSE_MODE_DECREMENTER_WAKES);
    let storage = GuestMemory::new((BITMAP + IRQ_MASK_OFFSET) as usize);
    assert_eq!(
        pause(&r, Some("4.93"), &raised_on_thread_0(), &storage),
        refused(
            &r,
            "a raised status shadow bit of a thread whose mask doublewords CellGov holds no \
             storage for"
        )
    );
}

#[test]
fn a_wake_removes_the_paused_thread_and_its_term() {
    let mut paused = PausedThreadState::default();
    paused.pause(PausedThread {
        thread: 1,
        decrementer_wakes: true,
        decrementer_expiry: None,
    });
    assert_ne!(paused.sync_term(), 0);
    paused.wake(1);
    assert_eq!(paused.sync_term(), 0);
    assert_eq!(paused, PausedThreadState::default());
}

#[test]
fn a_paused_thread_state_with_no_thread_adds_no_term() {
    assert_eq!(PausedThreadState::default().sync_term(), 0);
}

#[test]
fn paused_thread_sync_term_lane_vector_golden() {
    let mut state = PausedThreadState::default();
    state.pause(PausedThread {
        thread: 0,
        decrementer_wakes: true,
        decrementer_expiry: None,
    });
    state.pause(PausedThread {
        thread: 1,
        decrementer_wakes: false,
        decrementer_expiry: Some(0x1234),
    });
    let lane = |object, field, value| contribution(LaneIndex::new(145, object, field, 0), value);
    let lanes = [
        lane(0, 0, 1),
        lane(0, 2, 1),
        lane(1, 0, 1),
        lane(1, 1, 1),
        lane(1, 3, 1),
        lane(1, 4, 0x1234),
    ];
    let sum = lanes.into_iter().fold(0u128, u128::wrapping_add);
    assert_eq!(state.sync_term(), sum);
}
