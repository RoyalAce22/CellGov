//! The cause and MFC_DAR word of the exception event per refusal.

use cellgov_dma::{InvalidMfcCommand, MfcCommandError, MfcParameters};
use cellgov_event::UnitId;
use cellgov_ps3_abi::hw::spu::{
    MFC_GET, MFC_GETF, MFC_GETLLAR, MFC_PUT, MFC_PUTB, MFC_PUTLLC, MFC_PUTLLUC, MFC_PUTQLLUC,
};
use cellgov_ps3_abi::lv2::spu::event;

use super::{group_exception_cause, WindowSlot};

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

/// The `spu_list_bad_size`, `spu_ea_bound`, `spu_rsx_label_atomic`,
/// `spu_rsx_label_putqlluc` and `spu_mfc_storage_exception` console
/// captures read the three causes, and the last four read MFC_DAR. No
/// capture reads the event of a data-storage refusal of a get from main
/// storage, of a put into the thread window, of an access to a held
/// window slot, or of a putqlluc on a cacheable line, so those stay with
/// the host. A put that main storage refuses stays with the host too: in
/// CellGov only a page the console maps read-write or not at all refuses
/// it.
#[test]
fn each_captured_refusal_names_its_cause_and_an_uncaptured_one_names_none() {
    const LINE: u64 = 0x6030_0400;
    const HELD: WindowSlot = WindowSlot::Held(UnitId::new(2));
    const INHIBITED: bool = true;
    const CACHED: bool = false;
    let storage = MfcCommandError::DataStorage { ea: LINE };
    let stored = Some((event::EXCEPTION_MFC_STORAGE, LINE));
    let outside = WindowSlot::Outside;
    // (command, refusal, the address's window slot, whether its line is
    // caching-inhibited, cause and MFC_DAR). Sorted by cause, uncaptured
    // last.
    let rows: [(u32, MfcCommandError, WindowSlot, bool, Option<Cause>); 17] = [
        (
            MFC_PUT,
            MfcCommandError::SizeUnaligned(3),
            outside,
            CACHED,
            Some((event::EXCEPTION_DMA_ALIGNMENT, 0)),
        ),
        (
            MFC_GET,
            MfcCommandError::DataSegment { ea: 0x2000_0000 },
            outside,
            CACHED,
            Some((event::EXCEPTION_MFC_SEGMENT, 0x2000_0000)),
        ),
        (
            MFC_PUT,
            MfcCommandError::ListElementCrosses4Gb {
                ea: 0x1_0000_0000,
                size: 16,
            },
            outside,
            CACHED,
            Some((event::EXCEPTION_MFC_SEGMENT, 0x1_0000_0000)),
        ),
        (MFC_GETLLAR, storage, outside, INHIBITED, stored),
        (MFC_PUTLLC, storage, outside, INHIBITED, stored),
        (MFC_PUTLLUC, storage, outside, INHIBITED, stored),
        (MFC_PUTQLLUC, storage, outside, INHIBITED, stored),
        (MFC_GET, storage, WindowSlot::Empty, CACHED, stored),
        (MFC_GET, storage, outside, CACHED, None),
        (MFC_GET, storage, HELD, CACHED, None),
        (MFC_PUT, storage, outside, INHIBITED, None),
        (MFC_PUT, storage, WindowSlot::Empty, CACHED, None),
        (MFC_PUT, storage, HELD, CACHED, None),
        (MFC_PUTB, storage, outside, CACHED, None),
        (MFC_PUTQLLUC, storage, outside, CACHED, None),
        (MFC_GETF, storage, WindowSlot::Empty, CACHED, None),
        (
            MFC_PUT,
            MfcCommandError::IllegalOpcode(0x7F),
            outside,
            CACHED,
            None,
        ),
    ];
    for (word, error, slot, line_inhibited, want) in rows {
        assert_eq!(
            group_exception_cause(
                refused(word, error),
                |ea| {
                    assert_eq!(ea, LINE, "the slot of the refused address");
                    slot
                },
                |ea| {
                    assert_eq!(ea, LINE, "the line of the refused address");
                    line_inhibited
                }
            ),
            want,
            "command 0x{word:x} in {slot:?}, inhibited {line_inhibited}: {error:?}"
        );
    }
}
