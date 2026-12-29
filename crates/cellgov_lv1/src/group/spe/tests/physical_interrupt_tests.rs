//! Hypercalls 61, 66 and 207 with an interrupt mask that holds a set status
//! bit of the physical SPU.

use super::*;
use crate::answer::{HypercallDisposition, HypercallRefusal};
use crate::group::interrupt::bitmap::{
    IrqStateBitmapKey, IrqStateBitmapRegistration, StatusShadowWrite,
};
use crate::group::interrupt::event_port::EventReceivePort;
use crate::group::interrupt::pause::PausedThread;
use crate::group::interrupt::InterruptChange;
use crate::group::spe::id_checks::{hold_type_0_spes, shadow_write, status_write, type_0_calls};
use crate::group::spe::physical_spu::{
    enable_spe, registers, shadow_page, spe, storage, with_shadow, write, PRIVILEGE_1,
};
use crate::group::spe::InterruptMask;
use crate::{CallerTranslation, Hypervisor, RunningThreads, SavedMsrs};
use cellgov_event::UnitId;
use cellgov_mem::{ByteRange, GuestAddr, PageSize, Region};
use cellgov_ps3_abi::lv1::call::{
    CLEAR_SPE_INTERRUPT_STATUS, ENABLE_LOGICAL_SPE, SET_SPE_INTERRUPT_MASK,
};
use cellgov_ps3_abi::lv1::interrupt::IRQ_MASK_OFFSET;
use cellgov_time::GuestTicks;

/// The physical SPU of [`registers`].
const SPU: u64 = 3;

/// The bitmap of thread 0, and the plug of the class 0 outlet. The outlets
/// of the classes 1 and 2 are on the next two plugs.
const BITMAP: u64 = 0x36_9200;
pub(super) const PLUG: u8 = 9;

/// The bit of the plug of the `class` outlet in status doubleword 0, where
/// plug 9 is bit 54.
fn plug_bit(class: u64) -> u64 {
    1 << (54 - class)
}

const KEY: IrqStateBitmapKey = IrqStateBitmapKey {
    ppe_id: 1,
    thread: 0,
};

/// A call of thread 0.
pub(super) fn request(number: u64, r3: u64, r4: u64, r5: u64) -> HypercallRequest {
    HypercallRequest {
        unit: UnitId::new(1),
        number,
        inputs: [r3, r4, r5, 0, 0, 0, 0, 0],
        pc: 0x8000_0000_0003_4c48,
        lr: 0,
        thread: Some(0),
        problem_state: false,
        tick: GuestTicks::new(63_312),
        time_base: 0,
    }
}

pub(super) fn outlets() -> [u64; 3] {
    let call = type_0_calls().into_iter().find(|call| call.id == spe());
    call.expect("the SPE's outlets").outlets
}

/// A hypervisor at 4.93 that holds the type 0 SPEs. The outlet of each class
/// of [`spe`] is on its plug of thread 0, which registered [`BITMAP`].
pub(super) fn held() -> Hypervisor {
    let mut hv = Hypervisor::new();
    hold_type_0_spes(&mut hv);
    connect(hv)
}

/// Sets the firmware of `hv`, and connects the outlets of [`spe`].
fn connect(mut hv: Hypervisor) -> Hypervisor {
    hv.set_firmware("4.93");
    let bitmap = IrqStateBitmapRegistration {
        key: KEY,
        lpar_address: BITMAP,
    };
    hv.apply_change_unchecked(InterruptChange::BitmapRegistered(bitmap).into());
    for (plug, id) in (PLUG..).zip(outlets()) {
        let connected = EventReceivePort {
            id,
            connection: Some(KEY),
            plug,
        };
        hv.apply_change_unchecked(InterruptChange::OutletPlugConnect(connected).into());
    }
    hv
}

/// The hypervisor of [`held`], whose SPE [`spe`] holds the physical SPU.
pub(super) fn enabled() -> Hypervisor {
    let mut hv = Hypervisor::new();
    enable_spe(&mut hv);
    connect(hv)
}

/// `regions` with the shadow pages and the storage of [`BITMAP`].
pub(super) fn memory(regions: Vec<Region>) -> GuestMemory {
    let mut regions = with_shadow(regions);
    let bitmap = Region::new(0x36_9000, 0x1000, "bitmap", PageSize::Page4K);
    regions.push(bitmap);
    storage(regions)
}

/// Adds to `answer` that the SPU sent the packet of `class`.
pub(super) fn push_sent(answer: &mut HypercallAnswer, class: u64) {
    let sent = SpeInterruptClass { spe: spe(), class };
    answer.push_change(SpeChange::InterruptSent(sent));
}

/// Adds to `answer` lv1's event on the outlet of `class`.
pub(super) fn push_event(answer: &mut HypercallAnswer, r: &HypercallRequest, class: u64) {
    answer.push_change(InterruptChange::EventPending(outlets()[class as usize]));
    push_shadow(answer, r, plug_bit(class));
}

/// Adds to `answer` the new status doubleword 0 of thread 0.
pub(super) fn push_shadow(answer: &mut HypercallAnswer, r: &HypercallRequest, value: u64) {
    answer.effects.push(write(r, BITMAP, value));
    answer.push_change(InterruptChange::StatusShadow(StatusShadowWrite {
        key: KEY,
        index: 0,
        value,
    }));
}

pub(super) fn refused(r: &HypercallRequest, what: &'static str) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
        number: r.number,
        unit: r.unit,
        pc: r.pc,
        what,
    })
}

/// The class 2 status of a new Raw SPU on the console.
fn console_class_2() -> u64 {
    let path = cellgov_micro_suite::required_capture!("spu_raw_lifecycle", "cgov_frame.bin");
    let payload = cellgov_micro_suite::frame_payload(&path);
    u64::from(u32::from_be_bytes(payload.as_chunks::<4>().0[77]))
}

#[test]
fn a_mask_call_copies_the_status_and_gives_an_event_only_for_a_set_status_bit() {
    // The SPU sends the interrupt for a mask bit that is set after its
    // status bit [CBEA p:273 s:21.7]. lv1 then copies the status
    // [OFW-4.93 lv1 a:0x2FFA40-0x2FFA54], and gives the event for a bit of
    // the mask [OFW-4.93 lv1 a:0x2FFA58-0x2FFA80].
    let idle = console_class_2();
    // The class, r5, the kept mask, the status, and whether the SPU sends.
    let rows = [
        (0, 0x4, 0x4, 0x4, true),
        (0, 0x8, 0, 0x8, false),
        (1, 0x3, 0x3, 0, false),
        (2, 0, 0, idle, false),
        (2, 0x7, 0x7, idle, false),
        (2, 0x10, 0x10, 0, false),
        (2, 0x10, 0x10, idle, true),
        // The copy holds the whole status, with the bit that the mask lacks.
        (2, 0x10, 0x10, idle | 0x1, true),
        (2, u64::MAX, u64::MAX, idle, true),
    ];
    for (class, r5, mask, status, sends) in rows {
        let mut hv = enabled();
        let r = request(SET_SPE_INTERRUPT_MASK, spe(), class, r5);
        let mut expected = HypercallAnswer::lv1_status(0, []);
        expected.push_change(SpeChange::InterruptMaskSet(InterruptMask {
            spe: spe(),
            class,
            mask,
        }));
        if sends {
            let copy = write(&r, shadow_page(&hv) + 0x140 + 8 * class, status);
            push_sent(&mut expected, class);
            expected.effects.push(copy);
            push_event(&mut expected, &r, class);
        }
        assert_eq!(
            hv.dispatch_with(&r, &memory(registers(class, status, 4))),
            HypercallDisposition::Answered(expected),
            "class {class} r5 {r5:#x} status {status:#x}"
        );
        let pending = hv
            .event_receive_ports()
            .is_pending(outlets()[class as usize]);
        assert_eq!(pending, sends, "class {class} r5 {r5:#x}");
    }
}

#[test]
fn a_mask_call_is_refused_when_its_interrupt_needs_what_cellgov_lacks() {
    let rows = [
        (
            (0, 0x1),
            registers(0, 0x1, 4),
            "an SPE interrupt status copy of a class 0 MFC error, for which lv1 copies MFC_CER, whose word no source gives",
        ),
        (
            (1, 0x2),
            registers(1, 0x2, 4),
            "an SPE interrupt status copy of class 1, for which lv1 copies MFC_DAR and MFC_DSIPR, whose words no source gives",
        ),
        (
            (2, 0x7),
            vec![],
            "an SPE interrupt mask call on an enabled SPE whose physical SPU's status register CellGov does not hold",
        ),
    ];
    for ((class, mask), regions, what) in rows {
        let r = request(SET_SPE_INTERRUPT_MASK, spe(), class, mask);
        let d = enabled().dispatch_with(&r, &memory(regions));
        assert_eq!(d, refused(&r, what), "class {class}");
    }
    // A mask of 0 reads no status register.
    let none = request(SET_SPE_INTERRUPT_MASK, spe(), 2, 0);
    let mut kept = HypercallAnswer::lv1_status(0, []);
    kept.push_change(SpeChange::InterruptMaskSet(InterruptMask {
        spe: spe(),
        class: 2,
        mask: 0,
    }));
    assert_eq!(
        enabled().dispatch_with(&none, &memory(vec![])),
        HypercallDisposition::Answered(kept)
    );
    // The event needs the storage of the thread's bitmap.
    let r = request(SET_SPE_INTERRUPT_MASK, spe(), 2, 0x10);
    let no_bitmap = storage(with_shadow(registers(2, 0x10, 4)));
    let what = "an event on a plug whose status and mask doublewords CellGov holds no storage for";
    assert_eq!(enabled().dispatch_with(&r, &no_bitmap), refused(&r, what));
}

#[test]
fn the_interrupt_of_a_mask_or_a_clear_wakes_the_paused_thread_of_its_outlet() {
    // The outlets are on thread 0, which is paused with their plug in its
    // mask. The caller is thread 1.
    let paused = PausedThread {
        thread: 0,
        decrementer_wakes: false,
        decrementer_expiry: None,
    };
    let mut set = memory(registers(2, 0x10, 4));
    let range = ByteRange::new(GuestAddr::new(BITMAP + IRQ_MASK_OFFSET), 8).unwrap();
    set.apply_commit(range, &plug_bit(2).to_be_bytes()).unwrap();
    let mut before_the_enable = held();
    let kept = InterruptMask {
        spe: spe(),
        class: 2,
        mask: 0x10,
    };
    before_the_enable.apply_change_unchecked(SpeChange::InterruptMaskSet(kept).into());
    let mut before_the_clear = enabled();
    before_the_clear.apply_change_unchecked(SpeChange::InterruptMaskSet(kept).into());
    let calls = [
        (enabled(), request(SET_SPE_INTERRUPT_MASK, spe(), 2, 0x10)),
        (
            before_the_clear,
            request(CLEAR_SPE_INTERRUPT_STATUS, spe(), 2, 0x10),
        ),
        (
            before_the_enable,
            request(ENABLE_LOGICAL_SPE, spe(), SPU, 0),
        ),
    ];
    for (mut hv, mut r) in calls {
        r.thread = Some(1);
        hv.apply_change_unchecked(InterruptChange::ThreadPaused(paused).into());
        // The woken thread's saved MSR has EE clear.
        let d = hv.dispatch_signalling(
            &r,
            CallerTranslation::Loads,
            &set,
            &SavedMsrs([Some(0); 2]),
            &RunningThreads::default(),
        );
        let HypercallDisposition::Answered(answer) = d else {
            panic!("call {}: {d:?}", r.number);
        };
        let woken = InterruptChange::ThreadWoken(0).into();
        assert_eq!(answer.changes.last(), Some(&woken), "call {}", r.number);
    }
}

/// The storage of an SPU whose `MFC_DSISR` holds `cause`.
fn with_cause(cause: u64) -> GuestMemory {
    let mut memory = memory(registers(1, 0x2, 4));
    let range = ByteRange::new(GuestAddr::new(PRIVILEGE_1 + 0x610), 8).unwrap();
    memory.apply_commit(range, &cause.to_be_bytes()).unwrap();
    memory
}

#[test]
fn an_enable_clears_each_status_and_sends_only_for_a_kept_mask_with_a_bit_that_comes_back() {
    // lv1 stores each status register's own word in it, and then the kept
    // mask in the mask register [OFW-4.93 lv1 a:0x2FFEE8-0x2FFF10].
    let copies = [0x610, 0x620, 0x800, 0x810, 0xC00, 0x140, 0x148, 0x150];
    // The class of the mask, the mask, the class's status and the free
    // inbound entries, then whether the SPU sends the interrupt. Four free
    // entries are an empty mailbox [CBEA p:100 s:8.6.3].
    let rows = [
        (0, 0x7, 0x7, 4, false),
        (1, u64::MAX, 0x2, 4, false),
        (2, 0x7, 0x17, 4, false),
        (2, 0x10, 0x10, 3, false),
        (2, 0x10, 0x10, 4, true),
        (2, 0x12, 0x12, 4, true),
    ];
    for (class, mask, status, free, sends) in rows {
        let mut hv = held();
        // Class 0 keeps a mask too, which sends nothing. So in a row for
        // class 1 or 2, an earlier class also has a mask.
        let first = InterruptMask {
            spe: spe(),
            class: 0,
            mask: 0x7,
        };
        hv.apply_change_unchecked(SpeChange::InterruptMaskSet(first).into());
        let kept = InterruptMask {
            spe: spe(),
            class,
            mask,
        };
        hv.apply_change_unchecked(SpeChange::InterruptMaskSet(kept).into());
        let r = request(ENABLE_LOGICAL_SPE, spe(), SPU, 0);
        let mut expected = HypercallAnswer::lv1_status(0, []);
        let zeros = copies.map(|offset| shadow_write(&r, spe(), offset, 0));
        expected.effects.extend(zeros);
        for other in 0..3 {
            let word = if other == class { status } else { !status };
            let clear = write(&r, PRIVILEGE_1 + 0x140 + 8 * other, word);
            expected.effects.push(clear);
        }
        expected.effects.push(status_write(&r, spe(), 3));
        let on_spu = EnabledSpe {
            spe: spe(),
            spu: SPU,
        };
        expected.push_change(SpeChange::Enabled(on_spu));
        if sends {
            let copy = shadow_write(&r, spe(), 0x140 + 8 * class, 0x10);
            push_sent(&mut expected, class);
            expected.effects.push(copy);
            push_event(&mut expected, &r, class);
        }
        assert_eq!(
            hv.dispatch_with(&r, &memory(registers(class, status, free))),
            HypercallDisposition::Answered(expected),
            "class {class} mask {mask:#x} free {free}"
        );
    }
    // The cause of a data storage interrupt sets its status bit again
    // [CBEA p:267 s:21.5.2].
    let no_registers = "an SPE enable call with an interrupt mask for a physical SPU whose registers CellGov does not hold";
    // The status registers without `MFC_DSISR`, which gives the bit of
    // class 1 that comes back.
    let status_only = Region::new(PRIVILEGE_1 + 0x140, 24, "registers", PageSize::Page4K);
    let refusals = [
        (with_cause(0x4000_0000), "an SPE interrupt status copy of class 1, for which lv1 copies MFC_DAR and MFC_DSIPR, whose words no source gives"),
        (memory(vec![]), no_registers),
        (memory(vec![status_only]), no_registers),
    ];
    for (storage, what) in refusals {
        let mut hv = held();
        let kept = InterruptMask {
            spe: spe(),
            class: 1,
            mask: 0x2,
        };
        hv.apply_change_unchecked(SpeChange::InterruptMaskSet(kept).into());
        let r = request(ENABLE_LOGICAL_SPE, spe(), SPU, 0);
        assert_eq!(hv.dispatch_with(&r, &storage), refused(&r, what));
    }
}
