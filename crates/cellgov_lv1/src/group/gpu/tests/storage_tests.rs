use super::*;
use crate::{allocated_storage, page_table_storage, shadow_storage, HypercallRefusal, Hypervisor};
use cellgov_event::UnitId;
use cellgov_mem::{DmaView, OwnedBytes, RegisterStore, RegisterWord};
use cellgov_ps3_abi::lv1::call::{
    GPU_CONTEXT_ALLOCATE, GPU_CONTEXT_ATTRIBUTE, GPU_CONTEXT_FREE, GPU_CONTEXT_INTR,
    GPU_MEMORY_ALLOCATE, GPU_OPEN,
};
use cellgov_time::GuestTicks;

use super::super::display_event::tests::raise;

pub(in crate::group::gpu) const FIRST_CONTEXT: u64 = 0x5555_5555;

/// A 4.93 hypervisor and the memory that its answers write.
pub(in crate::group::gpu) struct Machine {
    pub(in crate::group::gpu) hv: Hypervisor,
    pub(in crate::group::gpu) mem: GuestMemory,
}

impl Machine {
    /// The machine at the kernel's `gpu_open`, which follows the calls that
    /// take the object ids 2 to 25.
    pub(in crate::group::gpu) fn at_gpu_open() -> Self {
        let mut hv = Hypervisor::new();
        hv.set_firmware("4.93");
        hv.hold_boot_objects_below(26);
        let regions = vec![page_table_storage(), shadow_storage(), allocated_storage()];
        let mut mem = GuestMemory::from_regions(regions).expect("the storages");
        install_gpu_memory(&mut mem, "4.93").expect("the GPU's memory");
        Self { hv, mem }
    }

    /// The machine with the GPU open and one memory allocation of 1 MB.
    pub(in crate::group::gpu) fn with_memory() -> Self {
        let mut machine = Self::at_gpu_open();
        assert_eq!(machine.call(GPU_OPEN, &[]), 0);
        assert_eq!(machine.call(GPU_MEMORY_ALLOCATE, &[0x10_0000]), 0);
        machine
    }

    pub(in crate::group::gpu) fn dispatch(
        &mut self,
        number: u64,
        registers: &[u64],
    ) -> HypercallDisposition {
        let mut inputs = [0; 8];
        inputs[..registers.len()].copy_from_slice(registers);
        let request = HypercallRequest {
            unit: UnitId::new(1),
            number,
            inputs,
            pc: 0x8000_0000_000E_BE48,
            lr: 0,
            thread: Some(1),
            problem_state: false,
            tick: GuestTicks::new(49_263),
            time_base: 0,
        };
        self.hv.dispatch_with(&request, &self.mem)
    }

    /// Sends the call, commits the writes of its answer and gives r3.
    pub(in crate::group::gpu) fn call(&mut self, number: u64, registers: &[u64]) -> u64 {
        let disposition = self.dispatch(number, registers);
        let HypercallDisposition::Answered(answer) = disposition else {
            panic!("not answered: {disposition:?}");
        };
        for effect in &answer.effects {
            let Effect::SharedWriteIntent { range, bytes, .. } = effect else {
                panic!("not a write: {effect:?}");
            };
            self.mem
                .apply_commit(*range, bytes.bytes())
                .expect("commit");
        }
        answer.r3
    }

    pub(in crate::group::gpu) fn words(&self, at: u64, count: u64) -> Vec<u32> {
        let range = ByteRange::new(GuestAddr::new(at), count * 4).expect("range");
        let bytes = self.mem.read(range).expect("storage");
        let words = bytes.as_chunks::<4>().0.iter();
        words.map(|&word| u32::from_be_bytes(word)).collect()
    }
}

#[test]
fn each_byte_of_the_gpu_s_windows_is_storage_or_an_unmodelled_span() {
    // [OFW-4.93 lv1 a:0x219338-0x219378] gives the two windows.
    let windows = [
        (0x280_0000_0000, 0x280_0200_0000),
        (0x280_8000_0000, 0x280_9000_0000),
    ];
    let mem = Machine::at_gpu_open().mem;
    let spans = mem.unmodelled_spans().iter().copied();
    let regions = mem.regions().map(|r| (r.base(), r.base() + r.size()));
    let mut parts: Vec<_> = regions.chain(spans).collect();
    parts.sort_unstable();
    for (start, end) in windows {
        let inside: Vec<_> = parts
            .iter()
            .filter(|&&(first, _)| (start..end).contains(&first))
            .collect();
        let mut next = start;
        for &&(first, last) in &inside {
            assert_eq!(first, next, "{inside:x?}");
            next = last;
        }
        assert_eq!(next, end);
    }
    let stored: Vec<_> = mem
        .regions()
        .filter(|r| r.is_caching_inhibited())
        .map(|r| (r.base(), r.size()))
        .collect();
    assert_eq!(
        stored,
        [
            (0x280_00C0_0040, 0xC),
            (0x280_00C0_1040, 0xC),
            (0x280_00C0_2040, 0xC),
            (0x280_8000_0000, 0xFE0_0000),
            (0x280_8FE0_0000, 0x1200),
            (0x280_8FE0_1400, 0x8000),
            (0x280_8FE1_0000, 0x1200),
            (0x280_8FE1_1400, 0x8000),
            (0x280_8FE2_0000, 0x1200),
            (0x280_8FE2_1400, 0x8000),
            (0x280_8FF1_0000, 0x1000),
            (0x280_8FF2_0000, 0x14),
        ]
    );
}

#[test]
fn two_far_words_of_the_allocatable_memory_keep_their_own_values() {
    let mut machine = Machine::at_gpu_open();
    assert_eq!(machine.call(GPU_OPEN, &[]), 0);
    assert_eq!(machine.call(GPU_MEMORY_ALLOCATE, &[0xFE0_0000]), 0);
    // The last page of the first and of the last megabyte.
    let places = [0x280_800F_F010, 0x280_8FDF_F010];
    for (at, value) in places.into_iter().zip([1_u32, 2]) {
        assert_eq!(machine.words(at - 0x10, 0x400), [0; 0x400]);
        let word = ByteRange::new(GuestAddr::new(at), 4).expect("range");
        let stored = value.to_be_bytes();
        machine.mem.apply_commit(word, &stored).expect("the store");
    }
    assert_eq!(machine.words(places[0] - 4, 3), [0, 1, 0]);
    assert_eq!(machine.words(places[1] - 4, 3), [0, 2, 0]);
}

#[test]
fn an_unread_firmware_gets_no_gpu_memory() {
    let mut mem = GuestMemory::new(0x1000);
    let before = mem.regions().count();
    install_gpu_memory(&mut mem, "4.92").expect("no part to refuse");
    assert_eq!(mem.regions().count(), before);
    assert!(mem.unmodelled_spans().is_empty());
}

/// - [OFW-4.93 lv1 a:0x214548-0x214590] fills the labels.
/// - [OFW-4.93 lv1 a:0x2144B0-0x214534] fills the notifiers.
/// - [OFW-4.93 lv1 a:0x214624-0x214654] fills the reports.
/// - [OFW-4.93 lv1 a:0x2147B0-0x2147E8] fills the driver info block.
/// - [OFW-4.93 lv1 a:0x210FC8-0x210FF8] merges the block's flip status word.
/// - [OFW-4.93 lv1 a:0x213410-0x2134B0] stores a label in each context.
/// - [OFW-4.93 lv1 a:0x2158A4-0x2158B4] fills it again after a free.
#[test]
fn a_context_s_memory_holds_what_lv1_writes_until_its_free() {
    const BLOCK: u64 = GPU_LV1_AREA_BASE + 0x4000;
    const REPORTS: u64 = 0x280_8FE1_0000;
    let mut machine = Machine::with_memory();
    let context = [0x5A5A_5A5A, 0x820];
    assert_eq!(machine.call(GPU_CONTEXT_ALLOCATE, &context), 0);
    assert_eq!(machine.words(BLOCK, 1), [0], "slot 0 leaves slot 1's block");
    assert_eq!(machine.call(GPU_CONTEXT_ALLOCATE, &context), 0);
    assert_eq!(machine.words(BLOCK, 4), [529, 0x34, 0x10_0000, 1]);
    let label = [0x1337_C0D3, 0x1337_BABE, 0x1337_BEEF, 0x1337_F001];
    assert_eq!(machine.words(REPORTS, 0x400), label.repeat(0x100));
    let notify = [u32::MAX, u32::MAX, 0, 0];
    assert_eq!(machine.words(REPORTS + 0x1000, 0x80), notify.repeat(0x20));
    let report = [u32::MAX, u32::MAX, 0, u32::MAX];
    assert_eq!(
        machine.words(REPORTS + 0x1400, 0x2000),
        report.repeat(0x800)
    );

    let second = FIRST_CONTEXT ^ 1;
    let flip = [second, 0x10A, 2, 0, 0x8000_0001];
    // The write is from the caller, at the time of its call.
    let called = machine.dispatch(GPU_CONTEXT_ATTRIBUTE, &flip);
    let HypercallDisposition::Answered(answer) = called else {
        panic!("not answered: {called:?}");
    };
    let write = Effect::SharedWriteIntent {
        range: ByteRange::new(GuestAddr::new(BLOCK + 0x1140), 4).expect("range"),
        bytes: WritePayload::new(0x8000_0001_u32.to_be_bytes().to_vec()),
        source: UnitId::new(1),
        source_time: GuestTicks::new(49_263),
    };
    assert_eq!(answer.effects, [write]);
    assert_eq!(machine.call(GPU_CONTEXT_ATTRIBUTE, &flip), 0);
    assert_eq!(machine.words(BLOCK + 0x1140, 1), [0x8000_0001]);
    let word = ByteRange::new(GuestAddr::new(BLOCK + 0x1140), 4).expect("range");
    let stored = 0x4000_0003_u32.to_be_bytes();
    machine
        .mem
        .apply_commit(word, &stored)
        .expect("the partition's store");
    let merge = [second, 0x10A, 2, 0xFFFF_FFFE, 0x10];
    assert_eq!(machine.call(GPU_CONTEXT_ATTRIBUTE, &merge), 0);
    assert_eq!(machine.words(BLOCK + 0x1140, 1), [0x4000_0012]);

    // The operation 0x400 takes the low words of the index and the value.
    let store = [second, 0x400, 1 << 32 | 15, 1 << 32 | 7];
    assert_eq!(machine.call(GPU_CONTEXT_ATTRIBUTE, &store), 0);
    for reports in [REPORTS - 0x1_0000, REPORTS] {
        let last = machine.words(reports + 0xE0, 12);
        assert_eq!(last, [label, [7; 4], label].concat(), "{reports:#x}");
    }

    assert_eq!(machine.call(GPU_CONTEXT_FREE, &[second]), 0);
    let freed = machine.words(BLOCK, 0x1000);
    assert_eq!(freed[..0x2BA0 / 4], [u32::MAX; 0x2BA0 / 4]);
    assert_eq!(freed[0x2BA0 / 4..], [0; (0x4000 - 0x2BA0) / 4]);
    assert_eq!(machine.words(GPU_LV1_AREA_BASE, 1), [529], "slot 0 stays");
}

/// - [OFW-4.93 lv1 a:0x21CB58-0x21CB90] fills the words before each context.
/// - [OFW-4.93 lv1 a:0x220B9C-0x220BC0] clears the words of a new channel.
/// - [OFW-4.93 lv1 a:0x215468-0x2154C4] stores the words of a set-up.
/// - [OFW-4.93 lv1 a:0x21568C-0x2156B8] stores 0 in the words at a free.
#[test]
fn a_context_s_fifo_words_hold_the_last_set_up_until_its_free() {
    const WORDS: u64 = 0x280_00C0_1040;
    let mut machine = Machine::with_memory();
    let context = [0x5A5A_5A5A, 0x820];
    assert_eq!(machine.call(GPU_CONTEXT_ALLOCATE, &context), 0);
    assert_eq!(machine.words(WORDS, 3), [0xDEAD_BEEF; 3]);
    assert_eq!(machine.call(GPU_CONTEXT_ALLOCATE, &context), 0);
    assert_eq!(machine.words(WORDS, 3), [0; 3]);
    let set_up = [FIRST_CONTEXT ^ 1, 1, 0x2000, 0x1000, 5];
    assert_eq!(machine.call(GPU_CONTEXT_ATTRIBUTE, &set_up), 0);
    assert_eq!(machine.words(WORDS, 3), [0x2000, 0x1000, 5]);
    assert_eq!(machine.words(WORDS - 0x1000, 3), [0; 3], "slot 0 stays");
    assert_eq!(machine.call(GPU_CONTEXT_FREE, &[FIRST_CONTEXT ^ 1]), 0);
    assert_eq!(machine.words(WORDS, 3), [0; 3]);
}

fn refuse_stores(_: &mut [RegisterWord], _: usize, _: RegisterStore, _: DmaView<'_>) -> bool {
    false
}

fn at_word(words: &[RegisterWord]) -> OwnedBytes {
    ByteRange::new(GuestAddr::new(u64::from(words[0].value)), 4)
        .map_or(OwnedBytes::Unnamed, OwnedBytes::Range)
}

/// Gives a device the word at `offset` in the GPU memory of lv1.
pub(in crate::group::gpu) fn own_word(mem: &mut GuestMemory, offset: u64) {
    const FILE: u64 = 0x240_0381_0010;
    let owned = u32::try_from(GPU_LV1_AREA_BASE + offset).expect("a word");
    mem.declare_unmodelled(FILE - 0x10, 0x1000).expect("span");
    mem.declare_registers(&[(FILE, RegisterWord::known(owned))], refuse_stores)
        .expect("registers");
    mem.declare_register_owner(FILE, at_word).expect("owner");
}

#[test]
fn a_call_that_reads_a_word_of_a_driver_info_block_that_a_device_owns_is_refused() {
    let merge: &[u64] = &[FIRST_CONTEXT, 0x10A, 0, u64::from(u32::MAX), 1];
    // Each row: the call, the offset of the owned word in the block and the
    // reason of the refusal.
    let rows = [
        (
            GPU_CONTEXT_ATTRIBUTE,
            merge,
            0x10C0,
            "a flip status word of a driver info block with a byte whose value a device owns",
        ),
        (
            GPU_CONTEXT_INTR,
            &[FIRST_CONTEXT],
            0x12BC,
            "a word of a driver info block with a byte whose value a device owns",
        ),
    ];
    for (number, registers, offset, reason) in rows {
        let mut machine = Machine::with_memory();
        let context = [0x5A5A_5A5A, 0x820];
        assert_eq!(machine.call(GPU_CONTEXT_ALLOCATE, &context), 0);
        own_word(&mut machine.mem, offset);
        let refused = machine.dispatch(number, registers);
        let HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput { what, .. }) = refused
        else {
            panic!("not refused: {refused:?}");
        };
        assert_eq!(what.thing, reason, "{offset:#x}");
    }
}

#[test]
fn a_memory_with_no_gpu_part_gets_no_write() {
    let mut machine = Machine::at_gpu_open();
    machine.mem = GuestMemory::from_regions(vec![page_table_storage()]).expect("storage");
    let calls: [(u64, &[u64]); 3] = [
        (GPU_OPEN, &[]),
        (GPU_MEMORY_ALLOCATE, &[0x10_0000]),
        // A mode whose context gets the cause of a display event.
        (GPU_CONTEXT_ALLOCATE, &[0x5A5A_5A5A, 0x200]),
    ];
    for (number, registers) in calls {
        let disposition = machine.dispatch(number, registers);
        let HypercallDisposition::Answered(answer) = disposition else {
            panic!("not answered: {disposition:?}");
        };
        assert_eq!((answer.r3, answer.effects.len()), (0, 0), "{number}");
    }
    let answer = raise(&mut machine, 0).expect("the event");
    assert!(answer.effects.is_empty(), "{:?}", answer.effects);
}
