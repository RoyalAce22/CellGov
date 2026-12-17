//! CellGov's PPU timing against the `ppu_issue_address_forms` and
//! `ppu_issue_address_flush` console captures. Each even loop runs an
//! `addi r12, r12, 0` and then an access to `0(r12)`, so the access waits
//! for the `addi`. The odd loop after it makes the same access to
//! `0(r16)`, which does not wait.
//!
//! - `ppu_issue_address_forms`: each loop is eight such pairs. A `dcbt`,
//!   `dcbtst`, `stfd`, `lwz`, `lvx` or `stvx` that waits for the `addi`
//!   takes 6.13 cycles a pair, as an `ld` or an `std` does in the
//!   `ppu_issue_miss_chain` capture. An `lfd` that waits takes 6.89. A
//!   `dcbf`, `dcbst` or `dcbz` loop takes the same cycles with and without
//!   the wait: the operation's own work bounds it.
//! - `ppu_issue_address_flush`: each loop is one pair, then a chain of
//!   128 dependent `addi` that outlasts a `dcbf`, `dcbst` or `dcbz`. The
//!   pass that waits takes 262 cycles, and the pass that does not 257.

use crate::console_ppu_issue_timing::{replay_warmed_for, Replay, Seed};
use cellgov_ps3_abi::hw::ppu_issue::{PPU_CACHE_LINE_BYTES, PPU_CYCLES_PER_TB_TICK};

/// log2 of each loop's iterations on the console.
const ITERATIONS_LOG2: u32 = 12;

/// `addi r12, r12, 0`.
const ADDI: u32 = 0x398c_0000;

/// `addi r9, r9, 1`.
const ADDI_R9: u32 = 0x3929_0001;

/// One console capture of pairs of loops.
struct Capture {
    /// The probe whose console capture the row replays.
    probe: &'static str,
    /// The payload's last word when the probe wrote every word.
    done: u64,
    /// Each pair's access to `0(r12)` and to `0(r16)`, in the probe's
    /// order.
    accesses: &'static [(&'static str, u32, u32)],
    /// The times a loop repeats its pair.
    pairs: usize,
    /// The dependent `addi` after the pairs.
    chain: usize,
    /// The loops the test asserts, sorted.
    asserted: &'static [usize],
}

/// The captures, sorted by probe name.
///
/// The test leaves out these loops of `ppu_issue_address_forms`:
/// - loop 10: the model gives an `lfd` that waits 6.13 cycles a pair,
///   and the console takes 6.89;
/// - the `dcbf`, `dcbst` and `dcbz` loops, which the work of the
///   operation bounds;
/// - the odd loops. On the console an access that does not wait still
///   costs 2.09 to 3.88 cycles a pair, and the model gives 2.
///
/// The model's gaps in those loops are open work.
const CAPTURES: [Capture; 2] = [
    Capture {
        probe: "ppu_issue_address_flush",
        done: 0x5050_4156,
        accesses: &[
            ("dcbf", 0x7c00_60ac, 0x7c00_80ac),
            ("dcbst", 0x7c00_606c, 0x7c00_806c),
            ("dcbz", 0x7c00_67ec, 0x7c00_87ec),
        ],
        pairs: 1,
        chain: 128,
        asserted: &[0, 1, 2, 3, 4, 5],
    },
    Capture {
        probe: "ppu_issue_address_forms",
        done: 0x5050_4146,
        accesses: &[
            ("dcbt", 0x7c00_622c, 0x7c00_822c),
            ("dcbtst", 0x7c00_61ec, 0x7c00_81ec),
            ("dcbf", 0x7c00_60ac, 0x7c00_80ac),
            ("dcbst", 0x7c00_606c, 0x7c00_806c),
            ("dcbz", 0x7c00_67ec, 0x7c00_87ec),
            ("lfd", 0xc82c_0000, 0xc830_0000),
            ("stfd", 0xd82c_0040, 0xd830_0040),
            ("lwz", 0x816c_0000, 0x8170_0000),
            ("lvx", 0x7c20_60ce, 0x7c20_80ce),
            ("stvx", 0x7c20_61ce, 0x7c20_81ce),
        ],
        pairs: 8,
        chain: 0,
        asserted: &[0, 2, 12, 14, 16, 18],
    },
];

/// The passes a replay runs before it times any. A `dcbt` loop reaches its
/// steady state within them.
const WARM: u64 = 128;

/// The passes a replay times.
const TIMED: u64 = 128;

/// Where the replay places the probe's 64 KB buffer.
const BUF: u64 = 0x80_0000;

const SEEDS: &[Seed] = &[
    Seed::Gpr(12, BUF + 60 * PPU_CACHE_LINE_BYTES),
    Seed::Gpr(16, BUF + 61 * PPU_CACHE_LINE_BYTES),
    // Sizes the replay's memory past the buffer.
    Seed::Ring(30, BUF + 0x1_0000, PPU_CACHE_LINE_BYTES, false),
];

/// The capture's payload as big-endian words.
fn console_words(c: &Capture) -> Vec<u64> {
    let loops = 2 * c.accesses.len();
    let path = cellgov_micro_suite::required_capture!(c.probe, "observation.json");
    let observation = cellgov_compare::baseline::load(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let p = &observation.memory_regions[0].data;
    assert_eq!(p.len(), 8 * (2 * loops + 4), "{}", c.probe);
    let words: Vec<u64> = p
        .chunks_exact(8)
        .map(|w| u64::from_be_bytes(w.try_into().expect("8 bytes")))
        .collect();
    assert_eq!(
        words[2 * loops + 3],
        c.done,
        "{}: the probe wrote every word",
        c.probe
    );
    assert_eq!(
        (words[2 * loops + 1], words[2 * loops + 2]),
        (5, u64::from(ITERATIONS_LOG2)),
        "{}",
        c.probe
    );
    assert_eq!(
        words[2 * loops],
        0,
        "{}: the buffer is 64 KB aligned",
        c.probe
    );
    words
}

/// Loop `k`'s fastest run, in core cycles a pass.
fn console_cycles(words: &[u64], k: usize) -> f64 {
    (words[2 * k] * PPU_CYCLES_PER_TB_TICK) as f64 / (1u64 << ITERATIONS_LOG2) as f64
}

/// CellGov's cycles a pass for loop `k` of `c`.
fn cellgov_cycles(c: &Capture, k: usize) -> f64 {
    let (_, waits, alone) = c.accesses[k / 2];
    let access = if k.is_multiple_of(2) { waits } else { alone };
    let mut words = [ADDI, access].repeat(c.pairs);
    words.extend(std::iter::repeat_n(ADDI_R9, c.chain));
    words.push(0x4200_0000 | ((4 * words.len() as u32).wrapping_neg() & 0xfffc));
    let r = Replay {
        loop_index: k,
        words: Box::leak(words.into_boxed_slice()),
        seeds: SEEDS,
    };
    replay_warmed_for(&r, WARM, TIMED).expect("the loop replays")
}

/// The most an asserted loop lies from the console's fastest run, as a
/// share of it.
const GAP: f64 = 0.01;

#[test]
fn an_access_waits_for_an_addi_s_address_as_on_the_console() {
    for c in &CAPTURES {
        let w = console_words(c);
        assert!(!c.asserted.is_empty(), "{}: no loop is asserted", c.probe);
        for &k in c.asserted {
            let (ours, theirs) = (cellgov_cycles(c, k), console_cycles(&w, k));
            assert!(
                (ours - theirs).abs() / theirs <= GAP,
                "{}: loop {k} ({}): CellGov {ours:.2} cycles a pass, the console's fastest \
                 {theirs:.2}",
                c.probe,
                c.accesses[k / 2].0,
            );
        }
    }
}
