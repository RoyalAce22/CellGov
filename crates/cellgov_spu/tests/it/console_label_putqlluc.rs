//! An SPU putqlluc on an RSX label line, as the `spu_rsx_label_putqlluc`
//! capture shows it, run through the runtime.
//!
//! The console maps the label block caching-inhibited. There a putqlluc
//! raises the MFC data-storage interrupt, MFC_DAR names the first byte
//! of the line, and the line keeps its bytes. A putqlluc on program data
//! completes. CellGov refuses the same putqlluc with the same class at
//! the same address.

use cellgov_core::Runtime;
use cellgov_dma::MfcCommandError;
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory, PageSize, Region};
use cellgov_ps3_abi::hw::spu::{
    MFC_CMD, MFC_EAH, MFC_EAL, MFC_LSA, MFC_PUTQLLUC, MFC_RD_TAG_STAT, MFC_TAG_ID, MFC_WR_TAG_MASK,
    MFC_WR_TAG_UPDATE,
};
use cellgov_ps3_abi::lv2::spu::{event, group_join_cause};
use cellgov_time::Budget;

use crate::asm::{rdch, stop, wrch};
use crate::support::loaded_spu;

const PROBE: &str = "spu_rsx_label_putqlluc";

/// The value the probe stores in each case's target word, ORed with the
/// case number.
const TARGET_VALUE: u32 = 0x5EED_0000;

/// The words the probe's SPU program puts in its local-store line.
const FILL: u32 = 0xA5A5_A5A5;

/// The tag group the probe's putqlluc uses.
const TAG: u32 = 1;

/// The local-store line the putqlluc moves.
const LS_LINE: usize = 0x400;

/// The size of the block that holds the label, which the console maps
/// caching-inhibited.
const BLOCK: u64 = 0x1_0000;

/// One case's answers.
struct Case {
    /// The receive's answer: 0 when the event came.
    received: u32,
    /// The event's cause.
    cause: u32,
    /// MFC_DAR.
    dar: u64,
    /// How the group's join ended.
    join_cause: u32,
    /// The SPU's report marker: 0x600D when the report landed, else 0.
    marker: u32,
    /// The tag status the SPU read.
    tag_status: u32,
    /// The target word after the case.
    target_after: u32,
}

/// The capture: label 64's address and the three cases.
fn console() -> (u32, Vec<Case>) {
    let path = cellgov_micro_suite::required_capture!(PROBE, "observation.json");
    let observation = cellgov_compare::baseline::load(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let p = &observation.memory_regions[0].data;
    let word = |at: usize| u32::from_be_bytes(p[at..at + 4].try_into().expect("4 bytes"));
    assert_eq!(word(0), 0, "no step of the probe failed");
    assert_eq!(word(4), 0, "the queue destroy succeeded");
    let count = word(8) as usize;
    assert_eq!(count, 3);
    assert_eq!(p.len(), 16 + 64 * count);
    let cases = (0..count)
        .map(|k| {
            let at = 16 + 64 * k;
            if word(at) == 0 {
                assert_eq!(
                    0xFFFF_FFFF_0000_0000 | u64::from(word(at + 4)),
                    event::GROUP_EXCEPTION_KEY,
                    "case {k}"
                );
            }
            Case {
                received: word(at),
                cause: word(at + 12),
                dar: u64::from(word(at + 16)) << 32 | u64::from(word(at + 20)),
                join_cause: word(at + 32),
                marker: word(at + 48),
                tag_status: word(at + 52),
                target_after: word(at + 60),
            }
        })
        .collect();
    (word(12), cases)
}

/// What one putqlluc did in CellGov.
#[derive(Debug, PartialEq, Eq)]
struct Outcome {
    /// The refusal the runtime raised.
    refusal: Option<MfcCommandError>,
    /// The tag status the SPU read, when it got past the wait.
    tag_status: Option<u32>,
    /// The word at `ea` afterwards.
    word: u32,
}

/// Runs a putqlluc at `ea` on one SPU, with the label block mapped
/// caching-inhibited around `label` and `ea`'s word holding `value`.
fn run(ea: u64, label: u32, value: u32) -> Outcome {
    let block = u64::from(label & !0xFFFF);
    let plain =
        |base: u64, name: &'static str| Region::new(base, BLOCK as usize, name, PageSize::Page64K);
    let mut memory = GuestMemory::from_regions(vec![
        Region::new(0, 0x1000, "flat", PageSize::Page64K),
        plain(block - BLOCK, "block below the label block"),
        plain(block + BLOCK, "block above the label block"),
    ])
    .expect("the blocks are disjoint");
    memory
        .install_caching_inhibited_region(
            block,
            BLOCK as usize,
            "rsx label block",
            PageSize::Page64K,
        )
        .expect("the label block is free");
    let word = ByteRange::new(GuestAddr::new(ea), 4).expect("in range");
    memory
        .apply_commit(word, &value.to_be_bytes())
        .expect("the word is backed");
    let mut rt = Runtime::new(memory, Budget::new(100), 400);
    let unit = rt.register_unit_with(|id| {
        let mut spu = loaded_spu(
            id,
            &[
                wrch(MFC_LSA, 10),
                wrch(MFC_EAH, 11),
                wrch(MFC_EAL, 12),
                wrch(MFC_TAG_ID, 14),
                wrch(MFC_CMD, 13),
                wrch(MFC_WR_TAG_MASK, 15),
                wrch(MFC_WR_TAG_UPDATE, 16),
                rdch(20, MFC_RD_TAG_STAT),
                stop(0),
            ],
            &[
                (10, LS_LINE as u32),
                (11, (ea >> 32) as u32),
                (12, ea as u32),
                (13, MFC_PUTQLLUC),
                (14, TAG),
                (15, 1 << TAG),
                // Wait for every group the mask names.
                (16, 2),
            ],
        );
        spu.state_mut().ls[LS_LINE..LS_LINE + 128].fill(0xA5);
        spu
    });
    for _ in 0..100 {
        let Ok(mut step) = rt.step() else { break };
        if rt.commit_step(&mut step).is_err() {
            break;
        }
    }
    let state = rt
        .registry()
        .get(unit)
        .and_then(|unit| {
            unit.as_any()
                .downcast_ref::<cellgov_spu::SpuExecutionUnit>()
        })
        .expect("an SPU unit")
        .state()
        .clone();
    let after = rt.memory().read(word).expect("the word is backed");
    let word = u32::from_be_bytes(after[..].try_into().expect("4 bytes"));
    Outcome {
        refusal: rt
            .take_mfc_exception()
            .map(|exception| exception.command.error),
        tag_status: (state.pc > 0x1C).then(|| state.reg_word(20)),
        word,
    }
}

/// [CBEA p:66 s:7.8] a putqlluc on caching-inhibited storage is undefined, and it can raise a class 1 MFC interrupt.
#[test]
fn a_putqlluc_on_a_label_line_is_a_data_storage_fault_at_the_line_as_on_the_console() {
    let (label, cases) = console();

    // Case 0: the putqlluc on program data completed and wrote its line.
    // No event came, and the group ended with its thread.
    assert_ne!(cases[0].received, 0, "case 0: no exception event");
    assert_eq!(cases[0].join_cause, group_join_cause::ALL_THREADS_EXIT);
    assert_eq!(cases[0].marker, 0x600D, "case 0: the report landed");
    assert_eq!(cases[0].tag_status, 1 << TAG);
    assert_eq!(cases[0].target_after, FILL);
    assert_eq!(
        run(0x100, label, TARGET_VALUE),
        Outcome {
            refusal: None,
            tag_status: Some(1 << TAG),
            word: FILL,
        }
    );

    // (case, the address's offset in its line). Sorted by case.
    let rows = [(1, 0), (2, 0x14)];
    for (k, offset) in rows {
        let case = &cases[k];
        assert_eq!(case.received, 0, "case {k}: the event came");
        assert_eq!(case.join_cause, group_join_cause::TERMINATED, "case {k}");
        assert_eq!(case.cause, event::EXCEPTION_MFC_STORAGE, "case {k}");
        assert_eq!(case.dar, u64::from(label), "case {k}: MFC_DAR");
        assert_eq!(case.marker, 0, "case {k}: the SPU stopped at the command");
        let value = TARGET_VALUE | k as u32;
        assert_eq!(case.target_after, value, "case {k}");
        assert_eq!(
            run(u64::from(label + offset), label, value),
            Outcome {
                refusal: Some(MfcCommandError::DataStorage {
                    ea: u64::from(label)
                }),
                tag_status: None,
                word: value,
            },
            "case {k}"
        );
    }
}
