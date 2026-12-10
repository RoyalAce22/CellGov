//! What an RSX write does to a guest reservation, held to the reference
//! console's captures.
//!
//! `rsx_driver_queue_reservation` reserves head 0's flag word in the
//! driver-info block with `lwarx`, sends a driver-queue method, and
//! issues `stwcx.` to the word. On the console a method on head 0 fails
//! the `stwcx.` and leaves the RSX's bits, and a method on head 2, whose
//! word is 128 bytes above, leaves the reservation. CellGov must give
//! the same words.
//!
//! `rsx_label_write_reservation` runs the same pair on a label word. The
//! console stops the thread at the `lwarx`, so no guest holds a
//! reservation there, and CellGov does not stop it.

use super::driver_queue_flags::{fifo_ready, fifo_stores, hdr, slot_addr, slot_word};
use super::rsx_write_reservation::{read_word, AtomicWordUnit};
use super::*;
use crate::rsx::method::NV406E_SET_REFERENCE;
use cellgov_mem::{ByteRange, GuestAddr};
use cellgov_ps3_abi::hw::rsx::GCM_DRIVER_QUEUE;

/// The captured payload of `probe` as big-endian words.
///
/// # Panics
///
/// Panics when the probe has no capture under the reference profile.
fn console_words(probe: &str) -> Vec<u32> {
    let path = cellgov_micro_suite::reference_capture!(probe, "cgov_frame.bin")
        .unwrap_or_else(|| panic!("{probe}: no capture under the reference profile"));
    cellgov_micro_suite::frame_payload(&path)
        .chunks_exact(4)
        .map(|w| u32::from_be_bytes(w.try_into().expect("4 bytes")))
        .collect()
}

// Word indices of `rsx_driver_queue_reservation`, from its `ppu/main.c`.
const DQ_STATUS: usize = 0;
const DQ_PLAIN_WORD: usize = 4;
const DQ_LONE_AFTER: usize = 6;
const DQ_CONTROL_STORED: usize = 8;
const DQ_SAME_STORED: usize = 10;
const DQ_SAME_WORD: usize = 11;
const DQ_OTHER_STORED: usize = 12;
const DQ_OTHER_WORD0: usize = 13;
const DQ_OTHER_WORD2: usize = 14;

// Word indices of `rsx_label_write_reservation`, from its `ppu/main.c`.
const LABEL_STATUS: usize = 0;
const LABEL_LONE_BEFORE: usize = 7;
const LABEL_LONE_AFTER: usize = 8;
const LABEL_LONE_THREAD: usize = 9;
const LABEL_FIRST_SKIPPED: usize = 10;

/// The probe's marker for a stage that did not run.
const SKIP: u32 = 0x5C1F_5C1F;

/// `CELL_ESRCH`: the thread does not exist.
const ESRCH: u32 = 0x8001_0005;

/// Runs the probe's `lwarx` on head 0's flag word, a driver-queue method
/// for `head` with bit argument `arg` behind it, and its `stwcx.` of
/// `guest`. Returns the number of `stwcx.` stores that landed, and the
/// flag words of heads 0 and 2 afterwards.
fn reserve_then_method(head: u16, arg: u32, guest: u32) -> (usize, u32, u32) {
    let mut rt = fifo_ready();
    let word = u64::from(slot_addr(&rt, 0));
    // The probe clears both words with plain stores first.
    for slot in [0, 2] {
        let addr = u64::from(slot_addr(&rt, slot));
        let range = ByteRange::new(GuestAddr::new(addr), 4).unwrap();
        rt.memory_mut()
            .apply_commit(range, &[0; 4])
            .expect("the driver-info word is backed");
    }
    assert_eq!(slot_word(&rt, 0), 0);
    assert_eq!(slot_word(&rt, 2), 0);
    let words = [
        hdr(GCM_DRIVER_QUEUE + 4 * head),
        arg,
        hdr(NV406E_SET_REFERENCE),
        0x200,
    ];
    let stores = fifo_stores(&rt, &words);
    rt.registry_mut().register_with(|id| AtomicWordUnit {
        id,
        steps: Cell::new(0),
        word,
        value: guest,
        stores,
    });
    let mut s1 = rt.step().unwrap();
    rt.commit_step(&mut s1).unwrap();
    assert_eq!(
        rt.rsx_cursor().current_reference(),
        0x200,
        "the pass walked the stream"
    );
    let mut s2 = rt.step().unwrap();
    let outcome = rt.commit_step(&mut s2).unwrap();
    (
        outcome.conditional_stores_committed,
        read_word(&rt, word),
        read_word(&rt, u64::from(slot_addr(&rt, 2))),
    )
}

#[test]
fn a_driver_queue_method_acts_on_a_reservation_as_on_the_console() {
    let console = console_words("rsx_driver_queue_reservation");
    assert_eq!(console[DQ_STATUS], 0, "the probe ran every stage");
    assert_eq!(console[DQ_LONE_AFTER], 1, "the console took the lwarx");
    assert_eq!(
        console[DQ_CONTROL_STORED], 1,
        "no method, so the stwcx. stored"
    );
    let guest = console[DQ_PLAIN_WORD];

    // (head, bit argument, console stored index, console word 0 index,
    // console word 2 index). Sorted by head.
    //
    // Head 0: [PPC-Book2 p:10 s:1.7.3.1] a store by another mechanism into
    // the granule loses the reservation, so the console's stwcx. stored
    // nothing and the word holds the RSX's bits. Head 2 is on another
    // line, so the reservation stays.
    let rows: [(u16, u32, usize, usize, Option<usize>); 2] = [
        (0, 5, DQ_SAME_STORED, DQ_SAME_WORD, None),
        (2, 7, DQ_OTHER_STORED, DQ_OTHER_WORD0, Some(DQ_OTHER_WORD2)),
    ];
    for (head, arg, stored_at, word0_at, word2_at) in rows {
        let (stored, word0, word2) = reserve_then_method(head, arg, guest);
        assert_eq!(console[stored_at] as usize, stored, "head {head}: stored");
        assert_eq!(console[word0_at], word0, "head {head}: word 0");
        if let Some(at) = word2_at {
            assert_eq!(console[at], word2, "head {head}: word 2");
        }
    }
}

/// Whether CellGov maps the byte at `addr` as caching-inhibited storage,
/// where the PPE stops a `lwarx`.
fn caching_inhibited_at(rt: &Runtime, addr: u32) -> bool {
    let addr = u64::from(addr);
    rt.memory()
        .region_views()
        .find(|v| v.base <= addr && addr - v.base < v.bytes.len() as u64)
        .expect("the label area is backed")
        .caching_inhibited
}

#[test]
fn the_console_stops_a_lwarx_on_a_label_word_and_cellgov_does_not() {
    let console = console_words("rsx_label_write_reservation");
    assert_eq!(console[LABEL_STATUS], 0, "the probe ran to its end");
    assert_eq!(console[LABEL_LONE_BEFORE], 1, "the child reached the lwarx");
    assert_eq!(console[LABEL_LONE_AFTER], 0, "the child never passed it");
    assert_eq!(console[LABEL_LONE_THREAD], ESRCH, "the thread is gone");
    let skipped = &console[LABEL_FIRST_SKIPPED..];
    assert!(!skipped.is_empty(), "the frame holds the skipped stages");
    assert!(
        skipped.iter().all(|w| *w == SKIP),
        "every stage after the lone lwarx was skipped"
    );

    // The console's answer is that a label word is caching-inhibited and
    // the lwarx stops. CellGov maps the label area cacheable, so a guest
    // there holds a reservation that the console never grants. When
    // CellGov maps the area as the console does, this assertion goes red
    // and the one above becomes the CellGov check.
    let rt = fifo_ready();
    let label = rt.lv2_host().sys_rsx_context().reports_addr;
    assert!(
        !caching_inhibited_at(&rt, label),
        "CellGov now stops a lwarx on a label word: assert that it stops as the console does"
    );
}
