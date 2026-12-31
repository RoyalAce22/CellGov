//! The end of a device's action at a guest time: the next time over all
//! register files, the words after the end, and the hash.

use super::super::{DmaView, RegisterStore};
use super::*;
use crate::{ByteRange, GuestAddr, StagedWrite, StagingMemory};

const SPAN: (u64, u64) = (0x240_0381_0000, 0x1_0000);
const FIRST: u64 = SPAN.0 + 0x10;
const SECOND: u64 = SPAN.0 + 0x20;

/// A store starts an action that ends `value` ticks after the store. The
/// word holds the time of the end while the action runs.
fn start(words: &mut [RegisterWord], _: usize, store: RegisterStore, dma: DmaView<'_>) -> bool {
    words[0] = RegisterWord::known(dma.tick().0 as u32 + store.value);
    true
}

/// The timer of a file whose one word holds the time of the end, and is not
/// known while no action runs.
const TIMER: RegisterTimer = RegisterTimer {
    next: |words| (words[0].known != 0).then(|| RegisterTick(words[0].value.into())),
    end: |words, _| words[0] = RegisterWord::UNKNOWN,
};

/// A memory with two devices, each with [`TIMER`].
fn memory() -> GuestMemory {
    let mut mem = GuestMemory::new(0x1000);
    mem.declare_unmodelled(SPAN.0, SPAN.1).unwrap();
    for real in [FIRST, SECOND] {
        mem.declare_registers(&[(real, RegisterWord::UNKNOWN)], start)
            .unwrap();
        mem.declare_register_timer(real, TIMER).unwrap();
    }
    mem
}

fn store(mem: &mut GuestMemory, real: u64, value: u32) {
    let mut staging = StagingMemory::new();
    let range = ByteRange::new(GuestAddr::new(real), 4).unwrap();
    staging.stage(StagedWrite::new(range, &value.to_be_bytes()));
    staging.drain_into(mem).unwrap();
}

#[test]
fn an_action_ends_at_its_own_time_and_returns_the_hash_of_the_idle_device() {
    let mut mem = memory();
    let idle = mem.content_hash();
    assert_eq!(mem.next_register_action(), None);
    mem.set_register_tick(RegisterTick(100));
    store(&mut mem, SECOND, 30);
    store(&mut mem, FIRST, 50);
    let running = mem.content_hash();
    // Each row: the tick of the call, and the next end after it.
    let rows = [
        (129, Some(130)),
        (130, Some(150)),
        (149, Some(150)),
        (151, None),
    ];
    assert_eq!(mem.next_register_action(), Some(RegisterTick(130)));
    for (tick, next) in rows {
        mem.end_register_actions(RegisterTick(tick));
        let got = mem.next_register_action();
        assert_eq!(got, next.map(RegisterTick), "tick {tick}");
        assert_eq!(mem.content_hash(), mem.content_hash_from_scratch());
    }
    assert_ne!(running, idle);
    assert_eq!(mem.content_hash(), idle);
}

#[test]
fn a_timer_needs_a_register_word_and_the_guest_time() {
    let mut mem = memory();
    let real = SPAN.0;
    let refused = mem.declare_register_timer(real, TIMER);
    assert_eq!(refused, Err(MemError::NoRegisterWord { real }));
    // The runtime gives the guest time only to address space 0, and asserts
    // that no other space holds such a memory.
    assert!(mem.has_register_clock());
}
