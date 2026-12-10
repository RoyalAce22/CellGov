//! The cause and MFC_DAR word of the exception event per refusal.

use cellgov_dma::{InvalidMfcCommand, MfcCommandError, MfcParameters};
use cellgov_ps3_abi::hw::spu::{MFC_GET, MFC_GETLLAR, MFC_PUT, MFC_PUTLLC, MFC_PUTLLUC};
use cellgov_ps3_abi::lv2::spu::event;

use super::group_exception_cause;

/// The command `word` refused with `error`.
fn refused(word: u32, error: MfcCommandError) -> InvalidMfcCommand {
    InvalidMfcCommand {
        word,
        params: MfcParameters {
            lsa: 0x400,
            eah: 0,
            eal: 0,
            size: 128,
            tag: 1,
        },
        error,
    }
}

/// An exception event's cause and its MFC_DAR word.
type Cause = (u32, u64);

/// The `spu_list_bad_size`, `spu_ea_bound` and `spu_rsx_label_atomic`
/// console captures read the three causes, and the last two read MFC_DAR.
/// No capture reads the event of a data-storage refusal of a get or a put,
/// so those stay with the host.
#[test]
fn each_captured_refusal_names_its_cause_and_an_uncaptured_one_names_none() {
    const LINE: u64 = 0x6030_0400;
    let storage = MfcCommandError::DataStorage { ea: LINE };
    let atomic = Some((event::EXCEPTION_MFC_STORAGE, LINE));
    // (command, refusal, cause and MFC_DAR). Sorted by cause, uncaptured last.
    let rows: [(u32, MfcCommandError, Option<Cause>); 9] = [
        (
            MFC_PUT,
            MfcCommandError::SizeUnaligned(3),
            Some((event::EXCEPTION_DMA_ALIGNMENT, 0)),
        ),
        (
            MFC_GET,
            MfcCommandError::DataSegment { ea: 0x2000_0000 },
            Some((event::EXCEPTION_MFC_SEGMENT, 0x2000_0000)),
        ),
        (
            MFC_PUT,
            MfcCommandError::ListElementCrosses4Gb {
                ea: 0x1_0000_0000,
                size: 16,
            },
            Some((event::EXCEPTION_MFC_SEGMENT, 0x1_0000_0000)),
        ),
        (MFC_GETLLAR, storage, atomic),
        (MFC_PUTLLC, storage, atomic),
        (MFC_PUTLLUC, storage, atomic),
        (MFC_PUT, storage, None),
        (MFC_GET, storage, None),
        (MFC_PUT, MfcCommandError::IllegalOpcode(0x7F), None),
    ];
    for (word, error, want) in rows {
        assert_eq!(
            group_exception_cause(refused(word, error)),
            want,
            "command 0x{word:x}: {error:?}"
        );
    }
}
