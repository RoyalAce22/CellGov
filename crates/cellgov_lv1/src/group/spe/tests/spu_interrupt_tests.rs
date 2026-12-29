//! The interrupt that a physical SPU sends, for the type 0 SPE that holds
//! the SPU.

use super::*;
use crate::answer::ThreadResume;
use crate::device_interrupt::fixture::{DELIVERY, KERNEL_MSR};
use crate::group::interrupt::bitmap::{
    IrqStateBitmapKey, IrqStateBitmapRegistration, StatusShadowWrite,
};
use crate::group::interrupt::event_port::EventReceivePort;
use crate::group::interrupt::pause::PausedThread;
use crate::group::interrupt::InterruptChange;
use crate::group::spe::id_checks::{hold_type_0_spes, type_0_calls};
use crate::group::spe::physical_spu::{enable_spe, shadow_page, spe, storage, with_shadow};
use crate::Hypervisor;
use cellgov_mem::{DmaView, OwnedBytes, PageSize, Region, RegisterStore, RegisterWord};
use cellgov_ps3_abi::lv1::interrupt::IRQ_MASK_OFFSET;

/// The physical SPU of [`enable_spe`].
const SPU: u64 = 3;

/// The bitmap of thread 0, and the plug of each outlet. Plug 9 is bit 54
/// of status doubleword 0.
const BITMAP: u64 = 0x36_9200;
const PLUG: u8 = 9;
const PLUG_BIT: u64 = 1 << 54;

const KEY: IrqStateBitmapKey = IrqStateBitmapKey {
    ppe_id: 1,
    thread: 0,
};

const UNIT: UnitId = UnitId::new(5);
const TICK: GuestTicks = GuestTicks::new(77);

fn interrupt(class: usize, status: u64) -> SpuInterrupt {
    SpuInterrupt {
        spu: SPU,
        class,
        status,
        unit: UNIT,
        tick: TICK,
    }
}

fn outlets() -> [u64; 3] {
    let call = type_0_calls().into_iter().find(|call| call.id == spe());
    call.expect("the SPE's outlets").outlets
}

/// A hypervisor at 4.93 whose SPE [`spe`] holds [`SPU`]. The outlet of each
/// class of the SPE is on [`PLUG`] of thread 0. The thread registered
/// [`BITMAP`], and is paused.
fn enabled() -> Hypervisor {
    let mut hv = Hypervisor::new();
    enable_spe(&mut hv);
    hv.set_firmware("4.93");
    let bitmap = IrqStateBitmapRegistration {
        key: KEY,
        lpar_address: BITMAP,
    };
    hv.apply_change_unchecked(InterruptChange::BitmapRegistered(bitmap).into());
    let paused = PausedThread {
        thread: KEY.thread,
        decrementer_wakes: false,
        decrementer_expiry: None,
    };
    hv.apply_change_unchecked(InterruptChange::ThreadPaused(paused).into());
    for id in outlets() {
        let connected = EventReceivePort {
            id,
            connection: Some(KEY),
            plug: PLUG,
        };
        hv.apply_change_unchecked(InterruptChange::OutletPlugConnect(connected).into());
    }
    hv
}

/// The storage of [`BITMAP`].
fn bitmap() -> Vec<Region> {
    let page = PageSize::Page4K;
    vec![Region::new(0x36_9000, 0x1000, "bitmap", page)]
}

/// `storage` with a register file that owns the first word of [`BITMAP`]
/// and cannot settle a write of it.
fn owned_bitmap(mut storage: GuestMemory) -> GuestMemory {
    const FILE: u64 = 0x240_0381_0010;
    fn refuse_stores(_: &mut [RegisterWord], _: usize, _: RegisterStore, _: DmaView<'_>) -> bool {
        false
    }
    fn at_word(words: &[RegisterWord]) -> OwnedBytes {
        ByteRange::new(GuestAddr::new(u64::from(words[0].value)), 4)
            .map_or(OwnedBytes::Unnamed, OwnedBytes::Range)
    }
    let word = RegisterWord::known(u32::try_from(BITMAP).unwrap());
    storage.declare_unmodelled(FILE - 0x10, 0x1000).unwrap();
    storage
        .declare_registers(&[(FILE, word)], refuse_stores)
        .unwrap();
    storage.declare_register_owner(FILE, at_word).unwrap();
    storage
}

/// The write of `word` at `at` that the answer carries.
fn write(at: u64, word: u64) -> Effect {
    Effect::SharedWriteIntent {
        range: ByteRange::new(GuestAddr::new(at), 8).unwrap(),
        bytes: WritePayload::new(word.to_be_bytes().to_vec()),
        source: UNIT,
        source_time: TICK,
    }
}

fn raise(
    hv: &mut Hypervisor,
    interrupt: &SpuInterrupt,
    storage: &GuestMemory,
) -> Result<DeviceInterruptAnswer, HypercallRefusal> {
    let msrs = SavedMsrs([Some(KERNEL_MSR), None]);
    hv.raise_spu_interrupt(interrupt, storage, &msrs, &RunningThreads::default())
}

#[test]
fn an_interrupt_copies_its_status_and_gives_a_pending_outlet_no_second_event() {
    // The class and the status of a stop, a halt and an SPU error, and the
    // thread's mask. [CBEA p:276 s:21.7.3] [CBEA p:274 s:21.7.1]
    for (class, status, mask) in [(2, 0x12, 0), (2, 0x14, PLUG_BIT), (0, 0x4, 0)] {
        let mut storage = storage(with_shadow(bitmap()));
        let at = ByteRange::new(GuestAddr::new(BITMAP + IRQ_MASK_OFFSET), 8).unwrap();
        storage.apply_commit(at, &mask.to_be_bytes()).unwrap();
        let mut hv = enabled();
        let copy = write(shadow_page(&hv) + 0x140 + 8 * class as u64, status);
        let first = raise(&mut hv, &interrupt(class, status), &storage).unwrap();
        // lv1 writes the copy [OFW-4.93 lv1 a:0x2FFA40-0x2FFA80] before it
        // gives the event [OFW-4.93 lv1 a:0x2FB64C-0x2FB660].
        assert_eq!(first.effects, [copy.clone(), write(BITMAP, PLUG_BIT)]);
        // The event wakes the paused thread only for a bit of its mask.
        let resume = ThreadResume {
            thread: KEY.thread,
            external: Some(DELIVERY),
            clears_decrementer: false,
        };
        let woken = (mask != 0).then_some(resume);
        assert_eq!(first.resumed, Vec::from_iter(woken), "mask {mask:#x}");
        let ports = hv.groups().interrupt().ports();
        let pending = outlets().map(|outlet| ports.is_pending(outlet));
        assert_eq!(pending, [0, 1, 2].map(|other| other == class));
        let shadow = StatusShadowWrite {
            key: KEY,
            index: 0,
            value: PLUG_BIT,
        };
        assert_eq!(
            hv.groups().interrupt().bitmaps().shadow(KEY)[0],
            shadow.value
        );
        let sent = SpeInterruptClass {
            spe: spe(),
            class: class as u64,
        };
        assert!(hv.groups().spe().sent().holds(sent), "class {class}");
        // The pending outlet takes the second status and no second event.
        hv.apply_change_unchecked(SpeChange::InterruptRearmed(sent).into());
        let second = raise(&mut hv, &interrupt(class, status), &storage).unwrap();
        assert_eq!(second.effects, [copy], "class {class}");
        assert_eq!(hv.refusal(), None);
    }
}

#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "a second interrupt packet of SpeInterruptClass")]
fn a_second_packet_before_a_store_to_the_status_register_breaks_the_caller_contract() {
    let storage = storage(with_shadow(bitmap()));
    let mut hv = enabled();
    for _ in 0..2 {
        let sent = raise(&mut hv, &interrupt(2, 0x2), &storage);
        assert!(sent.is_ok(), "{sent:?}");
    }
}

#[test]
fn an_interrupt_that_the_model_does_not_cover_is_kept_as_a_refusal_and_changes_no_state() {
    let whole = || storage(with_shadow(bitmap()));
    let other = SpuInterrupt {
        spu: 4,
        ..interrupt(2, 2)
    };
    let rows = [
        (
            other,
            whole(),
            "an interrupt of a physical SPU that no enabled type 0 SPE holds",
        ),
        (
            interrupt(1, 0x2),
            whole(),
            "an SPU interrupt of class 1, for which lv1 copies MFC_DAR and MFC_DSIPR, whose words no source gives",
        ),
        (
            interrupt(0, 0x5),
            whole(),
            "an SPU interrupt of a class 0 MFC error, for which lv1 copies MFC_CER, whose word no source gives",
        ),
        (
            interrupt(0, 0x2),
            whole(),
            "an SPU interrupt of a class 0 MFC error, for which lv1 copies MFC_CER, whose word no source gives",
        ),
        (
            interrupt(2, 0x2),
            storage(bitmap()),
            "an SPU interrupt of an SPE whose shadow page CellGov holds no storage for",
        ),
        (
            interrupt(2, 0x2),
            storage(with_shadow(vec![])),
            "an event on a plug whose status and mask doublewords CellGov holds no storage for",
        ),
        (
            interrupt(2, 0x2),
            owned_bitmap(whole()),
            "a memory write that a device register file cannot settle",
        ),
    ];
    for (interrupt, storage, what) in rows {
        let mut hv = enabled();
        let before = hv.groups().clone();
        let refusal = HypercallRefusal::SpuInterrupt {
            spu: interrupt.spu,
            class: interrupt.class as u64,
            what,
        };
        assert_eq!(raise(&mut hv, &interrupt, &storage), Err(refusal));
        assert_eq!((hv.refusal(), refusal.number()), (Some(refusal), None));
        assert_eq!(hv.groups(), &before, "{what}");
        // The hypervisor keeps the first refusal.
        let later = SpuInterrupt {
            spu: 5,
            ..interrupt
        };
        assert!(matches!(
            raise(&mut hv, &later, &storage),
            Err(HypercallRefusal::SpuInterrupt { spu: 5, .. })
        ));
        assert_eq!(hv.refusal(), Some(refusal));
    }
    let what = |hv: &mut Hypervisor| match raise(hv, &interrupt(2, 2), &whole()) {
        Err(HypercallRefusal::SpuInterrupt { what, .. }) => what,
        other => panic!("{other:?}"),
    };
    // An SPE that was never enabled holds no physical SPU.
    let mut disabled = Hypervisor::new();
    hold_type_0_spes(&mut disabled);
    disabled.set_firmware("4.93");
    let no_holder = "an interrupt of a physical SPU that no enabled type 0 SPE holds";
    assert_eq!(what(&mut disabled), no_holder);
    let mut no_firmware = Hypervisor::new();
    enable_spe(&mut no_firmware);
    let no_outlet = "an SPU interrupt on an irq outlet whose id no source gives";
    assert_eq!(what(&mut no_firmware), no_outlet);
}
