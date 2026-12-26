//! `TraceRecord::tag` / `encoded_len` are the single statement of the
//! wire size of every variant.

use std::collections::BTreeSet;

use super::codec::*;
use super::error::*;
use super::reasons::*;
use super::trace_record::*;
use crate::hash::StateHash;
use cellgov_event::UnitId;
use cellgov_time::{Budget, Epoch, GuestTicks, InstructionCost};

fn one_of_each() -> Vec<TraceRecord> {
    vec![
        TraceRecord::RunIdentity {
            format_version: TRACE_FORMAT_VERSION,
            firmware: 31,
            game: 32,
            overrides: 33,
        },
        TraceRecord::UnitScheduled {
            unit: UnitId::new(1),
            granted_budget: Budget::new(2),
            time: GuestTicks::new(3),
            epoch: Epoch::new(4),
        },
        TraceRecord::StepCompleted {
            unit: UnitId::new(1),
            yield_reason: TracedYieldReason::Syscall,
            consumed_cost: InstructionCost::new(5),
            time_after: GuestTicks::new(6),
        },
        TraceRecord::CommitApplied {
            unit: UnitId::new(1),
            writes_committed: 7,
            effects_deferred: 8,
            fault_discarded: true,
            epoch_after: Epoch::new(9),
        },
        TraceRecord::StateHashCheckpoint {
            kind: HashCheckpointKind::SyncState,
            hash: StateHash::new(10),
        },
        TraceRecord::EffectEmitted {
            unit: UnitId::new(1),
            sequence: 11,
            kind: TracedEffectKind::RsxFlipRequest,
        },
        TraceRecord::UnitBlocked {
            unit: UnitId::new(1),
            reason: TracedBlockReason::DmaWait,
        },
        TraceRecord::UnitWoken {
            unit: UnitId::new(1),
            reason: TracedWakeReason::Timer,
        },
        TraceRecord::PpuStateHash {
            step: 12,
            pc: 13,
            hash: StateHash::new(14),
        },
        TraceRecord::PpuStateFull {
            step: 15,
            pc: 16,
            gpr: [17; 32],
            lr: 18,
            ctr: 19,
            xer: 20,
            cr: 21,
            reservation_line: Some(22),
            fpscr: 52,
            vrsave: 53,
            fpr: [54; 32],
            vr: [55; 32],
            vscr: 56,
            supervisor: 57,
        },
        TraceRecord::HostInvariantBreak {
            reason: TracedInvariantBreakReason::Unspecified,
        },
        TraceRecord::SyscallEntered {
            unit: UnitId::new(1),
            num: 23,
            args: [24; 8],
            disposition: TracedSyscallDisposition::TimerFastPath,
        },
        TraceRecord::ReservedRegionRead {
            unit: UnitId::new(1),
            step: 25,
            addr: 26,
            len: 27,
            hits: 28,
        },
        TraceRecord::SyscallReturned {
            unit: UnitId::new(1),
            code: 29,
            time: GuestTicks::new(30),
        },
        TraceRecord::HostWrite {
            writer: HostWriter::SharedViewFanout,
            space: 33,
            addr: 34,
            len: 35,
            reservations_cleared: 36,
        },
        TraceRecord::StateHashScheme {
            ppu: 37,
            checkpoint: 38,
            spu: 41,
        },
        TraceRecord::UnitStopped {
            unit: UnitId::new(1),
            status: 0x0102_0002,
            npc: 39,
        },
        TraceRecord::Barrier {
            unit: UnitId::new(2),
            pc: 40,
            kind: TracedBarrierKind::Lwsync,
        },
        TraceRecord::SpuStateHash {
            unit: UnitId::new(3),
            step: 42,
            pc: 43,
            hash: StateHash::new(44),
        },
        TraceRecord::SpuStateFull {
            unit: UnitId::new(3),
            step: 45,
            pc: 46,
            fpscr: 47,
            lslr: 48,
            interrupts_enabled: true,
            srr0: 49,
            reservation_line: Some(50),
        },
        TraceRecord::SpuRegisters {
            unit: UnitId::new(3),
            step: 45,
            first: 112,
            regs: [51; 16],
        },
        TraceRecord::UnsyncedCodeFetch {
            unit: UnitId::new(4),
            pc: 57,
            space: 58,
            line: 59,
            writer: UnitId::new(5),
            store_step: 60,
            sequence: SEQUENCE_DCBST | SEQUENCE_ICBI,
            patch_class: true,
        },
        TraceRecord::InterruptDelivered {
            unit: UnitId::new(6),
            vector: 61,
            srr0: 62,
            srr1: 62,
            thread: Some(1),
            time: GuestTicks::new(63),
        },
        TraceRecord::HypercallEntered {
            unit: UnitId::new(7),
            number: 64,
            args: [65; 8],
            pc: 66,
            thread: Some(1),
            disposition: TracedHypercallDisposition::Unmodelled,
            time: GuestTicks::new(67),
        },
        TraceRecord::HypercallReturned {
            unit: UnitId::new(7),
            status: 68,
            outputs: [69; 7],
            written: 7,
            untimed: true,
            time: GuestTicks::new(70),
        },
        TraceRecord::HypervisorConsole {
            unit: UnitId::new(7),
            console: 71,
            len: 32,
            bytes: [72; CONSOLE_RECORD_BYTES],
        },
    ]
}

#[test]
fn every_variant_encodes_to_its_declared_len_behind_its_tag() {
    for record in one_of_each() {
        let mut buf = Vec::new();
        record.encode(&mut buf);
        assert_eq!(buf[0], record.tag(), "{record:?}");
        assert_eq!(
            Some(buf.len()),
            TraceRecord::encoded_len(record.tag()),
            "{record:?}"
        );
    }
}

#[test]
fn every_known_tag_has_a_sample_and_the_next_tag_is_free() {
    let sampled: BTreeSet<u8> = one_of_each().iter().map(TraceRecord::tag).collect();
    let declared: BTreeSet<u8> = (0..=u8::MAX)
        .filter(|&t| TraceRecord::encoded_len(t).is_some())
        .collect();
    assert_eq!(sampled, declared, "a variant is missing from one_of_each");
    assert_eq!(
        declared.iter().copied().collect::<Vec<_>>(),
        (0..=TAG_HYPERVISOR_CONSOLE).collect::<Vec<_>>(),
        "tags are dense and append-only"
    );
    assert_eq!(TraceRecord::encoded_len(TAG_HYPERVISOR_CONSOLE + 1), None);
}

#[test]
fn any_prefix_shorter_than_the_declared_len_is_truncated() {
    for record in one_of_each() {
        let mut buf = Vec::new();
        record.encode(&mut buf);
        for cut in 1..buf.len() {
            assert_eq!(
                TraceRecord::decode(&buf[..cut]),
                Err(DecodeError::Truncated),
                "{record:?} cut to {cut} bytes"
            );
        }
        let (decoded, used) = TraceRecord::decode(&buf).expect("full record decodes");
        assert_eq!(decoded, record);
        assert_eq!(used, buf.len());
    }
}
