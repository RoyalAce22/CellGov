//! An SPU atomic command on an RSX label word, as the
//! `spu_rsx_label_atomic` capture shows it, run through the runtime.
//!
//! The console maps the label block caching-inhibited. There a getllar,
//! a putllc with no reservation and a putlluc each raise the MFC
//! data-storage interrupt. MFC_DAR names the first byte of the line that
//! holds the address, the SPU stops at the instruction after the command,
//! and the word keeps its value. A getllar or a putlluc on program data
//! completes. CellGov refuses the same commands with the same class at
//! the same address.

use cellgov_core::Runtime;
use cellgov_dma::MfcCommandError;
use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_exec::{ExecutionContext, ExecutionUnit};
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory, PageSize, Region};
use cellgov_ps3_abi::hw::spu::{
    MFC_ATOMIC_STAT_G, MFC_ATOMIC_STAT_U, MFC_CMD, MFC_EAH, MFC_EAL, MFC_GETLLAR, MFC_LSA,
    MFC_PUTLLC, MFC_PUTLLUC, MFC_RD_ATOMIC_STAT, MFC_SPU_QUEUE_DEPTH,
};
use cellgov_ps3_abi::lv2::spu::{event, group_join_cause};
use cellgov_spu::SpuExecutionUnit;
use cellgov_time::Budget;

use crate::asm::{rdch, stop, wrch};
use crate::support::loaded_spu;

/// The probe of a getllar and a putllc on a label word.
const PROBE: &str = "spu_rsx_label_atomic";

/// The probe of a putlluc, and of a getllar inside a label line.
const EDGES_PROBE: &str = "spu_rsx_label_atomic_edges";

/// The value the probes store in each case's target word, ORed with the
/// case number.
const TARGET_VALUE: u32 = 0x5EED_0000;

/// The words the SPU program of the edges probe puts in its local-store
/// line before a putlluc.
const FILL: u32 = 0xA5A5_A5A5;

/// The local-store line the commands here move.
const LS_LINE: usize = 0x400;

/// The size of the block that holds the label, which the console maps
/// caching-inhibited.
const BLOCK: u64 = 0x1_0000;

/// The bit that puts an address above 4 GiB, so MFC_EAH is not zero.
const ABOVE_4_GIB: u64 = 1 << 32;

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
    /// The atomic status the SPU reported.
    status: u32,
    /// The first word of the SPU's local-store line after the command.
    line_first: u32,
    /// The target word after the case.
    target_after: u32,
}

/// The capture of `probe`: label 64's address and the three cases.
fn console(probe: &str) -> (u32, Vec<Case>) {
    let path = cellgov_micro_suite::required_capture!(probe, "observation.json");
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
                status: word(at + 52),
                line_first: word(at + 56),
                target_after: word(at + 60),
            }
        })
        .collect();
    (word(12), cases)
}

/// What one atomic command did in CellGov.
#[derive(Debug, PartialEq, Eq)]
struct Outcome {
    /// The refusal the runtime raised.
    refusal: Option<MfcCommandError>,
    /// The atomic status the SPU read, when it got past the read.
    status: Option<u32>,
    /// The word at `ea` afterwards.
    word: u32,
}

/// Memory with the label block mapped caching-inhibited, plain backed
/// blocks on each side of it, and a plain block at the label's address
/// above 4 GiB.
fn memory_around(label: u32) -> GuestMemory {
    let block = u64::from(label & !0xFFFF);
    let plain =
        |base: u64, name: &'static str| Region::new(base, BLOCK as usize, name, PageSize::Page64K);
    let mut memory = GuestMemory::from_regions(vec![
        Region::new(0, 0x1000, "flat", PageSize::Page64K),
        plain(block - BLOCK, "block below the label block"),
        plain(block + BLOCK, "block above the label block"),
        plain(ABOVE_4_GIB | block, "block above 4 GiB"),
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
    memory
}

/// Runs `command` at `ea` on one SPU, with the label block mapped
/// caching-inhibited around `label` and `ea`'s word holding `value`.
fn run(command: u32, ea: u64, label: u32, value: u32) -> Outcome {
    let mut memory = memory_around(label);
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
                wrch(MFC_CMD, 13),
                rdch(20, MFC_RD_ATOMIC_STAT),
                stop(0),
            ],
            &[
                (10, LS_LINE as u32),
                (11, (ea >> 32) as u32),
                (12, ea as u32),
                (13, command),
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
        .and_then(|unit| unit.as_any().downcast_ref::<SpuExecutionUnit>())
        .expect("an SPU unit")
        .state()
        .clone();
    let after = rt.memory().read(word).expect("the word is backed");
    let word = u32::from_be_bytes(after[..].try_into().expect("4 bytes"));
    Outcome {
        refusal: rt
            .take_mfc_exception()
            .map(|exception| exception.command.error),
        status: (state.pc > 0x10).then(|| state.reg_word(20)),
        word,
    }
}

/// [CBE-Handbook p:284 s:9.8.3.1 Table 9-36] an atomic access to a caching-inhibited page raises the MFC data-storage interrupt.
#[test]
fn an_atomic_command_on_a_label_word_is_a_data_storage_fault_as_on_the_console() {
    let (label, cases) = console(PROBE);
    for (k, case) in cases.iter().enumerate() {
        assert_eq!(case.target_after, TARGET_VALUE | k as u32, "case {k}");
    }

    // Case 0: the getllar on program data completed and read the word,
    // and the report landed. No event came, and the group ended with its
    // thread.
    assert_ne!(cases[0].received, 0, "case 0: no exception event");
    assert_eq!(cases[0].join_cause, group_join_cause::ALL_THREADS_EXIT);
    assert_eq!(cases[0].marker, 0x600D, "case 0: the report landed");
    assert_eq!(cases[0].status, MFC_ATOMIC_STAT_G);
    assert_eq!(cases[0].line_first, TARGET_VALUE);
    let plain = 0x100;
    assert_eq!(
        run(MFC_GETLLAR, plain, label, TARGET_VALUE),
        Outcome {
            refusal: None,
            status: Some(MFC_ATOMIC_STAT_G),
            word: TARGET_VALUE,
        }
    );

    // (case, command). Sorted by case.
    let rows = [(1, MFC_GETLLAR), (2, MFC_PUTLLC)];
    for (k, command) in rows {
        let case = &cases[k];
        assert_eq!(case.received, 0, "case {k}: the event came");
        assert_eq!(case.join_cause, group_join_cause::TERMINATED, "case {k}");
        assert_eq!(case.cause, event::EXCEPTION_MFC_STORAGE, "case {k}");
        assert_eq!(case.dar, u64::from(label), "case {k}: MFC_DAR");
        assert_eq!(case.marker, 0, "case {k}: the SPU stopped at the command");
        let value = TARGET_VALUE | k as u32;
        assert_eq!(
            run(command, u64::from(label), label, value),
            Outcome {
                refusal: Some(MfcCommandError::DataStorage {
                    ea: u64::from(label)
                }),
                status: None,
                word: value,
            },
            "case {k}"
        );
    }
}

/// Held to the `spu_rsx_label_atomic_edges` capture.
///
/// [CBEA p:66 s:7.8] a putlluc on caching-inhibited storage is undefined, as a getllar or putllc is, and it can raise a class 1 MFC interrupt.
#[test]
fn a_putlluc_and_a_mid_line_getllar_on_a_label_line_fault_at_the_line_as_on_the_console() {
    let (label, cases) = console(EDGES_PROBE);

    // Case 0: the putlluc on program data completed and wrote its line.
    // No event came, and the group ended with its thread.
    assert_ne!(cases[0].received, 0, "case 0: no exception event");
    assert_eq!(cases[0].join_cause, group_join_cause::ALL_THREADS_EXIT);
    assert_eq!(cases[0].marker, 0x600D, "case 0: the report landed");
    assert_eq!(cases[0].status, MFC_ATOMIC_STAT_U);
    assert_eq!(cases[0].target_after, FILL);
    assert_eq!(
        run(MFC_PUTLLUC, 0x100, label, TARGET_VALUE),
        Outcome {
            refusal: None,
            status: Some(MFC_ATOMIC_STAT_U),
            word: FILL,
        }
    );

    // (case, command, the address's offset in its line). Sorted by case.
    let rows = [(1, MFC_PUTLLUC, 0), (2, MFC_GETLLAR, 0x14)];
    for (k, command, offset) in rows {
        let case = &cases[k];
        assert_eq!(case.received, 0, "case {k}: the event came");
        assert_eq!(case.join_cause, group_join_cause::TERMINATED, "case {k}");
        assert_eq!(case.cause, event::EXCEPTION_MFC_STORAGE, "case {k}");
        assert_eq!(case.dar, u64::from(label), "case {k}: MFC_DAR");
        assert_eq!(case.marker, 0, "case {k}: the SPU stopped at the command");
        assert_eq!(case.target_after, TARGET_VALUE | k as u32, "case {k}");
        let value = TARGET_VALUE | k as u32;
        assert_eq!(
            run(command, u64::from(label + offset), label, value),
            Outcome {
                refusal: Some(MfcCommandError::DataStorage {
                    ea: u64::from(label)
                }),
                status: None,
                word: value,
            },
            "case {k}"
        );
    }
}

/// An SPU that issues a getllar at the label word and stops.
fn getllar_on_label(label: u32) -> SpuExecutionUnit {
    loaded_spu(
        UnitId::new(0),
        &[
            wrch(MFC_LSA, 10),
            wrch(MFC_EAH, 11),
            wrch(MFC_EAL, 12),
            wrch(MFC_CMD, 13),
            stop(0),
        ],
        &[(10, 0x400), (11, 0), (12, label), (13, MFC_GETLLAR)],
    )
}

/// The capture holds the label word only, so these rows have no console
/// case.
///
/// [CBEA p:66 s:7.8] an atomic update command is defined only on memory that is not caching inhibited.
#[test]
fn a_getllar_is_refused_only_for_a_line_inside_the_label_block() {
    let (label, _) = console(PROBE);
    let block = u64::from(label & !0xFFFF);
    // (address, whether its line is inside the block). Sorted by address.
    let rows = [
        (block - 128, false),
        (block, true),
        (block + BLOCK - 128, true),
        (block + BLOCK, false),
        (ABOVE_4_GIB | u64::from(label), false),
    ];
    for (ea, inside) in rows {
        let want = if inside {
            Outcome {
                refusal: Some(MfcCommandError::DataStorage { ea }),
                status: None,
                word: TARGET_VALUE,
            }
        } else {
            Outcome {
                refusal: None,
                status: Some(MFC_ATOMIC_STAT_G),
                word: TARGET_VALUE,
            }
        };
        assert_eq!(run(MFC_GETLLAR, ea, label, TARGET_VALUE), want, "{ea:#x}");
    }
}

/// [CBEA p:113 s:9.1.1] a write to MFC_Cmd with the command queue full stalls until a slot frees.
#[test]
fn a_getllar_on_the_label_word_waits_while_the_queue_is_full() {
    let (label, _) = console(PROBE);
    let memory = memory_around(label);
    let mut spu = getllar_on_label(label);
    let full = ExecutionContext::new(&memory).with_dma_queue_occupancy(MFC_SPU_QUEUE_DEPTH);
    let mut effects = Vec::new();
    spu.run_until_yield(Budget::new(100), &full, &mut effects);
    assert!(
        !effects
            .iter()
            .any(|e| matches!(e, Effect::MfcInvalidCommand { .. })),
        "no refusal while the queue is full: {effects:?}"
    );
    assert_eq!(spu.state().pc, 0xC, "the SPU waits at the command write");
}

/// The capture has no Qv case, so this row has no console case.
///
/// [CBEA p:149 s:9.11.1] Qv is the MFC SPU command queue going from full to not full.
#[test]
fn a_refused_atomic_command_on_the_last_slot_lets_the_freed_slot_raise_qv() {
    use cellgov_ps3_abi::hw::spu::event::QV;
    let (label, _) = console(PROBE);
    let memory = memory_around(label);
    let mut spu = getllar_on_label(label);
    // One slot is free, and the refused getllar takes it.
    let one_free = ExecutionContext::new(&memory).with_dma_queue_occupancy(MFC_SPU_QUEUE_DEPTH - 1);
    let mut effects = Vec::new();
    spu.run_until_yield(Budget::new(100), &one_free, &mut effects);
    assert!(
        effects
            .iter()
            .any(|e| matches!(e, Effect::MfcInvalidCommand { .. })),
        "the getllar is refused"
    );
    assert_eq!(spu.state().channels.cmd_queue_free, 0);
    assert_eq!(
        spu.state().channels.pending_events & QV,
        0,
        "the queue is full"
    );
    // An earlier command completes, so one slot is free again.
    spu.run_until_yield(Budget::new(100), &one_free, &mut effects);
    assert_eq!(
        spu.state().channels.pending_events & QV,
        QV,
        "the freed slot raises Qv"
    );
}
