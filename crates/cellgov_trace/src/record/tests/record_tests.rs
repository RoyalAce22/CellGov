//! TraceRecord wire format -- encode/decode roundtrips, locked tags and sizes, malformed-input rejection.

use super::codec::*;
use super::error::*;
use super::reasons::*;
use super::trace_record::*;
use crate::hash::StateHash;
use crate::level::TraceLevel;
use cellgov_event::UnitId;
use cellgov_time::{Budget, Epoch, GuestTicks, InstructionCost};

fn roundtrip(r: TraceRecord) {
    let mut buf = Vec::new();
    r.encode(&mut buf);
    let (decoded, n) = TraceRecord::decode(&buf).expect("decode");
    assert_eq!(decoded, r);
    assert_eq!(n, buf.len());
}

#[test]
fn unit_scheduled_roundtrip() {
    roundtrip(TraceRecord::UnitScheduled {
        unit: UnitId::new(7),
        granted_budget: Budget::new(100),
        time: GuestTicks::new(42),
        epoch: Epoch::new(3),
    });
}

#[test]
fn step_completed_roundtrip_each_yield_reason() {
    use strum::VariantArray;
    for r in TracedYieldReason::VARIANTS {
        roundtrip(TraceRecord::StepCompleted {
            unit: UnitId::new(1),
            yield_reason: *r,
            consumed_cost: InstructionCost::new(50),
            time_after: GuestTicks::new(100),
        });
    }
}

#[test]
fn commit_applied_roundtrip() {
    roundtrip(TraceRecord::CommitApplied {
        unit: UnitId::new(2),
        writes_committed: 5,
        effects_deferred: 3,
        fault_discarded: false,
        epoch_after: Epoch::new(7),
    });
    roundtrip(TraceRecord::CommitApplied {
        unit: UnitId::new(2),
        writes_committed: 0,
        effects_deferred: 0,
        fault_discarded: true,
        epoch_after: Epoch::new(7),
    });
}

#[test]
fn state_hash_checkpoint_roundtrip_each_kind() {
    use strum::VariantArray;
    for k in HashCheckpointKind::VARIANTS {
        roundtrip(TraceRecord::StateHashCheckpoint {
            kind: *k,
            hash: StateHash::new(0xdead_beef_cafe_babe),
        });
    }
}

#[test]
fn effect_emitted_roundtrip_each_kind() {
    use strum::VariantArray;
    for (i, k) in TracedEffectKind::VARIANTS.iter().enumerate() {
        roundtrip(TraceRecord::EffectEmitted {
            unit: UnitId::new(3),
            sequence: i as u32,
            kind: *k,
        });
    }
}

#[test]
fn effect_emitted_discriminants_locked() {
    use strum::VariantArray;
    // Pinned wire values; the trace bridge pairs each with its
    // cellgov_effects::Effect variant by name. Drift breaks replay of
    // existing traces.
    assert_eq!(TracedEffectKind::SharedWriteIntent as u8, 0);
    assert_eq!(TracedEffectKind::MailboxSend as u8, 1);
    assert_eq!(TracedEffectKind::MailboxReceiveAttempt as u8, 2);
    assert_eq!(TracedEffectKind::DmaEnqueue as u8, 3);
    assert_eq!(TracedEffectKind::WaitOnEvent as u8, 4);
    assert_eq!(TracedEffectKind::WakeUnit as u8, 5);
    assert_eq!(TracedEffectKind::SignalUpdate as u8, 6);
    assert_eq!(TracedEffectKind::FaultRaised as u8, 7);
    assert_eq!(TracedEffectKind::TraceMarker as u8, 8);
    assert_eq!(TracedEffectKind::ReservationAcquire as u8, 9);
    assert_eq!(TracedEffectKind::ConditionalStore as u8, 10);
    assert_eq!(TracedEffectKind::RsxLabelWrite as u8, 11);
    assert_eq!(TracedEffectKind::RsxFlipRequest as u8, 12);
    assert_eq!(TracedEffectKind::SharedReadIntent as u8, 13);
    assert_eq!(TracedEffectKind::ClockRead as u8, 14);
    assert_eq!(TracedEffectKind::MailboxPop as u8, 15);
    assert_eq!(TracedEffectKind::MfcInvalidCommand as u8, 16);
    assert_eq!(TracedEffectKind::SpuSignalWrite as u8, 17);
    assert_eq!(TracedEffectKind::SpuLocalStoreWrite as u8, 18);
    assert_eq!(TracedEffectKind::SpuLocalStoreRead as u8, 19);
    assert_eq!(TracedEffectKind::RsxDriverQueueFlags as u8, 20);
    assert_eq!(TracedEffectKind::RsxReportTimerWrite as u8, 21);
    // Without this, a variant appended below RsxReportTimerWrite keeps every
    // assertion above green and ships with an unpinned discriminant.
    assert_eq!(TracedEffectKind::VARIANTS.len(), 22);
}

#[test]
fn barrier_kind_discriminants_locked() {
    use strum::VariantArray;
    assert_eq!(TracedBarrierKind::Sync as u8, 0);
    assert_eq!(TracedBarrierKind::Lwsync as u8, 1);
    assert_eq!(TracedBarrierKind::Ptesync as u8, 2);
    assert_eq!(TracedBarrierKind::SyncL3 as u8, 3);
    assert_eq!(TracedBarrierKind::Eieio as u8, 4);
    assert_eq!(TracedBarrierKind::Isync as u8, 5);
    assert_eq!(TracedBarrierKind::SpuSync as u8, 6);
    assert_eq!(TracedBarrierKind::SpuSyncC as u8, 7);
    assert_eq!(TracedBarrierKind::SpuDsync as u8, 8);
    assert_eq!(TracedBarrierKind::MfcFence as u8, 9);
    assert_eq!(TracedBarrierKind::MfcTagBarrier as u8, 10);
    assert_eq!(TracedBarrierKind::MfcSync as u8, 11);
    assert_eq!(TracedBarrierKind::MfcEieio as u8, 12);
    assert_eq!(TracedBarrierKind::MfcBarrier as u8, 13);
    assert_eq!(TracedBarrierKind::VARIANTS.len(), 14);
}

#[test]
fn a_barrier_record_round_trips_and_an_unknown_kind_is_refused() {
    let record = TraceRecord::Barrier {
        unit: UnitId::new(7),
        pc: 0x0001_0204,
        kind: TracedBarrierKind::Eieio,
    };
    let mut buf = Vec::new();
    record.encode(&mut buf);
    assert_eq!(TraceRecord::decode(&buf), Ok((record, buf.len())));
    let last = buf.len() - 1;
    buf[last] = 99;
    assert_eq!(
        TraceRecord::decode(&buf),
        Err(DecodeError::UnknownBarrierKind(99))
    );
}

#[test]
fn unknown_effect_kind_returns_error() {
    let mut buf = vec![TAG_EFFECT_EMITTED];
    write_u64(&mut buf, 0);
    write_u32(&mut buf, 0);
    buf.push(99);
    assert_eq!(
        TraceRecord::decode(&buf),
        Err(DecodeError::UnknownEffectKind(99))
    );
}

#[test]
fn level_classification() {
    let scheduled = TraceRecord::UnitScheduled {
        unit: UnitId::new(0),
        granted_budget: Budget::new(0),
        time: GuestTicks::ZERO,
        epoch: Epoch::ZERO,
    };
    let step = TraceRecord::StepCompleted {
        unit: UnitId::new(0),
        yield_reason: TracedYieldReason::Finished,
        consumed_cost: InstructionCost::ZERO,
        time_after: GuestTicks::ZERO,
    };
    let commit = TraceRecord::CommitApplied {
        unit: UnitId::new(0),
        writes_committed: 0,
        effects_deferred: 0,
        fault_discarded: false,
        epoch_after: Epoch::ZERO,
    };
    let hash = TraceRecord::StateHashCheckpoint {
        kind: HashCheckpointKind::CommittedMemory,
        hash: StateHash::ZERO,
    };
    let effect = TraceRecord::EffectEmitted {
        unit: UnitId::new(0),
        sequence: 0,
        kind: TracedEffectKind::SharedWriteIntent,
    };
    assert_eq!(scheduled.level(), TraceLevel::Scheduling);
    assert_eq!(step.level(), TraceLevel::Scheduling);
    assert_eq!(commit.level(), TraceLevel::Commits);
    assert_eq!(hash.level(), TraceLevel::Hashes);
    assert_eq!(effect.level(), TraceLevel::Effects);
}

#[test]
fn truncated_input_returns_error() {
    let r = TraceRecord::UnitScheduled {
        unit: UnitId::new(1),
        granted_budget: Budget::new(1),
        time: GuestTicks::ZERO,
        epoch: Epoch::ZERO,
    };
    let mut buf = Vec::new();
    r.encode(&mut buf);
    let truncated = &buf[..buf.len() - 1];
    assert_eq!(TraceRecord::decode(truncated), Err(DecodeError::Truncated));
}

#[test]
fn unknown_tag_returns_error() {
    let bad = [0xff_u8];
    assert_eq!(
        TraceRecord::decode(&bad),
        Err(DecodeError::UnknownTag(0xff))
    );
}

#[test]
fn unknown_yield_reason_returns_error() {
    let mut buf = vec![TAG_STEP_COMPLETED];
    write_u64(&mut buf, 0);
    buf.push(99);
    write_u64(&mut buf, 0);
    write_u64(&mut buf, 0);
    assert_eq!(
        TraceRecord::decode(&buf),
        Err(DecodeError::UnknownYieldReason(99))
    );
}

#[test]
fn unknown_hash_kind_returns_error() {
    let mut buf = vec![TAG_STATE_HASH_CHECKPOINT];
    buf.push(99);
    write_u64(&mut buf, 0);
    assert_eq!(
        TraceRecord::decode(&buf),
        Err(DecodeError::UnknownHashKind(99))
    );
}

#[test]
fn invalid_bool_returns_error() {
    let mut buf = vec![TAG_COMMIT_APPLIED];
    write_u64(&mut buf, 0);
    write_u32(&mut buf, 0);
    write_u32(&mut buf, 0);
    buf.push(2);
    write_u64(&mut buf, 0);
    assert_eq!(TraceRecord::decode(&buf), Err(DecodeError::InvalidBool(2)));
}

#[test]
fn fixed_sizes_match_documentation() {
    let mut buf = Vec::new();
    TraceRecord::UnitScheduled {
        unit: UnitId::new(0),
        granted_budget: Budget::new(0),
        time: GuestTicks::ZERO,
        epoch: Epoch::ZERO,
    }
    .encode(&mut buf);
    assert_eq!(buf.len(), 33);

    buf.clear();
    TraceRecord::StepCompleted {
        unit: UnitId::new(0),
        yield_reason: TracedYieldReason::BudgetExhausted,
        consumed_cost: InstructionCost::ZERO,
        time_after: GuestTicks::ZERO,
    }
    .encode(&mut buf);
    assert_eq!(buf.len(), 26);

    buf.clear();
    TraceRecord::CommitApplied {
        unit: UnitId::new(0),
        writes_committed: 0,
        effects_deferred: 0,
        fault_discarded: false,
        epoch_after: Epoch::ZERO,
    }
    .encode(&mut buf);
    assert_eq!(buf.len(), 26);

    buf.clear();
    TraceRecord::StateHashCheckpoint {
        kind: HashCheckpointKind::CommittedMemory,
        hash: StateHash::ZERO,
    }
    .encode(&mut buf);
    assert_eq!(buf.len(), 10);

    buf.clear();
    TraceRecord::EffectEmitted {
        unit: UnitId::new(0),
        sequence: 0,
        kind: TracedEffectKind::SharedWriteIntent,
    }
    .encode(&mut buf);
    assert_eq!(buf.len(), 14);

    buf.clear();
    TraceRecord::UnitBlocked {
        unit: UnitId::new(0),
        reason: TracedBlockReason::WaitOnEvent,
    }
    .encode(&mut buf);
    assert_eq!(buf.len(), 10);

    buf.clear();
    TraceRecord::UnitWoken {
        unit: UnitId::new(0),
        reason: TracedWakeReason::WakeEffect,
    }
    .encode(&mut buf);
    assert_eq!(buf.len(), 10);

    buf.clear();
    TraceRecord::PpuStateHash {
        step: 0,
        pc: 0,
        hash: StateHash::ZERO,
    }
    .encode(&mut buf);
    assert_eq!(buf.len(), 25);

    buf.clear();
    TraceRecord::SyscallEntered {
        unit: UnitId::new(0),
        num: 0,
        args: [0u64; 8],
        disposition: crate::record::TracedSyscallDisposition::Implemented,
    }
    .encode(&mut buf);
    assert_eq!(buf.len(), 82);
}

#[test]
fn unit_blocked_roundtrip_each_reason() {
    use strum::VariantArray;
    for r in TracedBlockReason::VARIANTS {
        roundtrip(TraceRecord::UnitBlocked {
            unit: UnitId::new(5),
            reason: *r,
        });
    }
}

#[test]
fn unit_blocked_reason_discriminants_locked() {
    assert_eq!(TracedBlockReason::WaitOnEvent as u8, 0);
    assert_eq!(TracedBlockReason::MailboxEmpty as u8, 1);
    assert_eq!(TracedBlockReason::DmaWait as u8, 2);
    assert_eq!(TracedBlockReason::OutboundMailboxFull as u8, 3);
    assert_eq!(TracedBlockReason::SignalEmpty as u8, 4);
    assert_eq!(TracedBlockReason::AtomicStatusEmpty as u8, 5);
    assert_eq!(TracedBlockReason::EventWait as u8, 6);
}

#[test]
fn unit_woken_reason_discriminants_locked() {
    assert_eq!(TracedWakeReason::WakeEffect as u8, 0);
    assert_eq!(TracedWakeReason::DmaCompletion as u8, 1);
    assert_eq!(TracedWakeReason::Timer as u8, 2);
}

#[test]
fn unit_woken_roundtrip_each_reason() {
    use strum::VariantArray;
    for r in TracedWakeReason::VARIANTS {
        roundtrip(TraceRecord::UnitWoken {
            unit: UnitId::new(5),
            reason: *r,
        });
    }
}

#[test]
fn ppu_state_hash_roundtrip() {
    roundtrip(TraceRecord::PpuStateHash {
        step: 42,
        pc: 0x0084_6ae0,
        hash: StateHash::new(0xdead_beef_cafe_babe),
    });
}

#[test]
fn ppu_state_hash_boundary_values_roundtrip() {
    roundtrip(TraceRecord::PpuStateHash {
        step: 0,
        pc: 0,
        hash: StateHash::new(0),
    });
    roundtrip(TraceRecord::PpuStateHash {
        step: u64::MAX,
        pc: u64::MAX,
        hash: StateHash::new(u64::MAX),
    });
}

#[test]
fn ppu_state_hash_truncated_input_is_rejected() {
    let mut buf = Vec::new();
    TraceRecord::PpuStateHash {
        step: 1,
        pc: 2,
        hash: StateHash::new(3),
    }
    .encode(&mut buf);
    for drop in 1..buf.len() {
        let truncated = &buf[..buf.len() - drop];
        assert_eq!(
            TraceRecord::decode(truncated),
            Err(DecodeError::Truncated),
            "expected Truncated after dropping {drop} byte(s)"
        );
    }
}

#[test]
fn ppu_state_hash_level_is_hashes() {
    let r = TraceRecord::PpuStateHash {
        step: 1,
        pc: 2,
        hash: StateHash::new(3),
    };
    assert_eq!(r.level(), TraceLevel::Hashes);
}

#[test]
fn ppu_state_full_roundtrip() {
    let mut gpr = [0u64; 32];
    for (i, r) in gpr.iter_mut().enumerate() {
        *r = 0x1000 + i as u64;
    }
    let mut fpr = [0u64; 32];
    for (i, r) in fpr.iter_mut().enumerate() {
        *r = 0x3ff0_0000_0000_0000 + i as u64;
    }
    let mut vr = [0u128; 32];
    for (i, r) in vr.iter_mut().enumerate() {
        *r = (u128::from(0xaaaa_0000 + i as u32) << 96) | (0x5555_0000 + i as u128);
    }
    roundtrip(TraceRecord::PpuStateFull {
        step: 99,
        pc: 0x0084_6ae0,
        gpr,
        lr: 0xdead_beef,
        ctr: 0xcafe_babe,
        xer: 1 << 29,
        cr: 0xa5a5_a5a5,
        reservation_line: Some(0x3000_1080),
        fpscr: 0x8200_40f8,
        vrsave: 0xc000_0001,
        fpr,
        vr,
        vscr: 0x0001_0001,
        supervisor: 0x5e5e_0000_1234_5678,
    });
}

#[test]
fn ppu_state_full_zero_state_roundtrip() {
    roundtrip(TraceRecord::PpuStateFull {
        step: 0,
        pc: 0,
        gpr: [0u64; 32],
        lr: 0,
        ctr: 0,
        xer: 0,
        cr: 0,
        reservation_line: None,
        fpscr: 0,
        vrsave: 0,
        fpr: [0u64; 32],
        vr: [0u128; 32],
        vscr: 0,
        supervisor: 0,
    });
}

#[test]
fn ppu_state_full_reservation_none_and_some_zero_are_distinct() {
    let none = TraceRecord::PpuStateFull {
        step: 0,
        pc: 0,
        gpr: [0u64; 32],
        lr: 0,
        ctr: 0,
        xer: 0,
        cr: 0,
        reservation_line: None,
        fpscr: 0,
        vrsave: 0,
        fpr: [0u64; 32],
        vr: [0u128; 32],
        vscr: 0,
        supervisor: 0,
    };
    let some_zero = TraceRecord::PpuStateFull {
        step: 0,
        pc: 0,
        gpr: [0u64; 32],
        lr: 0,
        ctr: 0,
        xer: 0,
        cr: 0,
        reservation_line: Some(0),
        fpscr: 0,
        vrsave: 0,
        fpr: [0u64; 32],
        vr: [0u128; 32],
        vscr: 0,
        supervisor: 0,
    };
    let (mut a, mut b) = (Vec::new(), Vec::new());
    none.encode(&mut a);
    some_zero.encode(&mut b);
    assert_ne!(a, b);
    roundtrip(some_zero);
}

#[test]
fn ppu_state_full_truncated_input_is_rejected() {
    let mut buf = Vec::new();
    TraceRecord::PpuStateFull {
        step: 1,
        pc: 2,
        gpr: [3u64; 32],
        lr: 4,
        ctr: 5,
        xer: 6,
        cr: 7,
        reservation_line: Some(8),
        fpscr: 9,
        vrsave: 10,
        fpr: [11u64; 32],
        vr: [12u128; 32],
        vscr: 13,
        supervisor: 14,
    }
    .encode(&mut buf);
    assert_eq!(buf.len(), 1098, "documented wire size");
    let truncated = &buf[..buf.len() - 1];
    assert_eq!(TraceRecord::decode(truncated), Err(DecodeError::Truncated));
}

#[test]
fn ppu_state_full_tag_is_0x08() {
    let r = TraceRecord::PpuStateFull {
        step: 0,
        pc: 0,
        gpr: [0u64; 32],
        lr: 0,
        ctr: 0,
        xer: 0,
        cr: 0,
        reservation_line: None,
        fpscr: 0,
        vrsave: 0,
        fpr: [0u64; 32],
        vr: [0u128; 32],
        vscr: 0,
        supervisor: 0,
    };
    let mut buf = Vec::new();
    r.encode(&mut buf);
    assert_eq!(buf[0], 0x08);
}

#[test]
fn ppu_state_full_level_is_hashes() {
    let r = TraceRecord::PpuStateFull {
        step: 0,
        pc: 0,
        gpr: [0u64; 32],
        lr: 0,
        ctr: 0,
        xer: 0,
        cr: 0,
        reservation_line: None,
        fpscr: 0,
        vrsave: 0,
        fpr: [0u64; 32],
        vr: [0u128; 32],
        vscr: 0,
        supervisor: 0,
    };
    assert_eq!(r.level(), TraceLevel::Hashes);
}

#[test]
fn ppu_state_hash_tag_is_0x07() {
    let r = TraceRecord::PpuStateHash {
        step: 0,
        pc: 0,
        hash: StateHash::ZERO,
    };
    let mut buf = Vec::new();
    r.encode(&mut buf);
    assert_eq!(buf[0], 0x07);
}

#[test]
fn unknown_block_reason_returns_error() {
    let mut buf = vec![TAG_UNIT_BLOCKED];
    write_u64(&mut buf, 0);
    buf.push(99);
    assert_eq!(
        TraceRecord::decode(&buf),
        Err(DecodeError::UnknownBlockReason(99))
    );
}

#[test]
fn unknown_wake_reason_returns_error() {
    let mut buf = vec![TAG_UNIT_WOKEN];
    write_u64(&mut buf, 0);
    buf.push(99);
    assert_eq!(
        TraceRecord::decode(&buf),
        Err(DecodeError::UnknownWakeReason(99))
    );
}

#[test]
fn blocked_and_woken_are_scheduling_level() {
    let blocked = TraceRecord::UnitBlocked {
        unit: UnitId::new(0),
        reason: TracedBlockReason::WaitOnEvent,
    };
    let woken = TraceRecord::UnitWoken {
        unit: UnitId::new(0),
        reason: TracedWakeReason::DmaCompletion,
    };
    assert_eq!(blocked.level(), TraceLevel::Scheduling);
    assert_eq!(woken.level(), TraceLevel::Scheduling);
}

#[test]
fn host_invariant_break_encode_decode_roundtrip() {
    use crate::record::TracedInvariantBreakReason;
    roundtrip(TraceRecord::HostInvariantBreak {
        reason: TracedInvariantBreakReason::Unspecified,
    });
}

#[test]
fn host_invariant_break_tag_is_0x09() {
    use crate::record::TracedInvariantBreakReason;
    let r = TraceRecord::HostInvariantBreak {
        reason: TracedInvariantBreakReason::Unspecified,
    };
    let mut buf = Vec::new();
    r.encode(&mut buf);
    assert_eq!(buf[0], 0x09);
    assert_eq!(
        buf.len(),
        2,
        "documented wire size: 1 tag + 1 reason byte = 2"
    );
}

#[test]
fn unknown_invariant_break_reason_returns_error() {
    let mut buf = vec![TAG_HOST_INVARIANT_BREAK];
    buf.push(99);
    assert_eq!(
        TraceRecord::decode(&buf),
        Err(DecodeError::UnknownInvariantBreakReason(99))
    );
}

#[test]
fn host_invariant_break_level_is_scheduling() {
    use crate::record::TracedInvariantBreakReason;
    let r = TraceRecord::HostInvariantBreak {
        reason: TracedInvariantBreakReason::Unspecified,
    };
    assert_eq!(r.level(), TraceLevel::Scheduling);
}

#[test]
fn syscall_entered_roundtrip_each_disposition() {
    use crate::record::TracedSyscallDisposition;
    use strum::VariantArray;
    for d in TracedSyscallDisposition::VARIANTS {
        roundtrip(TraceRecord::SyscallEntered {
            unit: UnitId::new(7),
            num: 0xDEAD_BEEF_CAFE_F00D,
            args: [0x10, 0x20, 0x30, 0x40, 0x50, 0x60, 0x70, 0x80],
            disposition: *d,
        });
    }
}

#[test]
fn syscall_entered_tag_is_0x0a() {
    use crate::record::TracedSyscallDisposition;
    let r = TraceRecord::SyscallEntered {
        unit: UnitId::new(0),
        num: 0,
        args: [0u64; 8],
        disposition: TracedSyscallDisposition::Implemented,
    };
    let mut buf = Vec::new();
    r.encode(&mut buf);
    assert_eq!(buf[0], 0x0a);
    assert_eq!(
        buf.len(),
        82,
        "documented wire size: 1 tag + 8 unit + 8 num + 8*8 args + 1 disposition = 82"
    );
}

#[test]
fn syscall_entered_disposition_discriminants_locked() {
    use crate::record::TracedSyscallDisposition;
    assert_eq!(TracedSyscallDisposition::Implemented as u8, 0);
    assert_eq!(TracedSyscallDisposition::Unsupported as u8, 1);
    assert_eq!(TracedSyscallDisposition::UnresolvedImport as u8, 2);
    assert_eq!(TracedSyscallDisposition::Malformed as u8, 3);
    assert_eq!(TracedSyscallDisposition::Hypercall as u8, 4);
    assert_eq!(TracedSyscallDisposition::TimerFastPath as u8, 5);
    assert_eq!(TracedSyscallDisposition::NoSuchSyscall as u8, 6);
}

#[test]
fn syscall_entered_level_is_scheduling() {
    use crate::record::TracedSyscallDisposition;
    let r = TraceRecord::SyscallEntered {
        unit: UnitId::new(0),
        num: 0,
        args: [0u64; 8],
        disposition: TracedSyscallDisposition::Implemented,
    };
    assert_eq!(r.level(), TraceLevel::Scheduling);
}

#[test]
fn unknown_syscall_disposition_returns_error() {
    let mut buf = vec![TAG_SYSCALL_ENTERED];
    // unit + num + args = 8 + 8 + 64 = 80 zero bytes
    buf.extend(std::iter::repeat_n(0u8, 80));
    buf.push(99);
    assert_eq!(
        TraceRecord::decode(&buf),
        Err(DecodeError::UnknownSyscallDisposition(99))
    );
}

#[test]
fn syscall_entered_truncated_input_is_rejected() {
    use crate::record::TracedSyscallDisposition;
    let mut buf = Vec::new();
    TraceRecord::SyscallEntered {
        unit: UnitId::new(1),
        num: 0x10,
        args: [0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88],
        disposition: TracedSyscallDisposition::Implemented,
    }
    .encode(&mut buf);
    for drop in 1..buf.len() {
        let truncated = &buf[..buf.len() - drop];
        assert_eq!(
            TraceRecord::decode(truncated),
            Err(DecodeError::Truncated),
            "expected Truncated after dropping {drop} byte(s)"
        );
    }
}

#[test]
fn reserved_region_read_encode_decode_roundtrip() {
    roundtrip(TraceRecord::ReservedRegionRead {
        unit: UnitId::new(3),
        step: 77,
        addr: 0xC000_0010,
        len: 4,
        hits: 9,
    });
}

#[test]
fn reserved_region_read_tag_is_0x0b() {
    let r = TraceRecord::ReservedRegionRead {
        unit: UnitId::new(0),
        step: 0,
        addr: 0,
        len: 0,
        hits: 0,
    };
    let mut buf = Vec::new();
    r.encode(&mut buf);
    assert_eq!(buf[0], 0x0b);
    assert_eq!(
        buf.len(),
        33,
        "documented wire size: 1 tag + unit, step, addr as u64 + len, hits as u32"
    );
    assert_eq!(r.level(), TraceLevel::Hashes);
}

#[test]
fn syscall_returned_encode_decode_roundtrip() {
    roundtrip(TraceRecord::SyscallReturned {
        unit: UnitId::new(5),
        code: 0x8001_0002,
        time: GuestTicks::new(123_456),
    });
}

#[test]
fn syscall_returned_tag_is_0x0c() {
    let r = TraceRecord::SyscallReturned {
        unit: UnitId::new(0),
        code: 0,
        time: GuestTicks::ZERO,
    };
    let mut buf = Vec::new();
    r.encode(&mut buf);
    assert_eq!(buf[0], 0x0c);
    assert_eq!(
        buf.len(),
        25,
        "documented wire size: 1 tag + unit, code, time as u64"
    );
    assert_eq!(r.level(), TraceLevel::Scheduling);
}
