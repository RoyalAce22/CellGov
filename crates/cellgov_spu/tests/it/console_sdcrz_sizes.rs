//! The bytes an sdcrz zeroes for each address offset and size in a
//! writable buffer, as the `spu_mfc_sdcrz_sizes` capture shows them, run
//! through the runtime.
//!
//! The console zeroes whole data blocks from the block that holds the
//! address. Their count is the size divided by the block size, rounded
//! down.

use cellgov_core::Runtime;
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory, PageSize, Region};
use cellgov_ps3_abi::hw::spu::{
    MFC_CMD, MFC_EAH, MFC_EAL, MFC_LSA, MFC_RD_TAG_STAT, MFC_SDCRZ, MFC_SIZE, MFC_TAG_ID,
    MFC_WR_TAG_MASK, MFC_WR_TAG_UPDATE,
};
use cellgov_time::Budget;

use crate::asm::{rdch, stop, wrch};
use crate::support::loaded_spu;

/// The probe whose capture this file replays.
const PROBE: &str = "spu_mfc_sdcrz_sizes";

/// The bytes of one case record in the capture.
const RECORD: usize = 48;

/// The case count of the capture.
const CASES: usize = 12;

/// The words of the buffer.
const WORDS: u32 = 128;

/// The value the probe fills buffer word `i` with is this plus `i`.
const FILL: u32 = 0x5A00_0000;

/// The local-store line the command names.
const LS_LINE: u32 = 0x400;

/// The tag group the command uses.
const TAG: u32 = 1;

/// The report marker of a command that completed.
const EXIT_DONE: u32 = 0x600D;

/// One case's answers on the console.
struct Case {
    /// The receive's answer: 0 when the event came.
    received: u32,
    /// The SPU's report marker.
    marker: u32,
    /// The sdcrz's address.
    target: u64,
    /// The sdcrz's size.
    size: u32,
    /// Bit q is set when quadword q of the buffer reads zero.
    zeroed: u32,
    /// Bit q is set when a word of quadword q differs from its fill.
    changed: u32,
}

/// The capture: the buffer's address and its cases.
fn console() -> (u64, Vec<Case>) {
    let path = cellgov_micro_suite::required_capture!(PROBE, "cgov_frame.bin");
    let p = cellgov_micro_suite::frame_payload(&path);
    let word = |at: usize| u32::from_be_bytes(p[at..at + 4].try_into().expect("4 bytes"));
    assert_eq!(word(0), 0, "no step of the probe failed");
    assert_eq!(word(4), 0, "the queue destroy succeeded");
    assert_eq!(word(8) as usize, CASES);
    assert_eq!(p.len(), 16 + RECORD * CASES);
    let cases = (0..CASES)
        .map(|k| {
            let at = 16 + RECORD * k;
            Case {
                received: word(at),
                marker: word(at + 24),
                target: u64::from(word(at + 32)),
                size: word(at + 36),
                zeroed: word(at + 40),
                changed: word(at + 44),
            }
        })
        .collect();
    (u64::from(word(12)), cases)
}

/// The zeroed mask of an sdcrz in CellGov: an sdcrz of `size` bytes at
/// `ea`, from the only SPU, over a buffer at `base` that holds the
/// probe's fill. Panics when the runtime keeps an exception.
fn run(base: u64, ea: u64, size: u32) -> u32 {
    let page = base & !0xFFFF;
    let mut memory =
        GuestMemory::from_regions(vec![Region::new(page, 0x1_0000, "main", PageSize::Page64K)])
            .expect("one region");
    for i in 0..WORDS {
        let word = ByteRange::new(GuestAddr::new(base + 4 * u64::from(i)), 4).expect("range");
        memory
            .apply_commit(word, &(FILL + i).to_be_bytes())
            .expect("the loader writes the word");
    }
    let mut rt = Runtime::new(memory, Budget::new(200), 800);
    let program = [
        wrch(MFC_LSA, 10),
        wrch(MFC_EAH, 11),
        wrch(MFC_EAL, 12),
        wrch(MFC_SIZE, 13),
        wrch(MFC_TAG_ID, 14),
        wrch(MFC_CMD, 20),
        wrch(MFC_WR_TAG_MASK, 15),
        wrch(MFC_WR_TAG_UPDATE, 16),
        rdch(31, MFC_RD_TAG_STAT),
        stop(0),
    ];
    // The local-store address shares the effective address's offset in
    // its line, as the probe's program gives it.
    let regs = [
        (10, LS_LINE + (ea & 0x7F) as u32),
        (11, (ea >> 32) as u32),
        (12, ea as u32),
        (13, size),
        (14, TAG),
        (15, 1 << TAG),
        // Wait for every group the mask names.
        (16, 2),
        (20, MFC_SDCRZ),
    ];
    rt.register_unit_with(|id| loaded_spu(id, &program, &regs));
    for _ in 0..200 {
        let Ok(mut step) = rt.step() else { break };
        if rt.commit_step(&mut step).is_err() {
            break;
        }
    }
    assert_eq!(
        rt.take_mfc_exception(),
        None,
        "the sdcrz at 0x{ea:x} completes"
    );
    (0..WORDS / 4).fold(0, |mask, q| {
        let at = ByteRange::new(GuestAddr::new(base + 16 * u64::from(q)), 16).expect("range");
        let zero = rt
            .memory()
            .read(at)
            .expect("the quadword is backed")
            .iter()
            .all(|&b| b == 0);
        mask | (u32::from(zero) << q)
    })
}

/// [CBEA p:62 s:7.7] the storage control commands affect the bytes the transfer size names.
#[test]
fn an_sdcrz_zeroes_the_whole_blocks_its_size_counts_from_the_block_of_its_address_as_on_the_console(
) {
    let (base, cases) = console();
    assert_eq!(base % 128, 0, "the buffer starts on a block");
    // The quadwords of buffer block b (b = 0 to 3).
    let block = |b: u32| 0xFFu32 << (8 * b);
    // (case, offset from the buffer, size, the quadwords the console
    // zeroes). Sorted by case.
    let rows: [(usize, u64, u32, u32); CASES] = [
        (0, 128, 128, block(1)),
        (1, 144, 32, 0),
        (2, 128, 32, 0),
        (3, 128, 64, 0),
        (4, 192, 64, 0),
        (5, 144, 128, block(1)),
        (6, 128, 256, block(1) | block(2)),
        (7, 144, 256, block(1) | block(2)),
        (8, 128, 16, 0),
        (9, 128, 192, block(1)),
        (10, 240, 32, 0),
        (11, 128, 0, 0),
    ];
    for (k, offset, size, zeroed) in rows {
        let case = &cases[k];
        assert_eq!(case.target, base + offset, "case {k}: the address");
        assert_eq!(case.size, size, "case {k}: the size");
        assert_ne!(case.received, 0, "case {k}: no event");
        assert_eq!(case.marker, EXIT_DONE, "case {k}: the sdcrz completed");
        assert_eq!(
            case.zeroed, zeroed,
            "case {k}: the console's zeroed quadwords"
        );
        assert_eq!(
            case.changed, zeroed,
            "case {k}: the console changed no other word"
        );
        assert_eq!(
            run(base, base + offset, size),
            zeroed,
            "case {k}: CellGov's zeroed quadwords"
        );
    }
}
