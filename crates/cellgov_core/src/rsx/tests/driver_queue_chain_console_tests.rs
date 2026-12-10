//! Runs of driver-queue methods into one cleared flag word, held against
//! the reference console.
//!
//! The `rsx_driver_queue_chain` probe
//! (`tests/micro/rsx/rsx_driver_queue_chain/ppu/main.c`) clears each head
//! slot's flag word once and sends every argument 0..31 in turn, each in
//! its own flush with a set reference behind it. Then it clears the word
//! and sends arguments 32 and 0xFFFFFFFF back to back in one flush. This
//! file lays the same words into guest memory, drains each flush with
//! `rsx_advance` and the default handler table, and compares the word
//! CellGov holds with the capture.

use super::*;
use crate::rsx::method::{GCM_DRIVER_QUEUE as DRIVER_QUEUE, NV406E_SET_REFERENCE, NV_COUNT_SHIFT};
use cellgov_ps3_abi::lv2::rsx::driver_info;

const PROBE: &str = "rsx_driver_queue_chain";
const HEADS: usize = driver_info::DRIVER_QUEUE_SLOTS;
const CHAIN: usize = 32;
const PAIR_ARGS: [u32; 2] = [32, 0xFFFF_FFFF];
const FLUSHES_PER_HEAD: usize = CHAIN + 1;
const FLUSHES: usize = HEADS * FLUSHES_PER_HEAD;

/// The IO offset of the first command word. The drain does not depend
/// on it.
const FIFO_BASE: u32 = 0x1000;

// Frame word indices, from the probe's manifest.
const W_ALLOC_RC: usize = 0;
const W_RSXINIT_RC: usize = 1;
const W_SANITY_OK: usize = 6;
const W_WRITABLE: usize = 14;
const W_FIRST_FAIL: usize = 17;
const W_METHODS_SENT: usize = 22;
const W_HEADS_DONE: usize = 23;
const W_DRAIN_OK: usize = 25;
const W_REF_FIRST: usize = 27;
const W_CHAINS: usize = 28;
const CHAIN_WORDS: usize = 5;
const W_PAIRS: usize = W_CHAINS + CHAIN_WORDS * CHAIN * HEADS;
const PAIR_WORDS: usize = 6;
const W_END_SNAP: usize = W_PAIRS + PAIR_WORDS * HEADS;
const W_POLLS: usize = W_END_SNAP + 3 * HEADS;
const W_START_SNAP: usize = W_POLLS + FLUSHES + 1;

/// One flush of the probe: its head slot, its driver-queue arguments, and
/// the flag word the console read before it, as soon as its reference
/// landed and after the sleep.
#[derive(Debug, Clone)]
struct Flush {
    head: usize,
    args: Vec<u32>,
    before: u32,
    at_reference: u32,
    after_sleep: u32,
}

/// The capture's words, after the checks that the console ran every
/// flush.
fn console_words() -> Vec<u32> {
    let path = cellgov_micro_suite::required_capture!(PROBE, "cgov_frame.bin");
    let words: Vec<u32> = cellgov_micro_suite::frame_payload(&path)
        .chunks_exact(4)
        .map(|w| u32::from_be_bytes(w.try_into().expect("4 bytes")))
        .collect();
    assert_eq!(words[W_ALLOC_RC], 0, "sysMemoryAllocate");
    assert_eq!(words[W_RSXINIT_RC], 0, "rsxInit");
    assert_eq!(words[W_SANITY_OK], 1, "the driver-info sanity words");
    assert_eq!(words[W_WRITABLE], 1, "the head flag words are writable");
    assert_eq!(words[W_FIRST_FAIL], 0, "no step failed");
    assert_eq!(words[W_METHODS_SENT], (HEADS * (CHAIN + 2)) as u32);
    assert_eq!(words[W_HEADS_DONE], HEADS as u32);
    assert_eq!(words[W_DRAIN_OK], 1, "get reached put");
    words
}

/// Every flush, in the order the probe sent them.
fn flushes(words: &[u32]) -> Vec<Flush> {
    let mut out = Vec::with_capacity(FLUSHES);
    for h in 0..HEADS {
        for i in 0..CHAIN {
            let at = W_CHAINS + CHAIN_WORDS * (CHAIN * h + i);
            assert_eq!(words[at] as usize, h, "chain record {h}/{i}: head");
            out.push(Flush {
                head: h,
                args: vec![words[at + 1]],
                before: words[at + 2],
                at_reference: words[at + 3],
                after_sleep: words[at + 4],
            });
        }
        let at = W_PAIRS + PAIR_WORDS * h;
        assert_eq!(words[at] as usize, h, "pair record {h}: head");
        out.push(Flush {
            head: h,
            args: PAIR_ARGS.to_vec(),
            before: words[at + 1],
            at_reference: words[at + 2],
            after_sleep: words[at + 4],
        });
    }
    out
}

fn hdr(method: u16, count: u32) -> u32 {
    (count << NV_COUNT_SHIFT) | method as u32
}

/// What CellGov holds after one flush's drain.
struct Drained {
    outcome: RsxAdvanceOutcome,
    reference: u32,
    effects: Vec<Effect>,
}

/// Drains the flushes one at a time, as the probe sends them: each
/// driver-queue method of the flush, then a set reference of
/// `first_ref + f`.
fn drain(flushes: &[Flush], first_ref: u32) -> Vec<Drained> {
    let mut words: Vec<u32> = Vec::new();
    let mut ends: Vec<u32> = Vec::with_capacity(flushes.len());
    for (f, reference) in flushes.iter().zip(first_ref..) {
        let head = u16::try_from(f.head).expect("a head slot");
        for &arg in &f.args {
            words.extend([hdr(DRIVER_QUEUE + 4 * head, 1), arg]);
        }
        words.extend([hdr(NV406E_SET_REFERENCE, 1), reference]);
        ends.push(FIFO_BASE + 4 * words.len() as u32);
    }
    let mut memory = GuestMemory::new(0x8000);
    let range = ByteRange::new(GuestAddr::new(FIFO_BASE as u64), words.len() as u64 * 4).unwrap();
    let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_be_bytes()).collect();
    memory.apply_commit(range, &bytes).unwrap();

    let table = NvMethodTable::with_default_handlers();
    let mut cursor = RsxFifoCursor::new();
    cursor.set_get(FIFO_BASE);
    let mut sem_offsets = RsxSemaphoreOffsets::default();
    let mut call_stack = RsxCallStack::new();
    let mut drained = Vec::with_capacity(flushes.len());
    for &end in &ends {
        cursor.set_put(end);
        let mut effects: Vec<Effect> = Vec::new();
        let outcome = rsx_advance(
            &memory,
            &IoMap::IDENTITY,
            &mut cursor,
            &mut sem_offsets,
            0,
            &mut call_stack,
            &table,
            &mut effects,
            GuestTicks::ZERO,
        );
        drained.push(Drained {
            outcome,
            reference: cursor.current_reference(),
            effects,
        });
    }
    drained
}

/// The flag word CellGov holds after each flush: the bits of each
/// effect ORed into the word the PPU cleared before the head's chain or
/// pair.
fn cellgov_words(flushes: &[Flush], drained: &[Drained]) -> Vec<u32> {
    let mut word = 0;
    let mut out = Vec::with_capacity(flushes.len());
    for (k, (f, d)) in flushes.iter().zip(drained).enumerate() {
        if k % FLUSHES_PER_HEAD == 0 || k % FLUSHES_PER_HEAD == CHAIN {
            word = 0;
        }
        for e in &d.effects {
            let Effect::RsxDriverQueueFlags { slot, bits } = *e else {
                panic!("flush {k}: {e:?}");
            };
            assert_eq!(usize::from(slot), f.head, "flush {k}: slot");
            word |= bits;
        }
        out.push(word);
    }
    out
}

/// The flushes whose flag word CellGov holds wrong.
///
/// CellGov has no display-refresh clock. The console clears the flip
/// head's driver-queue pending bit about once a display refresh, and
/// CellGov keeps the bit set. At each listed flush and reading, CellGov
/// holds that bit set where the console holds it clear. The check fails
/// on these differences:
///
/// - a difference at a flush and reading that this list does not hold
/// - a difference in any other bit at a listed flush and reading
/// - a listed flush and reading whose word now matches the console
///
/// A fix removes its entries from the list. Each entry is a flush index
/// and `true` for the reading after the sleep, `false` for the reading as
/// soon as the reference landed.
const KNOWN_PENDING_BIT_DEFECT: &[(usize, bool)] =
    &[(34, true), (43, true), (51, true), (59, true)];

#[test]
fn every_flush_drains_dispatches_its_methods_and_lands_its_reference() {
    let words = console_words();
    let flushes = flushes(&words);
    let first_ref = words[W_REF_FIRST];
    for (k, (f, d)) in flushes.iter().zip(drain(&flushes, first_ref)).enumerate() {
        assert_eq!(d.outcome.stop, RsxAdvanceStop::Reached, "flush {k}");
        assert_eq!(d.reference, first_ref + k as u32, "flush {k}");
        assert_eq!(d.outcome.methods_unknown, 0, "flush {k}");
        assert_eq!(
            d.outcome.methods_dispatched as usize,
            f.args.len() + 1,
            "flush {k}"
        );
        assert_eq!(d.outcome.set_references_dispatched, 1, "flush {k}");
        assert_eq!(
            d.effects.len(),
            f.args.len(),
            "flush {k}: one effect per method"
        );
    }
}

#[test]
fn each_flush_leaves_its_head_word_as_on_the_console() {
    let words = console_words();
    let flushes = flushes(&words);
    let drained = drain(&flushes, words[W_REF_FIRST]);
    let cellgov = cellgov_words(&flushes, &drained);
    let pending = driver_info::DRIVER_QUEUE_PENDING;
    let mut differ: Vec<(usize, bool)> = Vec::new();
    for (k, (f, &word)) in flushes.iter().zip(&cellgov).enumerate() {
        if k % FLUSHES_PER_HEAD == 0 || k % FLUSHES_PER_HEAD == CHAIN {
            assert_eq!(f.before, 0, "flush {k}: the word the PPU cleared");
        }
        for (after_sleep, console) in [(false, f.at_reference), (true, f.after_sleep)] {
            if word == console {
                continue;
            }
            assert_eq!(
                (f.head, word & pending, word & !pending),
                (driver_info::FLIP_HEAD, pending, console),
                "flush {k} (sleep {after_sleep}): head {} arguments {:x?}",
                f.head,
                f.args
            );
            differ.push((k, after_sleep));
        }
    }
    assert_eq!(
        differ, KNOWN_PENDING_BIT_DEFECT,
        "the known defect changed; update KNOWN_PENDING_BIT_DEFECT"
    );
}

#[test]
fn a_pair_flush_writes_only_its_head_word_on_cellgov_and_on_the_console() {
    // The console's words just below and above each head word after the
    // pair equal those it read before any method. CellGov emits one
    // effect per method of the pair, for its own slot.
    let words = console_words();
    assert_eq!(words.len(), W_START_SNAP + 3 * HEADS, "frame words");
    let flushes = flushes(&words);
    let drained = drain(&flushes, words[W_REF_FIRST]);
    for h in 0..HEADS {
        let at = W_PAIRS + PAIR_WORDS * h;
        let start = W_START_SNAP + 3 * h;
        assert_eq!(words[at + 3], words[start], "head {h}: the word below");
        assert_eq!(words[at + 5], words[start + 2], "head {h}: the word above");
        let k = FLUSHES_PER_HEAD * h + CHAIN;
        let slots: Vec<usize> = drained[k]
            .effects
            .iter()
            .map(|e| match *e {
                Effect::RsxDriverQueueFlags { slot, .. } => usize::from(slot),
                _ => panic!("flush {k}: {e:?}"),
            })
            .collect();
        assert_eq!(slots, [h, h], "flush {k}: the pair's effects");
    }
}
