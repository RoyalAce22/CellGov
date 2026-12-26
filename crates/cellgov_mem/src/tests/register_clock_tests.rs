//! A register word that moves with guest time: its value at a load, the
//! time that a rule gets, and the hash.

use super::*;
use crate::{GuestAddr, PageSize, Region, StagedWrite, StagingMemory};

const SPAN: (u64, u64) = (0x240_0381_0000, 0x1_0000);
const START: u64 = SPAN.0 + 0x10;
const COUNT: u64 = SPAN.0 + 0x14;
const READER: u64 = 0x8000;

/// The low byte of the counting word is known.
const COUNT_WORD: RegisterWord = RegisterWord {
    value: 7,
    known: 0xFF,
};

/// A store to the start word keeps the time of the store in it. A store to
/// the counting word sets the number that the count starts from.
fn start(words: &mut [RegisterWord], index: usize, store: RegisterStore, dma: DmaView<'_>) -> bool {
    if index == 0 {
        words[0] = RegisterWord::known(dma.tick().0 as u32);
    } else {
        words[index].value = store.value & words[index].known;
    }
    true
}

/// After the start, the second word counts one for each 10 ticks.
fn count(words: &[RegisterWord], tick: RegisterTick) -> Option<(usize, u32)> {
    let started = words[0];
    let passed = tick.0.saturating_sub(u64::from(started.value));
    (started.known != 0).then(|| (1, words[1].value + (passed / 10) as u32))
}

fn memory() -> GuestMemory {
    let mut mem =
        GuestMemory::from_regions(vec![Region::new(0, 0x1000, "main", PageSize::Page4K)]).unwrap();
    mem.declare_unmodelled(SPAN.0, SPAN.1).unwrap();
    let words = [(START, RegisterWord::UNKNOWN), (COUNT, COUNT_WORD)];
    mem.declare_registers(&words, start).unwrap();
    mem.declare_register_reader(COUNT, READER, 0xFF, None)
        .unwrap();
    mem.declare_register_clock(COUNT, count).unwrap();
    mem
}

/// A memory whose device a store started at `tick`.
fn started(tick: u64) -> GuestMemory {
    let mut mem = memory();
    mem.set_register_tick(RegisterTick(tick));
    store_start(&mut mem);
    mem
}

fn store_start(mem: &mut GuestMemory) {
    store(mem, START, 1);
}

fn store(mem: &mut GuestMemory, real: u64, value: u32) {
    let mut staging = StagingMemory::new();
    let range = ByteRange::new(GuestAddr::new(real), 4).unwrap();
    staging.stage(StagedWrite::new(range, &value.to_be_bytes()));
    staging.drain_into(mem).unwrap();
}

fn load(mem: &GuestMemory) -> u32 {
    let (_, bytes) = mem.register_read(COUNT, READER).expect("a known word");
    u32::from_be_bytes(bytes.try_into().unwrap())
}

#[test]
fn a_load_gets_the_moving_word_at_the_memorys_tick() {
    let mut mem = started(100);
    assert!(mem.has_register_clock());
    // (the tick, the loaded word); the known bits limit the count to 0xFF.
    let cases = [
        (100, 7),
        (109, 7),
        (110, 8),
        (50, 7),
        (2580, 0xFF),
        (2590, 0),
    ];
    for (tick, word) in cases {
        mem.set_register_tick(RegisterTick(tick));
        assert_eq!(load(&mem), word, "tick {tick}");
    }
    // A load right after a store gets the count at the tick of the store.
    mem.set_register_tick(RegisterTick(500));
    store(&mut mem, COUNT, 9);
    assert_eq!(load(&mem), 49);
}

#[test]
fn guest_time_moves_no_hash_and_no_state_of_the_moving_word() {
    let mut mem = started(100);
    let hash = mem.content_hash();
    mem.set_register_tick(RegisterTick(500));
    assert_eq!(load(&mem), 47);
    assert_eq!(mem.register_word(COUNT), Some(COUNT_WORD));
    assert_eq!(mem.content_hash(), hash);
    assert_eq!(mem.content_hash_from_scratch(), hash);
    assert_ne!(started(101).content_hash(), hash);
}

#[test]
fn a_reset_returns_the_moving_word_to_its_declared_value_and_the_time_to_zero() {
    let mut mem = started(100);
    mem.set_register_tick(RegisterTick(500));
    mem.reset_for_reuse();
    assert_eq!(load(&mem), 7);
    // This start keeps the time that the reset left.
    store_start(&mut mem);
    mem.set_register_tick(RegisterTick(30));
    assert_eq!(load(&mem), 10);
}
