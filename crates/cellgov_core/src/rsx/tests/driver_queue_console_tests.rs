//! The eight driver-queue methods, held against the reference console.
//!
//! The `rsx_driver_queue_flags` probe
//! (`tests/micro/rsx/rsx_driver_queue_flags/ppu/main.c`) sends 552
//! driver-queue methods (method `0xE940 + 4 * h` for head slot `h`), each
//! followed by a set reference of a fresh value. It reads the head's flag
//! word in the driver-info block before each method, as soon as the
//! reference lands, and again after a sleep. This file lays the same
//! words into guest memory, drains each record with `rsx_advance` and the
//! default handler table, and compares the result with the capture.

use super::*;
use crate::rsx::method::{NV406E_SET_REFERENCE, NV_COUNT_SHIFT};
use cellgov_ps3_abi::lv2::rsx::driver_info;

/// Head slot 0's driver-queue method. The method for head slot `h` is at
/// `DRIVER_QUEUE + 4 * h`.
const DRIVER_QUEUE: u16 = 0xE940;

/// The head slots the probe drives: one driver-queue method each.
const HEADS: usize = 8;

/// The records per head slot: 32 bit indices into a cleared word, 3
/// arguments above 31, 1 onto the completed-flip bit, then 32 bit indices
/// with no clear between them and 1 repeat.
const METHODS_PER_HEAD: usize = 69;
const METHODS: usize = HEADS * METHODS_PER_HEAD;

/// The bit the console sets for every driver-queue method, whatever the
/// argument. On the flip head it also clears asynchronously (once a
/// display refresh, as the capture shows), so a word read there may
/// lack it.
const QUEUED: u32 = 0x4000_0000;

/// The IO offset of the first command word. The probe records no IO
/// offset, and the drain does not depend on it.
const FIFO_BASE: u32 = 0x1000;

// Frame word indices, from the probe's `ppu/frame_layout.h`.
const W_ALLOC_RC: usize = 0;
const W_RSXINIT_RC: usize = 1;
const W_SANITY_OK: usize = 6;
const W_WRITABLE: usize = 14;
const W_FIRST_FAIL: usize = 17;
const W_METHODS_SENT: usize = 22;
const W_HEADS_DONE: usize = 23;
const W_DRAIN_OK: usize = 25;
const W_PA_ADDR: usize = 26;
const W_REF_FIRST: usize = 27;
const W_START_SNAP: usize = 28;
const SNAP_WORDS: usize = 3 * HEADS;
const W_METHODS: usize = W_START_SNAP + SNAP_WORDS;
const METHOD_WORDS: usize = 5;
const W_CLASS5: usize = W_METHODS + METHOD_WORDS * METHODS;

/// One method record of the capture.
#[derive(Debug, Clone, Copy)]
struct Record {
    head: u32,
    arg: u32,
    before: u32,
    at_reference: u32,
    after_sleep: u32,
}

fn record(words: &[u32], m: usize) -> Record {
    let at = W_METHODS + METHOD_WORDS * m;
    Record {
        head: words[at],
        arg: words[at + 1],
        before: words[at + 2],
        at_reference: words[at + 3],
        after_sleep: words[at + 4],
    }
}

/// The probe's payload, as big-endian u32 words.
///
/// The result is `None` when the probe has no capture under the reference
/// profile.
fn console_words() -> Option<Vec<u32>> {
    let path = cellgov_micro_suite::reference_capture!("rsx_driver_queue_flags", "cgov_frame.bin")?;
    let payload = cellgov_micro_suite::frame_payload(&path);
    Some(
        payload
            .chunks_exact(4)
            .map(|w| u32::from_be_bytes(w.try_into().expect("4 bytes")))
            .collect(),
    )
}

/// The capture's words, after the checks that the console ran every
/// record.
fn complete_console_words() -> Option<Vec<u32>> {
    let words = console_words()?;
    assert_eq!(words[W_ALLOC_RC], 0, "sysMemoryAllocate");
    assert_eq!(words[W_RSXINIT_RC], 0, "rsxInit");
    assert_eq!(words[W_SANITY_OK], 1, "the driver-info sanity words");
    assert_eq!(words[W_WRITABLE], 1, "the head flag words are writable");
    assert_eq!(words[W_FIRST_FAIL], 0, "no step failed");
    assert_eq!(words[W_METHODS_SENT], METHODS as u32);
    assert_eq!(words[W_HEADS_DONE], HEADS as u32);
    assert_eq!(words[W_DRAIN_OK], 1, "get reached put");
    Some(words)
}

fn hdr(method: u16, count: u32) -> u32 {
    (count << NV_COUNT_SHIFT) | method as u32
}

/// What CellGov holds after one record's drain.
struct Drained {
    outcome: RsxAdvanceOutcome,
    reference: u32,
    effects: Vec<Effect>,
}

/// Drains the capture's records one at a time, as the probe flushes them:
/// the driver-queue method, then a set reference of `first_ref + m`.
fn drain_records(records: &[Record], first_ref: u32) -> Vec<Drained> {
    let words: Vec<u32> = records
        .iter()
        .zip(first_ref..)
        .flat_map(|(r, reference)| {
            let head = u16::try_from(r.head).expect("a head slot");
            [
                hdr(DRIVER_QUEUE + 4 * head, 1),
                r.arg,
                hdr(NV406E_SET_REFERENCE, 1),
                reference,
            ]
        })
        .collect();
    let mut memory = GuestMemory::new(0x4000);
    let range = ByteRange::new(GuestAddr::new(FIFO_BASE as u64), words.len() as u64 * 4).unwrap();
    let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_be_bytes()).collect();
    memory.apply_commit(range, &bytes).unwrap();

    let table = NvMethodTable::with_default_handlers();
    let mut cursor = RsxFifoCursor::new();
    cursor.set_get(FIFO_BASE);
    let mut sem_offset = 0u32;
    let mut call_stack = RsxCallStack::new();
    let mut drained = Vec::with_capacity(records.len());
    for m in 0..records.len() {
        cursor.set_put(FIFO_BASE + 16 * (m as u32 + 1));
        let mut effects: Vec<Effect> = Vec::new();
        let outcome = rsx_advance(
            &memory,
            &IoMap::IDENTITY,
            &mut cursor,
            &mut sem_offset,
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

fn console_records(words: &[u32]) -> Vec<Record> {
    (0..METHODS).map(|m| record(words, m)).collect()
}

/// The flag word as the console holds it after a method, with the
/// flip head's asynchronously cleared bit masked out on that head.
fn settled(r: &Record, word: u32) -> u32 {
    if r.head as usize == driver_info::FLIP_HEAD {
        word & !QUEUED
    } else {
        word
    }
}

#[test]
fn every_driver_queue_method_drains_and_its_reference_lands() {
    let Some(words) = complete_console_words() else {
        return;
    };
    let records = console_records(&words);
    let first_ref = words[W_REF_FIRST];
    let drained = drain_records(&records, first_ref);
    for (m, d) in drained.iter().enumerate() {
        assert_eq!(d.outcome.stop, RsxAdvanceStop::Reached, "record {m}");
        assert_eq!(d.reference, first_ref + m as u32, "record {m}");
    }
}

#[test]
fn head_0_flag_word_is_at_the_abi_offset_and_each_head_runs_its_records_in_order() {
    let Some(words) = complete_console_words() else {
        return;
    };
    // The page-attribute call took head 0's flag word, at the ABI's
    // offset from the driver-info address the probe used (word 3).
    assert_eq!(
        words[W_PA_ADDR],
        words[3] + driver_info::HEAD_FLIP_FLAGS_OFFSET as u32
    );
    for (m, r) in console_records(&words).iter().enumerate() {
        assert_eq!(r.head as usize, m / METHODS_PER_HEAD, "record {m}");
    }
}

#[test]
fn no_driver_queue_method_writes_outside_its_head_word() {
    // The console's snapshots after each head's records show the words
    // just below and above every head word unchanged, and every other
    // head word as that head last left it. CellGov emits no effect for a
    // driver-queue method at all.
    let Some(words) = complete_console_words() else {
        return;
    };
    let start = &words[W_START_SNAP..W_START_SNAP + SNAP_WORDS];
    for h in 0..HEADS {
        let snap = &words[W_CLASS5 + SNAP_WORDS * h..W_CLASS5 + SNAP_WORDS * (h + 1)];
        for other in 0..HEADS {
            assert_eq!(
                snap[3 * other],
                start[3 * other],
                "after head {h}: below {other}"
            );
            assert_eq!(
                snap[3 * other + 2],
                start[3 * other + 2],
                "after head {h}: above {other}"
            );
            if other > h {
                assert_eq!(
                    snap[3 * other + 1],
                    start[3 * other + 1],
                    "after head {h}: head {other} not yet driven"
                );
            }
        }
    }
    let records = console_records(&words);
    let drained = drain_records(&records, words[W_REF_FIRST]);
    for (m, d) in drained.iter().enumerate() {
        assert!(d.effects.is_empty(), "record {m}: {:?}", d.effects);
    }
}

#[test]
fn the_driver_queue_methods_take_the_unknown_method_fallback() {
    // CellGov registers no handler for a driver-queue method; each counts
    // one unknown method and the drain goes on to the set reference.
    let Some(words) = complete_console_words() else {
        return;
    };
    let records = console_records(&words);
    let drained = drain_records(&records, words[W_REF_FIRST]);
    for (m, d) in drained.iter().enumerate() {
        assert_eq!(d.outcome.methods_unknown, 1, "record {m}");
        assert_eq!(d.outcome.set_references_dispatched, 1, "record {m}");
    }
}

#[test]
#[ignore = "on the console a driver-queue method sets bit 30 of its head's flag word in the \
            driver-info block, and also the bit its argument names when the argument is 0 to \
            31, keeping the bits already set, on all eight head slots; CellGov ignores the \
            method and the word keeps the value it had. Settled when CellGov models the \
            driver-queue methods' write to the head flag words"]
fn each_driver_queue_method_leaves_its_head_word_as_on_the_console() {
    let Some(words) = complete_console_words() else {
        return;
    };
    let records = console_records(&words);
    let drained = drain_records(&records, words[W_REF_FIRST]);
    for (m, (r, d)) in records.iter().zip(&drained).enumerate() {
        // CellGov's FIFO writes the driver-info block only through its
        // effects, and a label write or a flip request is all it emits.
        assert!(d.effects.is_empty(), "record {m}");
        let cellgov_word = r.before;
        assert_eq!(
            settled(r, cellgov_word),
            settled(r, r.at_reference),
            "record {m}: as soon as the reference landed"
        );
        assert_eq!(
            settled(r, cellgov_word),
            settled(r, r.after_sleep),
            "record {m}: head {} argument {:#x} onto {:#x}",
            r.head,
            r.arg,
            r.before
        );
    }
}
