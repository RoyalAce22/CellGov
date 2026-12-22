//! The decrementer and the Tm event that a new raw SPU starts with, as the
//! `spu_raw_decrementer_start` capture shows them.
//!
//! The probe created, ran once and destroyed three raw SPUs, one after
//! another. The first left its count running down from `0x1234_5678`, and
//! the second left a Tm event pending.

use cellgov_core::Runtime;
use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::hw::spu::event;
use cellgov_time::Budget;

use crate::support::{loaded_spu, run_to_stop, spu, words};

const PROBE: &str = "spu_raw_decrementer_start";

/// `tests/micro/spu/spu_raw_decrementer_start/spu/main.S` as the SPU
/// assembler encodes it (`spu-objdump` of the built image).
const PROGRAM: [u32; 44] = [
    0x01a0_0403,
    0x01a0_0404,
    0x2084_0003,
    0x2084_0204,
    0x01a0_0083,
    0x2084_0403,
    0x4080_100a,
    0x21a0_008a,
    0x01e0_0003,
    0x2084_0603,
    0x4088_0014,
    0x1cff_ca14,
    0x217f_ff94,
    0x01a0_0403,
    0x2084_0803,
    0x4080_000b,
    0x40ff_ff8c,
    0x4080_008d,
    0x21a0_008b,
    0x21a0_010c,
    0x21a0_038d,
    0x4088_0014,
    0x1cff_ca14,
    0x217f_ff94,
    0x21a0_008a,
    0x01e0_0003,
    0x2084_0a03,
    0x4080_0004,
    0x2000_0103,
    0x01a0_0004,
    0x2084_0c04,
    0x21a0_008b,
    0x21a0_010c,
    0x3086_0005,
    0x2100_0305,
    0x21a0_038d,
    0x4088_0014,
    0x1cff_ca14,
    0x217f_ff94,
    0x0000_2001,
    0x4109_1a06,
    0x60ab_3c06,
    0x21a0_0386,
    0x0000_2001,
];

/// Where the program stores its words: the preferred slot of the quadword
/// at `WORDS_LS + 16 k`.
const WORDS_LS: usize = 0x2000;

const ROUNDS: usize = 3;

/// The payload's last word when every round ran.
const DONE: u32 = 0x4445_4353;

/// The count that round 0 leaves running.
const ODD_COUNT: u32 = 0x1234_5678;

/// The SPU's words, in the order that it stores them.
type Words = [u32; 7];

/// Each round's words, and the time bases before its run and after its
/// stop.
fn console() -> [(Words, [u64; 2]); ROUNDS] {
    let p = words(PROBE);
    assert_eq!(p.len(), 40);
    assert_eq!((p[36], p[37], p[39]), (0, 0, DONE), "every step ran");
    let time = |at: usize| u64::from(p[at]) << 32 | u64::from(p[at + 1]);
    std::array::from_fn(|r| {
        assert_eq!(p[8 * r + 7], 0x2001_0002, "round {r} stopped at its stop");
        (
            std::array::from_fn(|k| p[8 * r + k]),
            [time(24 + 4 * r), time(26 + 4 * r)],
        )
    })
}

/// The words that the probe's program stores on a new SPU of CellGov.
fn cellgov() -> Words {
    let mut rt = Runtime::new(GuestMemory::new(0x1000), Budget::new(256), 400);
    let unit = rt.register_unit_with(|id| loaded_spu(id, &PROGRAM, &[]));
    run_to_stop(&mut rt, unit, 400);
    let ls = &spu(&rt, unit).state().ls;
    std::array::from_fn(|k| {
        let at = WORDS_LS + 16 * k;
        u32::from_be_bytes(ls[at..at + 4].try_into().expect("4 bytes"))
    })
}

#[test]
fn a_new_raw_spus_decrementer_is_stopped_with_no_tm_pending_as_on_the_console() {
    let console = console().map(|(words, _)| ("console", words));
    for (who, words) in std::iter::once(("CellGov", cellgov())).chain(console) {
        let count = words[0];
        assert_eq!(
            words,
            [count, count, 0, 0, count, 1, event::TM],
            "{who}: (count, again, mask, Tm count, after a spin, control count, control status)"
        );
    }
}

#[test]
fn a_new_raw_spu_on_the_console_holds_the_count_left_on_its_spe_and_cellgov_does_not() {
    let rounds = console();
    for (r, left) in [(1, ODD_COUNT), (2, 1)] {
        let (words, [_, stopped]) = rounds[r];
        let ran = u64::from(left.wrapping_sub(words[0]));
        let bound = stopped - rounds[r - 1].1[0];
        assert!(
            ran <= bound,
            "round {r}: the count ran {ran} ticks from {left:#x}, more than {bound}"
        );
        assert_ne!(words[0], u32::MAX, "round {r}");
    }
    // CellGov does not model which SPE a raw SPU gets.
    assert_eq!(cellgov()[0], u32::MAX);
}
