//! The SPE problem-state operations on one SPU: status, stop request,
//! next PC, the signal-notification registers and the outbound mailbox.

use crate::stop::SpuStopKind;
use crate::SpuExecutionUnit;
use cellgov_event::UnitId;
use cellgov_exec::{
    ChannelPort, ExecutionContext, ExecutionUnit, OutMailboxes, ProblemStateError, SignalNotifier,
    StopRegisters, UnitStatus, YieldReason,
};
use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::hw::spu::{
    MFC_RD_TAG_STAT, SPU_RD_EVENT_STAT, SPU_RD_SIG_NOTIFY_1, SPU_RD_SIG_NOTIFY_2, SPU_STATUS_P,
    SPU_STATUS_R, SPU_STATUS_W, SPU_WR_OUT_INTR_MBOX, SPU_WR_OUT_MBOX,
};
use cellgov_time::Budget;

use crate::state::{SignalNotifyMode, TagUpdateCondition};
use crate::test_asm::{il, rchcnt, rdch, wrch};

fn unit_with(program: &[u32]) -> SpuExecutionUnit {
    let mut unit = SpuExecutionUnit::new(UnitId::new(1));
    for (i, word) in program.iter().enumerate() {
        unit.state_mut().ls[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    unit
}

fn run(unit: &mut SpuExecutionUnit) -> cellgov_exec::ExecutionStepResult {
    let mem = GuestMemory::new(0x1000);
    let mut effects = Vec::new();
    unit.run_until_yield(Budget::new(20), &ExecutionContext::new(&mem), &mut effects)
}

/// [CBEA p:94 s:8.5.2] R is 1 while the SPU runs; a stop-and-signal clears it and sets P.
#[test]
fn the_status_word_reports_a_running_spu_and_a_stopped_one() {
    let mut unit = unit_with(&[0x0000_0005]);
    assert_eq!(unit.spu_status(), Some(SPU_STATUS_R));
    run(&mut unit);
    assert_eq!(unit.spu_status(), Some((5 << 16) | SPU_STATUS_P));
}

/// [CBEA p:92 s:8.5.1] a stop request stops instruction issue; [CBEA p:95 s:8.5.3] SPU_NPC names the next instruction.
#[test]
fn a_stop_request_stops_a_running_spu_at_its_next_instruction() {
    let mut unit = unit_with(&[]);
    unit.state_mut().pc = 0x40;
    assert_eq!(unit.request_stop(false), Ok(()));
    assert_eq!(unit.status(), UnitStatus::Finished);
    assert_eq!(
        unit.stop_registers(),
        Some(StopRegisters {
            status: 0,
            npc: 0x40
        })
    );
    unit.restart().expect("a requested stop restarts");
    assert_eq!(
        (unit.status(), unit.state().pc),
        (UnitStatus::Runnable, 0x40)
    );
}

/// [CBEA p:94 s:8.5.2] W is set with the stopped status when the SPU was waiting on a blocked channel.
#[test]
fn a_stop_request_on_a_waiting_spu_sets_w() {
    let mut unit = unit_with(&[]);
    unit.request_stop(true).expect("the SPU has problem state");
    assert_eq!(unit.spu_status(), Some(SPU_STATUS_W));
}

#[test]
fn a_stop_request_leaves_a_stopped_spu_and_a_refused_one_as_they_are() {
    let mut stopped = unit_with(&[0x0000_0005]);
    run(&mut stopped);
    stopped.request_stop(false).expect("problem state");
    assert_eq!(
        stopped.state().stop.map(|stop| stop.kind),
        Some(SpuStopKind::Stop)
    );

    // SPU_WrOutIntrMbox with no reader connected: refused by name.
    let mut refused = unit_with(&[wrch(0x1E, 3)]);
    assert_eq!(run(&mut refused).yield_reason, YieldReason::Fault);
    refused.request_stop(false).expect("problem state");
    assert_eq!(refused.status(), UnitStatus::Faulted);
    assert_eq!(refused.state().stop, None);
}

/// [CBEA p:95 s:8.5.3] a write updates SPU_NPC only while the SPU is stopped.
/// [CBEA p:96 s:8.5.3] bit 30 is reserved and bit 31 is the interrupt-enable state at start.
/// [SPU-ISA p:31 s:3] the LSLR must not change while the SPU is running.
#[test]
fn spu_npc_and_the_storage_limit_take_a_write_only_while_the_spu_is_stopped() {
    let mut unit = unit_with(&[]);
    assert_eq!(unit.write_npc(0x100), Err(ProblemStateError::Running));
    let running = unit.set_local_storage_limit(0xFFFF);
    assert_eq!(running, Err(ProblemStateError::Running));
    assert_eq!(unit.local_storage_limit(), Some(0x3_FFFF));
    unit.request_stop(false).expect("problem state");
    unit.write_npc(0x2_0103)
        .expect("a stopped SPU takes the write");
    assert_eq!(unit.stop_registers().map(|regs| regs.npc), Some(0x2_0101));
    assert_eq!(unit.set_local_storage_limit(0xFFFF), Ok(()));
    assert_eq!(unit.local_storage_limit(), Some(0xFFFF));
    assert_eq!(unit.stop_registers().map(|regs| regs.npc), Some(0x101));
    unit.restart().expect("restart");
    assert_eq!(unit.state().pc, 0x100);
    assert!(unit.state().interrupts_enabled());

    // A unit that CellGov refused is not stopped.
    let mut refused = unit_with(&[wrch(0x1E, 3)]);
    assert_eq!(run(&mut refused).yield_reason, YieldReason::Fault);
    let limit = refused.set_local_storage_limit(0xFFFF);
    assert_eq!(limit, Err(ProblemStateError::Refused));
}

/// [CBEA p:101 s:8.7] overwrite mode sets the channel to the data, logical OR mode ORs it in; both set the count to 1.
#[test]
fn a_signal_write_follows_the_register_mode_and_sets_its_count() {
    let mut unit = unit_with(&[
        rchcnt(3, SPU_RD_SIG_NOTIFY_1),
        rchcnt(4, SPU_RD_SIG_NOTIFY_2),
        0,
    ]);
    unit.write_signal(SignalNotifier::One, 0b01)
        .expect("signal");
    unit.write_signal(SignalNotifier::One, 0b10)
        .expect("signal");
    unit.state_mut().signals[1].mode = SignalNotifyMode::LogicalOr;
    unit.write_signal(SignalNotifier::Two, 0b01)
        .expect("signal");
    unit.write_signal(SignalNotifier::Two, 0b10)
        .expect("signal");
    assert_eq!(
        unit.state().signals.map(|r| (r.word, r.pending)),
        [(0b10, true), (0b11, true)]
    );
    run(&mut unit);
    assert_eq!((unit.state().reg_word(3), unit.state().reg_word(4)), (1, 1));
}

/// [CBEA p:98 s:8.6.1] an MMIO read of SPU_Out_Mbox returns the message the SPU wrote and frees its entry.
/// [CBEA p:133 s:9.5.1] SPU_WrOutMbox counts its free entries.
#[test]
fn the_outbound_mailbox_holds_the_spus_message_until_it_is_read() {
    let mut unit = unit_with(&[
        il(4, 42),
        wrch(SPU_WR_OUT_MBOX, 4),
        rchcnt(3, SPU_WR_OUT_MBOX),
        0,
    ]);
    run(&mut unit);
    assert_eq!(unit.state().reg_word(3), 0, "the one entry is full");
    assert_eq!(unit.read_out_mbox(), Ok(Some(42)));
    assert_eq!(unit.read_out_mbox(), Ok(None));
}

/// [CBEA p:98 s:8.6.1] a write to a full outbound mailbox stalls the SPU until another processor reads it.
#[test]
fn a_write_to_a_full_outbound_mailbox_stalls_on_the_write() {
    let mut unit = unit_with(&[wrch(SPU_WR_OUT_MBOX, 4)]);
    unit.state_mut().channels.out_mbox = Some(1);
    let result = run(&mut unit);
    assert_eq!(result.yield_reason, YieldReason::ChannelStall);
    assert_eq!(result.fault, None);
    assert_eq!(unit.state().pc, 0, "the write did not retire");
    assert_eq!(unit.state().channels.out_mbox, Some(1));
    assert_eq!(
        unit.channel_stall(),
        Some(cellgov_exec::ChannelStall {
            channel: SPU_WR_OUT_MBOX,
            wake: cellgov_exec::StallWake::OutboundMailboxRead,
        })
    );
}

/// [CBEA p:134 s:9.5.2] a connected interrupt mailbox holds the SPU's message until a read frees it, and counts its free entries.
#[test]
fn a_connected_interrupt_mailbox_holds_the_spus_message_until_it_is_read() {
    let mut unit = unit_with(&[
        il(4, 0x1EEF),
        wrch(SPU_WR_OUT_INTR_MBOX, 4),
        rchcnt(3, SPU_WR_OUT_INTR_MBOX),
        il(5, 7),
        wrch(SPU_WR_OUT_MBOX, 5),
        0,
    ]);
    unit.connect_out_intr_mbox().expect("problem state");
    run(&mut unit);
    assert_eq!(unit.state().reg_word(3), 0, "the one entry is full");
    assert_eq!(
        unit.out_mailboxes(),
        Some(OutMailboxes {
            out_mbox: Some(7),
            out_intr_mbox: Some(0x1EEF),
        })
    );
    assert!(unit.take_out_intr_mbox_interrupt(), "the write sent one");
    assert!(!unit.take_out_intr_mbox_interrupt(), "the take cleared it");
    assert_eq!(unit.read_out_intr_mbox(), Ok(Some(0x1EEF)));
    assert_eq!(unit.read_out_intr_mbox(), Ok(None));
    assert_eq!(unit.read_out_mbox(), Ok(Some(7)), "the other mailbox stays");
}

#[test]
fn a_write_to_a_full_interrupt_mailbox_stalls_on_the_write() {
    let mut unit = unit_with(&[wrch(SPU_WR_OUT_INTR_MBOX, 4)]);
    unit.connect_out_intr_mbox().expect("problem state");
    unit.state_mut().channels.out_intr_mbox = Some(1);
    let result = run(&mut unit);
    assert_eq!(result.yield_reason, YieldReason::ChannelStall);
    assert_eq!(unit.state().pc, 0, "the write did not retire");
    assert_eq!(
        unit.channel_stall(),
        Some(cellgov_exec::ChannelStall {
            channel: SPU_WR_OUT_INTR_MBOX,
            wake: cellgov_exec::StallWake::OutboundMailboxRead,
        })
    );
}

#[test]
fn an_unconnected_interrupt_mailbox_refuses_the_write_by_name() {
    let mut unit = unit_with(&[
        rchcnt(3, SPU_WR_OUT_INTR_MBOX),
        wrch(SPU_WR_OUT_INTR_MBOX, 4),
    ]);
    let result = run(&mut unit);
    assert_eq!(result.yield_reason, YieldReason::Fault);
    assert_eq!(unit.state().reg_word(3), 1, "the count still reads free");
    assert_eq!(unit.state().channels.out_intr_mbox, None);
    assert!(!unit.take_out_intr_mbox_interrupt());
}

/// [CBEA p:136 s:9.6] a read with count 1 returns the contents and resets the contents and the count to 0.
/// [CBEA p:137 s:9.6.1], [CBEA p:138 s:9.6.2] the read resets the bits that were set.
#[test]
fn a_signal_read_returns_the_word_and_clears_the_register() {
    let mut unit = unit_with(&[
        rdch(3, SPU_RD_SIG_NOTIFY_1),
        rdch(4, SPU_RD_SIG_NOTIFY_2),
        rchcnt(5, SPU_RD_SIG_NOTIFY_1),
        rchcnt(6, SPU_RD_SIG_NOTIFY_2),
        0,
    ]);
    unit.state_mut().signals[1].mode = SignalNotifyMode::LogicalOr;
    for value in [0b01, 0b10] {
        unit.write_signal(SignalNotifier::One, value)
            .expect("signal");
        unit.write_signal(SignalNotifier::Two, value << 4)
            .expect("signal");
    }
    assert_eq!(run(&mut unit).yield_reason, YieldReason::Finished);
    let state = unit.state();
    assert_eq!(
        [3, 4, 5, 6].map(|r| state.reg_word(r)),
        [0b10, 0b11 << 4, 0, 0]
    );
    assert_eq!(state.signals.map(|r| (r.word, r.pending)), [(0, false); 2]);
}

/// [CBEA p:237 s:16.3.2] a data store does not change the count.
/// [CBEA p:238 s:16.3.3] gives the initial counts of the channels, except x'9'.
/// [CBEA p:143 s:9.10] the count of channel x'9' is 1 with no request outstanding.
#[test]
fn the_channel_ports_empty_a_filled_channel_and_read_back_each_data_store() {
    use ChannelPort::{Count, Data};
    let mut unit = unit_with(&[]);
    let state = unit.state_mut();
    for signal in &mut state.signals {
        (signal.word, signal.pending) = (0x51, true);
    }
    let channels = &mut state.channels;
    (channels.pending_events, channels.event_count) = (0x52, true);
    channels.mssync_tracking = Some(4);
    channels.tag_status_read = Some(0x53);
    channels.list_stall_status = 0x54;
    (channels.atomic_status, channels.atomic_status_ready) = (0x55, true);
    (channels.out_mbox, channels.out_intr_mbox) = (Some(1), Some(2));

    // Channel, count of the filled channel, count of the empty channel,
    // and the data before and after a store of the empty count.
    let cases = [
        (0, 1, 0, Some((0x52, 0x52))),
        (3, 1, 0, Some((0x51, 0x51))),
        (4, 1, 0, Some((0x51, 0x51))),
        (9, 0, 1, None),
        (24, 1, 0, Some((0x53, 0))),
        (25, 1, 0, Some((0x54, 0))),
        (27, 1, 0, Some((0x55, 0x55))),
        (28, 0, 1, None),
        (30, 0, 1, None),
    ];
    for (channel, filled, empty, data) in cases {
        let word = |unit: &SpuExecutionUnit, port| unit.read_channel_port(port).unwrap();
        assert_eq!(word(&unit, Count(channel)), Some(filled), "{channel}");
        assert_eq!(word(&unit, Data(channel)), data.map(|d| d.0), "{channel}");
        // The unit takes no count of a filled channel, even the count that
        // the channel holds.
        let refused = unit.write_channel_port(Count(channel), filled);
        assert_eq!(refused, Ok(false), "{channel}");
        assert_eq!(word(&unit, Count(channel)), Some(filled), "{channel}");
        if matches!(channel, 24 | 25) {
            let refused = unit.write_channel_port(Data(channel), 0);
            assert_eq!(refused, Ok(false), "{channel}");
        }
        let taken = unit.write_channel_port(Count(channel), empty);
        assert_eq!(taken, Ok(true), "{channel}");
        assert_eq!(word(&unit, Count(channel)), Some(empty), "{channel}");
        assert_eq!(word(&unit, Data(channel)), data.map(|d| d.1), "{channel}");
        // An empty channel takes the data 0 again.
        if matches!(channel, 24 | 25) {
            let taken = unit.write_channel_port(Data(channel), 0);
            assert_eq!(taken, Ok(true), "{channel}");
        }
    }

    // The command queue is empty, and the unit holds no tag update request,
    // so channels 21 and 23 take the count that they hold.
    for (channel, held) in [(21, 16), (23, 1)] {
        let count = unit.read_channel_port(Count(channel));
        assert_eq!(count, Ok(Some(held)), "{channel}");
        let taken = unit.write_channel_port(Count(channel), held);
        assert_eq!(taken, Ok(true), "{channel}");
    }

    // The mask (channel 1) goes first, so the store of the pending events
    // (channel 0) gives an enabled event.
    for channel in [1, 0, 3, 4, 27] {
        let count = unit.read_channel_port(Count(channel));
        let taken = unit.write_channel_port(Data(channel), 0x60);
        assert_eq!(taken, Ok(true), "{channel}");
        let read = unit.read_channel_port(Data(channel));
        assert_eq!(read, Ok(Some(0x60)), "{channel}");
        assert_eq!(unit.read_channel_port(Count(channel)), count, "{channel}");
    }
    // [CBEA p:237 s:16.3.2] the store of an enabled pending event causes no channel activity.
    assert!(!unit.state().channels.event_count);

    // One command holds a slot of the queue, and the runtime holds the
    // inbound mailbox (channel 29).
    unit.state_mut().channels.cmd_queue_free = 15;
    for port in [Count(1), Count(7), Count(29), Data(21), Data(28), Data(29)] {
        assert_eq!(unit.read_channel_port(port), Ok(None), "{port:?}");
    }
    let before = unit.snapshot();
    for (port, value) in [
        (Count(1), 1),
        (Count(7), 0),
        (Count(21), 15),
        (Count(21), 16),
        (Count(23), 0),
        (Count(29), 0),
        (Data(24), 1),
        (Data(25), 1),
        (Data(28), 0),
        (Data(29), 0),
    ] {
        let refused = unit.write_channel_port(port, value);
        assert_eq!(refused, Ok(false), "{port:?}");
        assert!(unit.snapshot() == before, "{port:?} changed the unit");
    }
}

/// [CBEA p:164 s:9.12.9] a store of 0 to the S1 bit of the pending event register clears S1, and a count that changes from 0 sets it.
#[test]
fn a_store_of_the_pending_events_clears_the_event_of_an_unread_signal() {
    let mut unit = unit_with(&[]);
    unit.write_signal(SignalNotifier::One, 1).expect("signal");
    let taken = unit.write_channel_port(ChannelPort::Data(SPU_RD_EVENT_STAT), 0);
    assert_eq!(taken, Ok(true));
    run(&mut unit);
    assert_eq!(unit.state().channels.pending_events, 0);
}

/// [CBEA p:127 s:9.3.5] a waiting request updates the status when its tag groups complete.
#[test]
fn a_count_store_of_the_tag_status_ends_a_waiting_update_request() {
    for (stored, count) in [(false, 1), (true, 0)] {
        let mut unit = unit_with(&[rchcnt(3, MFC_RD_TAG_STAT), 0]);
        unit.state_mut().channels.tag_mask = 1;
        unit.state_mut().channels.tag_update = Some(TagUpdateCondition::All);
        if stored {
            let taken = unit.write_channel_port(ChannelPort::Count(MFC_RD_TAG_STAT), 0);
            assert_eq!(taken, Ok(true));
        }
        run(&mut unit);
        assert_eq!(unit.state().reg_word(3), count, "stored: {stored}");
    }
}

/// [CBEA p:136 s:9.6] a read with count 0 stalls the SPU.
#[test]
fn a_signal_read_with_nothing_written_stalls_on_its_register() {
    for (channel, register) in [
        (SPU_RD_SIG_NOTIFY_1, SignalNotifier::One),
        (SPU_RD_SIG_NOTIFY_2, SignalNotifier::Two),
    ] {
        let mut unit = unit_with(&[rdch(3, channel), 0]);
        let result = run(&mut unit);
        assert_eq!(result.yield_reason, YieldReason::ChannelStall);
        assert_eq!(unit.state().pc, 0, "the read did not retire");
        assert_eq!(
            unit.channel_stall(),
            Some(cellgov_exec::ChannelStall {
                channel,
                wake: cellgov_exec::StallWake::SignalWrite(register),
            })
        );
        unit.write_signal(register, 7).expect("signal");
        assert_eq!(run(&mut unit).yield_reason, YieldReason::Finished);
        assert_eq!(unit.state().reg_word(3), 7, "the read runs again");
    }
}
