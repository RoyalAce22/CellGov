//! A lock-line command through the pipeline-free step, against main
//! storage that holds no attribute (`Cacheable`), against storage that
//! holds a read-only page, and against storage whose line the MFC does
//! not translate.

use cellgov_dma::MfcCommandError;
use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_ps3_abi::hw::spu::{MFC_CMD, MFC_GETLLAR, MFC_PUTLLC, MFC_PUTLLUC, MFC_PUTQLLUC};
use cellgov_spu::exec::{Cacheable, MainStorage, SpuStepOutcome};
use cellgov_spu::instruction::SpuInstruction;
use cellgov_spu::state::SpuState;
use cellgov_spu::step;

/// The reservation line the commands name.
const LINE: u64 = 0x1000;

/// Whether `[base, base + len)` touches the line at `LINE`.
fn touches_line(base: u64, len: u64) -> bool {
    base < LINE + 0x80 && LINE < base + len
}

/// Main storage with a read-only page over the whole line.
struct ReadOnlyLine;

impl MainStorage for ReadOnlyLine {
    fn caching_inhibited(&self, _base: u64, _len: u64) -> bool {
        false
    }

    fn read_only(&self, base: u64, len: u64) -> bool {
        touches_line(base, len)
    }

    fn mfc_unmapped(&self, _base: u64, _len: u64) -> bool {
        false
    }
}

/// Main storage with a read-only page over the whole line, in a span
/// that the MFC does not translate.
struct UnmappedReadOnlyLine;

impl MainStorage for UnmappedReadOnlyLine {
    fn caching_inhibited(&self, _base: u64, _len: u64) -> bool {
        false
    }

    fn read_only(&self, base: u64, len: u64) -> bool {
        touches_line(base, len)
    }

    fn mfc_unmapped(&self, base: u64, len: u64) -> bool {
        touches_line(base, len)
    }
}

/// The refusal that issuing `command` on `LINE` raises against `storage`,
/// or `None` when the command is accepted.
fn refusal(command: u32, storage: &dyn MainStorage) -> Option<MfcCommandError> {
    let mut state = SpuState::new();
    state.set_reg_word_splat(11, command);
    let c = &mut state.channels;
    c.mfc_lsa = 0x400;
    c.mfc_eal = LINE as u32;
    c.mfc_size = 128;
    c.mfc_tag_id = 3;
    let instruction = SpuInstruction::Wrch {
        channel: MFC_CMD,
        rt: 11,
    };
    let SpuStepOutcome::Yield { effects, .. } =
        step::execute_instruction(&instruction, &mut state, UnitId::new(0), storage)
    else {
        return None;
    };
    effects.iter().find_map(|effect| match effect {
        Effect::MfcInvalidCommand { command, .. } => Some(command.error),
        _ => None,
    })
}

/// [CBEA p:120 s:9.1.7] a segment fault raises the MFC data-segment interrupt; a mapping fault or a protection violation raises the MFC data-storage interrupt.
#[test]
fn a_lock_line_command_is_refused_by_a_read_only_page_for_a_write_and_by_an_untranslated_line_for_any_form(
) {
    let refused = Some(MfcCommandError::DataStorage { ea: LINE });
    let segment = Some(MfcCommandError::DataSegment { ea: LINE });
    // (command, the refusal on storage with no attribute, the refusal on
    // storage with a read-only line, the refusal when the MFC does not
    // translate that read-only line). The getllar reads the line. The
    // segment fault outranks the storage fault, as the segment check
    // comes before the page check in the MFC's translation; no console
    // capture holds a line that is both yet. Sorted by opcode.
    let rows = [
        (MFC_PUTLLUC, None, refused, segment),
        (MFC_PUTLLC, None, refused, segment),
        (MFC_PUTQLLUC, None, refused, segment),
        (MFC_GETLLAR, None, None, segment),
    ];
    for (command, plain, read_only, unmapped) in rows {
        assert_eq!(
            refusal(command, &Cacheable),
            plain,
            "command 0x{command:x} on storage with no attribute"
        );
        assert_eq!(
            refusal(command, &ReadOnlyLine),
            read_only,
            "command 0x{command:x} on a read-only line"
        );
        assert_eq!(
            refusal(command, &UnmappedReadOnlyLine),
            unmapped,
            "command 0x{command:x} on a read-only line the MFC does not translate"
        );
    }
}
