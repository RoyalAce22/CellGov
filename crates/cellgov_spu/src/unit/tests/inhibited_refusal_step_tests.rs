//! A refused atomic command on caching-inhibited storage is a channel
//! write that [`step::execute_instruction`] sequences as every other one:
//! the decrementer sample first, then the event update.

use crate::exec::SpuStepOutcome;
use crate::instruction::SpuInstruction;
use crate::state::SpuState;
use crate::unit::step;
use cellgov_dma::MfcCommandError;
use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_mem::{GuestMemory, PageSize, Region};
use cellgov_ps3_abi::hw::spu::{
    self, event::TM, MFC_GETLLAR, MFC_PUTLLC, MFC_PUTLLUC, MFC_PUTQLLUC,
};

const UNIT: UnitId = UnitId::new(0);

/// The caching-inhibited block.
const INHIBITED: u64 = 0x1_0000;

/// The time base at which the program loads the decrementer.
const LOAD_TB: u64 = 1_000;

/// The count the program loads.
const COUNT: u32 = 500;

/// The guest tick at which the time base reads `tb`.
fn at_tb(tb: u64) -> cellgov_time::GuestTicks {
    cellgov_time::GuestTicks::new(tb * cellgov_time::TICKS_PER_TB_TICK)
}

/// Memory with a plain block below a caching-inhibited block.
fn memory() -> GuestMemory {
    let mut memory =
        GuestMemory::from_regions(vec![Region::new(0, 0x1_0000, "plain", PageSize::Page64K)])
            .expect("one region");
    memory
        .install_caching_inhibited_region(INHIBITED, 0x1_0000, "inhibited", PageSize::Page64K)
        .expect("the block is free");
    memory
}

/// Runs a write of `value` to `channel` from r4 through the step.
fn write(state: &mut SpuState, memory: &GuestMemory, channel: u8, value: u32) -> SpuStepOutcome {
    state.set_reg_word_splat(4, value);
    step::execute_instruction(
        &SpuInstruction::Wrch { channel, rt: 4 },
        state,
        UNIT,
        memory,
    )
}

/// A state with Tm enabled and the decrementer loaded with [`COUNT`] at
/// [`LOAD_TB`], and with MFC_EAL naming the inhibited block.
fn loaded(memory: &GuestMemory) -> SpuState {
    let mut state = SpuState::new();
    state.set_clock(at_tb(LOAD_TB));
    write(&mut state, memory, spu::SPU_WR_EVENT_MASK, TM);
    write(&mut state, memory, spu::SPU_WR_DEC, COUNT);
    state.channels.mfc_tag_id = 1;
    state.channels.mfc_eah = 0;
    state.channels.mfc_eal = INHIBITED as u32;
    state.channels.clock_read = false;
    state
}

/// [CBEA p:150 s:9.11.1] the decrementer event is set when the most significant bit of the count changes from 0 to 1.
#[test]
fn a_refused_atomic_write_past_the_decrementer_zero_raises_tm_and_reads_the_clock() {
    let memory = memory();
    // (command, time base offset from the load, whether Tm rises).
    // Sorted by command, then offset.
    let rows = [
        (MFC_GETLLAR, u64::from(COUNT), false),
        (MFC_GETLLAR, u64::from(COUNT) + 1, true),
        (MFC_PUTLLC, u64::from(COUNT) + 1, true),
        (MFC_PUTLLUC, u64::from(COUNT) + 1, true),
        (MFC_PUTQLLUC, u64::from(COUNT) + 1, true),
    ];
    for (command, offset, rises) in rows {
        let mut state = loaded(&memory);
        state.set_clock(at_tb(LOAD_TB + offset));
        let outcome = write(&mut state, &memory, spu::MFC_CMD, command);
        let SpuStepOutcome::Yield { effects, .. } = outcome else {
            panic!("{command:#x}: a refusal yields, got {outcome:?}");
        };
        let [Effect::MfcInvalidCommand {
            command: refused, ..
        }] = effects.as_slice()
        else {
            panic!("{command:#x}: one refusal, got {effects:?}");
        };
        assert_eq!(
            refused.error,
            MfcCommandError::DataStorage { ea: INHIBITED },
            "{command:#x}"
        );
        assert_eq!(
            state.channels.pending_events & TM != 0,
            rises,
            "{command:#x} at +{offset}: Tm"
        );
        assert_eq!(
            state.channels.clock_read, rises,
            "{command:#x} at +{offset}: the step that raises Tm reads the clock"
        );
    }
}

/// A device register file that refuses every store.
fn refuse(
    _: &mut [cellgov_mem::RegisterWord],
    _: usize,
    _: cellgov_mem::RegisterStore,
    _: cellgov_mem::DmaView<'_>,
) -> bool {
    false
}

/// The 8 bytes at the inhibited block's first line plus 0x40.
fn owned_in_the_inhibited_line(_: &[cellgov_mem::RegisterWord]) -> cellgov_mem::OwnedBytes {
    let range = cellgov_mem::ByteRange::new(cellgov_mem::GuestAddr::new(INHIBITED + 0x40), 8);
    range.map_or(
        cellgov_mem::OwnedBytes::Unnamed,
        cellgov_mem::OwnedBytes::Range,
    )
}

/// The refusal of a line on caching-inhibited storage outranks the stop
/// at a device-owned byte in the same line: the MFC moves no byte of a
/// refused line, so no owned byte is read or written.
#[test]
fn an_atomic_command_on_an_inhibited_line_with_an_owned_byte_is_refused_not_stopped() {
    use crate::SpuExecutionUnit;
    use cellgov_exec::{ExecutionContext, ExecutionUnit, YieldReason};
    let span = 0x4_0000;
    let mut memory = memory();
    memory.declare_unmodelled(span, 0x1000).expect("free span");
    memory
        .declare_registers(&[(span, cellgov_mem::RegisterWord::known(0))], refuse)
        .expect("one register");
    memory
        .declare_register_owner(span, owned_in_the_inhibited_line)
        .expect("an owner");
    for command in [MFC_GETLLAR, MFC_PUTLLC, MFC_PUTLLUC] {
        let mut unit = SpuExecutionUnit::new(UNIT);
        let s = unit.state_mut();
        s.ls[0..4].copy_from_slice(&crate::test_asm::wrch(spu::MFC_CMD, 4).to_be_bytes());
        s.set_reg_word_splat(4, command);
        s.channels.mfc_eal = INHIBITED as u32;
        let mut effects = Vec::new();
        let ctx = ExecutionContext::new(&memory);
        let r = unit.run_until_yield(cellgov_time::Budget::new(1), &ctx, &mut effects);
        assert_eq!(r.fault, None, "{command:#x}: no stop");
        assert_eq!(r.yield_reason, YieldReason::DmaSubmitted, "{command:#x}");
        let refusals: Vec<_> = effects
            .iter()
            .filter_map(|e| match e {
                Effect::MfcInvalidCommand { command, .. } => Some(command.error),
                _ => None,
            })
            .collect();
        assert_eq!(
            refusals,
            [MfcCommandError::DataStorage { ea: INHIBITED }],
            "{command:#x}"
        );
    }
}
