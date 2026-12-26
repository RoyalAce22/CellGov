//! The walk record of a companion controller's register file: the known
//! 0s of the walked sources hold only while no write changes a byte that
//! the walk read and the device's DMA windows stay as they were.

use std::collections::BTreeSet;

use cellgov_mem::{
    ByteRange, DmaView, DmaWindow, DmaWindowChange, GuestAddr, GuestMemory, MemError, PageSize,
    Region, RegisterChange, RegisterExpiry, RegisterRule, RegisterStore, RegisterWord, StagedWrite,
    StagingMemory,
};
use cellgov_ps3_abi::hw::ohci::{
    OhciController, HCFS_USB_OPERATIONAL, HCFS_USB_RESET, HCFS_USB_SUSPEND, HC_CONTROL_HCFS,
    HC_INTERRUPT_MIE, HC_INTERRUPT_SO, HC_INTERRUPT_UE, HC_INTERRUPT_WDH, OHCI_CONTROLLERS,
};

use super::super::super::mmio_real::{DeviceMmioError, MmioTables, SHIPPED};
use super::super::walk::{walk_periodic, CompanionMemory};
use super::super::{
    controllers_of, request, CONTROL, ENABLE, FM_NUMBER, HCCA, INITIAL, REGISTERS, REGISTER_COUNT,
    STARTED_AT, STATUS,
};
use super::*;

/// The word of the kernel's enable store: MIE, RHSC, UE, WDH and SO
/// [OFW-4.93 lv2_kernel a:0x800000000024ECAC-0x800000000024ECB8].
const KERNEL_ENABLE: u32 = 0x8000_0053;

/// The bits of HcInterruptStatus that a forgotten walk makes unknown.
const WALKED: u32 = HC_INTERRUPT_SO | HC_INTERRUPT_WDH | HC_INTERRUPT_UE;

/// The window of the controller of bus 1 device 1 that holds its HCCA.
const WINDOW: DmaWindow = DmaWindow {
    bus: 1,
    device: 1,
    bus_address: 0xC000_0000,
    real: 0x1000,
    length: 0x2000,
};

/// The real address of the interrupt table, at the start of [`WINDOW`].
const TABLE: u64 = WINDOW.real;

/// The bytes of the interrupt table: 32 entries of 4 bytes.
const TABLE_BYTES: u64 = 0x80;

/// The span that holds the test file's register words.
const SPAN: (u64, u64) = (0x240_0381_0000, 0x1000);

/// The real address of the test file's register base.
const BASE: u64 = SPAN.0;

fn range(start: u64, length: u64) -> ByteRange {
    ByteRange::new(GuestAddr::new(start), length).unwrap()
}

/// The start and the length of each range that the record holds.
fn ranges(words: &[RegisterWord; WORDS]) -> Vec<(u64, u64)> {
    recorded(words)
        .map(|r| (r.start().raw(), r.length()))
        .collect()
}

/// The declared words with `enable` in HcInterruptEnable, a known 0
/// HcInterruptStatus, a known USBRESET functional state, and the range of
/// the interrupt table in the record.
fn recorded_words(enable: RegisterWord) -> [RegisterWord; WORDS] {
    let mut words = INITIAL;
    words[CONTROL] = RegisterWord {
        value: HCFS_USB_RESET,
        known: HC_CONTROL_HCFS,
    };
    words[ENABLE] = enable;
    words[STATUS] = RegisterWord::known(0);
    assert!(record_walk(
        &mut words,
        &(0..32).map(|i| TABLE + 4 * i).collect()
    ));
    assert_eq!(ranges(&words), [(TABLE, TABLE_BYTES)]);
    words
}

/// The expiry of the controller of bus 1 device 1 for a write over
/// `written`.
fn expire_write(words: &mut [RegisterWord; WORDS], written: ByteRange) -> bool {
    let change = RegisterChange {
        ended: &[1],
        written: &[written],
        remapped: &[],
    };
    expire_walk::<0>(words, &change)
}

#[test]
fn a_write_to_a_recorded_byte_forgets_the_walk_and_the_frame_number_and_keeps_every_other_bit() {
    let mut before = recorded_words(RegisterWord::known(0));
    before[STATUS] = RegisterWord::known(u32::MAX);
    before[FM_NUMBER] = RegisterWord::known(5);
    before[STARTED_AT..RECORD].fill(RegisterWord::known(7));
    let mut after = before;
    assert!(expire_write(&mut after, range(TABLE + TABLE_BYTES - 1, 1)));
    assert_eq!(
        after[STATUS],
        RegisterWord {
            value: !WALKED,
            known: !WALKED
        }
    );
    assert_eq!(recorded(&after).count(), 0);
    assert_eq!(after[FM_NUMBER], RegisterWord::UNKNOWN);
    assert_eq!(after[STARTED_AT..RECORD], [RegisterWord::known(0); 2]);
    let changed = [STATUS, FM_NUMBER];
    let kept = |i: &usize| !changed.contains(i) && !(STARTED_AT..OWNED).contains(i);
    assert_eq!(
        (0..WORDS).filter(kept).count(),
        WORDS - changed.len() - (OWNED - STARTED_AT)
    );
    for index in (0..WORDS).filter(kept) {
        assert_eq!(after[index], before[index], "{index}");
    }
}

#[test]
fn a_write_to_a_later_recorded_range_forgets_the_walk() {
    let mut after = recorded_words(RegisterWord::known(0));
    let later = TABLE + 0x400;
    assert!(record_walk(&mut after, &BTreeSet::from([later])));
    assert_eq!(ranges(&after), [(TABLE, TABLE_BYTES), (later, 4)]);
    assert!(expire_write(&mut after, range(later, 4)));
    assert_eq!(after[STATUS].known & WALKED, 0);
    assert_eq!(recorded(&after).count(), 0);
}

#[test]
fn a_write_to_a_recorded_byte_is_refused_while_the_kernel_enables_the_walked_sources() {
    let mut after = recorded_words(RegisterWord::known(KERNEL_ENABLE));
    assert!(!expire_write(&mut after, range(TABLE, 4)));
    assert_eq!(after[STATUS].known & WALKED, 0);
}

#[test]
fn a_write_to_a_recorded_byte_is_refused_while_one_walked_enable_bit_is_not_a_known_0() {
    let cases = [HC_INTERRUPT_SO, HC_INTERRUPT_WDH, HC_INTERRUPT_UE];
    assert_eq!(cases.len(), 3);
    for bit in cases {
        let unknown = RegisterWord {
            value: HC_INTERRUPT_MIE,
            known: !bit,
        };
        let mut after = recorded_words(unknown);
        assert!(!expire_write(&mut after, range(TABLE + 8, 4)), "{bit:#x}");
        let set = RegisterWord::known(HC_INTERRUPT_MIE | bit);
        let mut after = recorded_words(set);
        assert!(!expire_write(&mut after, range(TABLE + 8, 4)), "{bit:#x}");
    }
}

#[test]
fn a_write_beside_the_recorded_bytes_settles_and_changes_nothing() {
    let before = recorded_words(RegisterWord::known(KERNEL_ENABLE));
    let cases = [range(TABLE - 8, 8), range(TABLE + TABLE_BYTES, 8)];
    assert_eq!(cases.len(), 2);
    for written in cases {
        let mut after = before;
        assert!(expire_write(&mut after, written), "{written:?}");
        assert_eq!(after, before, "{written:?}");
    }
}

#[test]
fn a_remap_of_the_controllers_device_forgets_the_walk_and_any_other_device_settles() {
    let before = recorded_words(RegisterWord::known(KERNEL_ENABLE));
    let controller = OHCI_CONTROLLERS[0];
    let cases = [
        (controller.bus, controller.device + 1, true),
        (controller.bus + 1, controller.device, true),
        (controller.bus, controller.device, false),
    ];
    assert_eq!(cases.len(), 3);
    for (bus, device, settles) in cases {
        let mut after = before;
        let change = RegisterChange {
            ended: &[1],
            written: &[],
            remapped: &[(bus, device)],
        };
        assert_eq!(
            expire_walk::<0>(&mut after, &change),
            settles,
            "{bus} {device}"
        );
        assert_eq!(after == before, settles, "{bus} {device}");
    }
}

#[test]
fn an_empty_record_keeps_every_word_on_a_write_or_a_remap() {
    let mut before = INITIAL;
    before[ENABLE] = RegisterWord::known(KERNEL_ENABLE);
    before[STATUS] = RegisterWord::known(0);
    let controller = OHCI_CONTROLLERS[0];
    let change = RegisterChange {
        ended: &[1],
        written: &[range(TABLE, TABLE_BYTES)],
        remapped: &[(controller.bus, controller.device)],
    };
    let mut after = before;
    assert!(expire_walk::<0>(&mut after, &change));
    assert_eq!(after, before);
}

#[test]
fn the_expiry_of_the_second_controller_reads_its_own_device() {
    let before = recorded_words(RegisterWord::known(KERNEL_ENABLE));
    let second = OHCI_CONTROLLERS[1];
    let first = OHCI_CONTROLLERS[0];
    assert_ne!((first.bus, first.device), (second.bus, second.device));
    for ((bus, device), settles) in [
        ((first.bus, first.device), true),
        ((second.bus, second.device), false),
    ] {
        let mut after = before;
        let change = RegisterChange {
            ended: &[1],
            written: &[],
            remapped: &[(bus, device)],
        };
        assert_eq!(
            expire_walk::<1>(&mut after, &change),
            settles,
            "{bus} {device}"
        );
        assert_eq!(after == before, settles, "{bus} {device}");
    }
}

#[test]
fn a_remap_of_the_device_is_refused_only_for_a_running_controller_that_owns_its_hcca() {
    let controller = OHCI_CONTROLLERS[0];
    let device = [(controller.bus, controller.device)];
    let cases = [
        (HCFS_USB_OPERATIONAL, true, true, true),
        (HCFS_USB_OPERATIONAL, true, false, false),
        (HCFS_USB_SUSPEND, true, true, false),
        (HCFS_USB_OPERATIONAL, false, true, false),
    ];
    assert_eq!(cases.len(), 4);
    for (hcfs, owns, remap, refused) in cases {
        let mut before = recorded_words(RegisterWord::known(0));
        before[CONTROL] = RegisterWord {
            value: hcfs,
            known: HC_CONTROL_HCFS,
        };
        if owns {
            before[OWNED] = RegisterWord::known((TABLE >> 32) as u32);
            before[OWNED + 1] = RegisterWord::known(TABLE as u32);
        }
        let remapped: &[(u64, u64)] = if remap { &device } else { &[] };
        let change = RegisterChange {
            ended: &[1],
            written: &[range(TABLE + TABLE_BYTES, 8)],
            remapped,
        };
        let mut after = before;
        let label = format!("{hcfs:#x} {owns} {remap}");
        assert_eq!(!expire_walk::<0>(&mut after, &change), refused, "{label}");
        assert_eq!(after == before, refused || !remap, "{label}");
    }
}

#[test]
fn the_expiry_keeps_words_of_another_length() {
    let mut short = [RegisterWord::known(0); WORDS - 1];
    let before = short;
    assert!(expire_walk::<0>(
        &mut short,
        &RegisterChange {
            ended: &[1],
            written: &[range(0, 0x1_0000)],
            remapped: &[(1, 1)],
        }
    ));
    assert_eq!(short, before);
}

#[test]
fn each_controller_row_gets_the_expiry_at_its_index_and_another_device_gets_none() {
    assert_eq!(OHCI_CONTROLLERS.len(), EXPIRIES.len());
    let before = recorded_words(RegisterWord::known(KERNEL_ENABLE));
    for c in OHCI_CONTROLLERS {
        let found = expiry_of(c.firmware, c.bus, c.device).expect("a shipped row");
        for d in OHCI_CONTROLLERS {
            let mut after = before;
            let change = RegisterChange {
                ended: &[1],
                written: &[],
                remapped: &[(d.bus, d.device)],
            };
            let own = (d.bus, d.device) == (c.bus, c.device);
            assert_eq!(found(&mut after, &change), !own, "{c:?} {d:?}");
        }
    }
    assert!(expiry_of("4.93", 1, 3).is_none());
    assert!(expiry_of("4.93", 2, 1).is_none());
    assert!(expiry_of("another firmware", 1, 1).is_none());
}

#[test]
fn a_controller_row_with_no_expiry_gets_the_no_expiry_refusal() {
    let rows = [OhciController {
        firmware: "another firmware",
        ..OHCI_CONTROLLERS[0]
    }];
    let tables = MmioTables {
        ohci: &rows,
        ..SHIPPED
    };
    let refusal = controllers_of(tables, "another firmware").map(|c| c.len());
    assert_eq!(
        refusal,
        Err(DeviceMmioError::NoOhciExpiry {
            firmware: "another firmware".to_owned(),
            bus: 1,
            device: 1,
        })
    );
}

#[test]
fn the_record_joins_the_words_that_touch_or_overlap() {
    let mut words = INITIAL;
    assert!(record_walk(
        &mut words,
        &BTreeSet::from([0x100, 0x104, 0x10C, 0x10E])
    ));
    assert_eq!(ranges(&words), [(0x100, 8), (0x10C, 6)]);
    assert!(record_walk(&mut words, &BTreeSet::from([0x108])));
    assert_eq!(ranges(&words), [(0x100, 0x12)]);
}

#[test]
fn a_word_inside_a_recorded_range_leaves_the_range_whole() {
    let mut words = INITIAL;
    let read = BTreeSet::from([0x100, 0x104, 0x108, 0x10C]);
    assert!(record_walk(&mut words, &read));
    assert_eq!(ranges(&words), [(0x100, 0x10)]);
    assert!(record_walk(&mut words, &BTreeSet::from([0x104])));
    assert_eq!(ranges(&words), [(0x100, 0x10)]);
}

#[test]
fn a_joined_range_of_4_gib_or_more_is_refused_and_keeps_the_record() {
    let mut words = INITIAL;
    words[RECORD] = RegisterWord::known(0);
    words[RECORD + 1] = RegisterWord::known(0x100);
    words[RECORD + 2] = RegisterWord::known(u32::MAX - 3);
    assert_eq!(ranges(&words), [(0x100, 0xFFFF_FFFC)]);
    let before = words;
    assert!(!record_walk(&mut words, &BTreeSet::from([0x1_0000_00FC])));
    assert_eq!(words, before);
}

#[test]
fn a_walk_that_read_above_4_gib_records_the_high_half_of_its_start() {
    let mut words = INITIAL;
    assert!(record_walk(
        &mut words,
        &BTreeSet::from([0x1_0000_0100, 0x1_0000_0104])
    ));
    assert_eq!(ranges(&words), [(0x1_0000_0100, 8)]);
}

#[test]
fn a_walk_of_more_ranges_than_the_record_holds_is_refused_and_keeps_the_record() {
    let separate = |count: usize| (0..count as u64).map(|i| i * 8).collect::<BTreeSet<_>>();
    let mut full = INITIAL;
    assert!(record_walk(&mut full, &separate(RECORD_SLOTS)));
    assert_eq!(recorded(&full).count(), RECORD_SLOTS);
    let mut over = INITIAL;
    assert!(record_walk(&mut over, &BTreeSet::from([0x10_0000])));
    let before = over;
    assert!(!record_walk(&mut over, &separate(RECORD_SLOTS)));
    assert_eq!(over, before);
}

/// A test rule: a store to HcHCCA sets the word, walks the periodic
/// schedule and records the walk. Before the store it expires the record,
/// as the controller's rule does.
fn walk_on_store(
    words: &mut [RegisterWord],
    index: usize,
    store: RegisterStore,
    dma: DmaView<'_>,
) -> bool {
    let Ok(words) = <&mut [RegisterWord; WORDS]>::try_from(words) else {
        return false;
    };
    expire_record(words, dma);
    walk_after_expiry(words, index, store, dma)
}

/// A test rule as [`walk_on_store`], without the expiry of the record before
/// the store.
fn walk_on_store_unexpired(
    words: &mut [RegisterWord],
    index: usize,
    store: RegisterStore,
    dma: DmaView<'_>,
) -> bool {
    let Ok(words) = <&mut [RegisterWord; WORDS]>::try_from(words) else {
        return false;
    };
    walk_after_expiry(words, index, store, dma)
}

fn walk_after_expiry(
    words: &mut [RegisterWord; WORDS],
    index: usize,
    store: RegisterStore,
    dma: DmaView<'_>,
) -> bool {
    if index != HCCA {
        return false;
    }
    words[HCCA] = RegisterWord::known(store.value);
    let memory = CompanionMemory {
        dma,
        bus: WINDOW.bus,
        device: WINDOW.device,
    };
    walk_periodic(words[HCCA], memory).is_ok_and(|read| record_walk(words, &read))
}

/// A memory with [`WINDOW`] mapped over an all-zero interrupt table, and a
/// file with the test rule whose HcInterruptEnable holds `enable`, after a
/// store to HcHCCA that recorded the table.
fn walked(enable: u32) -> GuestMemory {
    walked_with(enable, walk_on_store, Some(expire_walk::<0>))
}

/// As [`walked`], with the given rule and expiry of the file.
fn walked_with(enable: u32, rule: RegisterRule, expiry: Option<RegisterExpiry>) -> GuestMemory {
    let mut mem =
        GuestMemory::from_regions(vec![Region::new(0, 0x4000, "main", PageSize::Page4K)]).unwrap();
    mem.apply_dma_window_change(DmaWindowChange::Map(WINDOW))
        .unwrap();
    mem.declare_unmodelled(SPAN.0, SPAN.1).unwrap();
    let mut declared = INITIAL;
    declared[ENABLE] = RegisterWord::known(enable);
    declared[STATUS] = RegisterWord::known(0);
    let words: [(u64, RegisterWord); REGISTER_COUNT] =
        std::array::from_fn(|i| (BASE + REGISTERS[i], declared[i]));
    mem.declare_registers_with_line(&words, WORDS - REGISTER_COUNT, rule, expiry, request)
        .unwrap();
    let mut staging = StagingMemory::new();
    let hcca = WINDOW.bus_address as u32;
    staging.stage(StagedWrite::new(
        range(BASE + REGISTERS[HCCA], 4),
        &hcca.to_be_bytes(),
    ));
    assert_eq!(staging.drain_into(&mut mem), Ok(1));
    assert_eq!(
        mem.register_word(BASE + REGISTERS[HCCA]),
        Some(RegisterWord::known(hcca))
    );
    mem
}

fn status(mem: &GuestMemory) -> RegisterWord {
    mem.register_word(BASE + REGISTERS[STATUS]).unwrap()
}

/// A guest write of 4 bytes of `value` at `real`, as the commit of a store.
/// The staging clears even when the drain refuses.
fn guest_write(mem: &mut GuestMemory, real: u64, value: u32) -> Result<usize, MemError> {
    let mut staging = StagingMemory::new();
    staging.stage(StagedWrite::new(range(real, 4), &value.to_be_bytes()));
    let drained = staging.drain_into(mem);
    staging.clear();
    drained
}

#[test]
fn a_host_write_to_a_recorded_byte_is_refused_while_the_kernel_enables_the_walked_sources() {
    let mut mem = walked(KERNEL_ENABLE);
    let hash = mem.content_hash();
    let refused = mem.apply_commit(range(TABLE + 0x40, 4), &[0, 0, 0, 1]);
    assert_eq!(
        refused,
        Err(MemError::RegisterChangeUnsettled {
            real: BASE + REGISTERS[CONTROL],
            addr: TABLE + 0x40,
        })
    );
    assert_eq!(mem.content_hash(), hash);
    assert_eq!(status(&mem), RegisterWord::known(0));
}

#[test]
fn a_host_write_to_a_recorded_byte_forgets_the_walk_while_the_walked_sources_are_disabled() {
    let mut mem = walked(0);
    mem.apply_commit(range(TABLE + 0x40, 4), &[0, 0, 0, 1])
        .unwrap();
    assert_eq!(status(&mem).known & WALKED, 0);
    assert_eq!(status(&mem).known | WALKED, u32::MAX);
}

#[test]
fn a_guest_write_to_a_recorded_byte_is_refused_while_the_kernel_enables_the_walked_sources() {
    let mut mem = walked(KERNEL_ENABLE);
    let hash = mem.content_hash();
    let refused = guest_write(&mut mem, TABLE + TABLE_BYTES - 4, 1);
    assert!(
        matches!(refused, Err(MemError::RegisterChangeUnsettled { addr, .. }) if addr == TABLE + TABLE_BYTES - 4),
        "{refused:?}"
    );
    assert_eq!(mem.content_hash(), hash);
}

#[test]
fn a_guest_write_to_a_recorded_byte_forgets_the_walk_while_the_walked_sources_are_disabled() {
    let mut mem = walked(0);
    assert_eq!(guest_write(&mut mem, TABLE, 1), Ok(1));
    assert_eq!(status(&mem).known & WALKED, 0);
    assert_eq!(status(&mem).known | WALKED, u32::MAX);
}

#[test]
fn a_host_or_guest_write_beside_the_recorded_bytes_keeps_the_walked_sources() {
    let mut mem = walked(KERNEL_ENABLE);
    mem.apply_commit(range(TABLE + TABLE_BYTES, 4), &[0, 0, 0, 1])
        .unwrap();
    assert_eq!(guest_write(&mut mem, TABLE + TABLE_BYTES + 4, 1), Ok(1));
    assert_eq!(status(&mem), RegisterWord::known(0));
}

#[test]
fn a_remap_of_the_controllers_window_is_refused_while_the_kernel_enables_the_walked_sources() {
    let mut mem = walked(KERNEL_ENABLE);
    let refused = mem.apply_dma_window_change(DmaWindowChange::Map(WINDOW));
    assert!(
        matches!(
            refused,
            Err(MemError::RegisterWindowChangeUnsettled {
                bus: 1,
                device: 1,
                ..
            })
        ),
        "{refused:?}"
    );
    assert_eq!(status(&mem), RegisterWord::known(0));
}

#[test]
fn a_remap_of_the_controllers_window_forgets_the_walk_while_the_walked_sources_are_disabled() {
    let mut mem = walked(0);
    mem.apply_dma_window_change(DmaWindowChange::Map(WINDOW))
        .unwrap();
    assert_eq!(status(&mem).known & WALKED, 0);
    assert_eq!(status(&mem).known | WALKED, u32::MAX);
}

/// A batch that writes the first word of the recorded table, then stores
/// HcHCCA over a walk of other memory.
fn write_then_move_hcca(mem: &mut GuestMemory) -> Result<usize, MemError> {
    let mut staging = StagingMemory::new();
    staging.stage(StagedWrite::new(range(TABLE, 4), &1u32.to_be_bytes()));
    let elsewhere = WINDOW.bus_address as u32 + 0x100;
    staging.stage(StagedWrite::new(
        range(BASE + REGISTERS[HCCA], 4),
        &elsewhere.to_be_bytes(),
    ));
    staging.drain_into(mem)
}

#[test]
fn the_expiry_forgets_the_walk_before_the_store_of_a_batch_that_wrote_a_recorded_byte() {
    let mut mem = walked_with(0, walk_on_store_unexpired, Some(expire_walk::<0>));
    assert_eq!(write_then_move_hcca(&mut mem), Ok(2));
    assert_eq!(status(&mem).known & WALKED, 0);
}

#[test]
fn the_rule_forgets_the_walk_for_an_earlier_write_of_its_batch_that_no_expiry_ran_for() {
    let mut mem = walked_with(0, walk_on_store, None);
    assert_eq!(write_then_move_hcca(&mut mem), Ok(2));
    assert_eq!(status(&mem).known & WALKED, 0);
}
