//! Compares the SRR1 of a thread's external interrupts with
//! `lv2_external_return_srr1`, the SRR1 values that the 4.93 kernel saved
//! when an interrupt ended the idle thread's `pause`.
//!
//! The console thread took three kinds of external interrupt at the address
//! after its `pause`:
//! - the one that lv1's return raised;
//! - a second one that waited for the kernel's `rfid`;
//! - a new one from lv1's handler after that `rfid`.
//!
//! Facts: `lv1.interrupt.external_srr1.return_raise`,
//! `lv1.interrupt.external_srr1.second_after_return_raise`.

use std::collections::BTreeSet;

use cellgov_exec::ExternalRaiser;
use cellgov_ps3_abi::hw::ppu_interrupt::{SRR1_EXTERNAL, VECTOR_EXTERNAL};
use cellgov_ps3_abi::hw::ppu_supervisor::{MSR_EE, MSR_PR};

use super::console_lv2_external_srr1::{kernel_memory, step, thread, CAUSE_BITS, FAR_DEC};

const PROBE: &str = "lv2_external_return_srr1";

/// The doublewords of the payload.
const WORDS: usize = 416;
/// The doublewords ahead of the tables.
const HEADER_WORDS: usize = 16;
/// The entries of the two per-thread tables. An entry holds the class, SRR1,
/// the sample count, and SRR0 and r11 of the first sample.
const ENTRIES: usize = 80;
const ENTRY_WORDS: usize = 5;

/// The class of an external interrupt at the address after the idle
/// thread's `pause`, with r11 = 0x500. lv1's return gives r11 this value
/// only when it raised an external interrupt.
const AFTER_RETURN_RAISE: u64 = 16 + 4 + 1;
/// The classes of the kernel's external entry.
const EXTERNAL_ENTRY: std::ops::Range<u64> = 16..32;

/// The console's external interrupts after a raise of lv1's return.
struct Console {
    /// The address after the idle thread's `pause`.
    pc: u64,
    /// The SRR1 values, over both hardware threads.
    srr1: BTreeSet<u64>,
}

fn console() -> Console {
    let path = cellgov_micro_suite::required_capture!(PROBE, "cgov_frame.bin");
    let payload = cellgov_micro_suite::frame_payload(&path);
    let words: Vec<u64> = payload
        .as_chunks::<8>()
        .0
        .iter()
        .map(|w| u64::from_be_bytes(*w))
        .collect();
    assert_eq!(words.len(), WORDS, "payload size");
    assert_eq!(words[4], 1, "the locators hold their stock values");
    assert_eq!(words[7], 0, "every class and SRR1 value found an entry");
    let (mut pcs, mut srr1) = (BTreeSet::new(), BTreeSet::new());
    let entries = words[HEADER_WORDS..].as_chunks::<ENTRY_WORDS>().0;
    assert_eq!(entries.len(), ENTRIES, "two tables");
    for &[class, value, samples, srr0, r11] in entries {
        if samples == 0 || !EXTERNAL_ENTRY.contains(&class) {
            continue;
        }
        if class == AFTER_RETURN_RAISE {
            assert_eq!(r11, VECTOR_EXTERNAL, "r11 of the raise");
            pcs.insert(srr0);
            srr1.insert(value);
        } else {
            assert_ne!(
                value & SRR1_EXTERNAL,
                0,
                "only a raise of lv1's return leaves bit 33 clear: {srr0:#x}"
            );
        }
    }
    assert_eq!(pcs.len(), 1, "one `pause`: {pcs:x?}");
    Console {
        pc: *pcs.first().expect("a sample"),
        srr1,
    }
}

#[test]
fn the_external_interrupts_after_a_pause_save_the_srr1_values_that_the_console_saved() {
    let Console { pc, srr1 } = console();
    let msrs: BTreeSet<u64> = srr1.iter().map(|v| v & !CAUSE_BITS).collect();
    assert_eq!(msrs.len(), 1, "one MSR in the idle loop: {msrs:x?}");
    let msr = *msrs.first().expect("a sample");
    assert_eq!(msr & (MSR_EE | MSR_PR), MSR_EE, "kernel code");

    // lv1's return enters the vector, and a second interrupt finds EE = 0
    // there, so lv1 sets LPCR[MER].
    let mem = kernel_memory();
    let mut unit = thread(pc, msr, FAR_DEC);
    assert!(unit.raise_external_exception(ExternalRaiser::Return));
    assert!(unit.raise_mediated_external_exception());
    let (vector, srr0, returned) = step(&mut unit, &mem).expect("the first interrupt");
    assert_eq!((vector, srr0), (VECTOR_EXTERNAL, pc));

    // The runtime ends the direct exception when the thread takes it.
    assert!(unit.clear_external_exception());
    assert_eq!(step(&mut unit, &mem), None, "the kernel's rfid");
    let (vector, srr0, mediated) = step(&mut unit, &mem).expect("the second interrupt");
    assert_eq!((vector, srr0), (VECTOR_EXTERNAL, pc));

    let mut unit = thread(pc, msr, FAR_DEC);
    assert!(unit.raise_external_exception(ExternalRaiser::Handler));
    let (vector, srr0, handled) = step(&mut unit, &mem).expect("the handler's interrupt");
    assert_eq!((vector, srr0), (VECTOR_EXTERNAL, pc));

    assert_eq!(
        BTreeSet::from([returned, mediated, handled]),
        srr1,
        "return {returned:#x}, mediated {mediated:#x}, handler {handled:#x}"
    );
}
