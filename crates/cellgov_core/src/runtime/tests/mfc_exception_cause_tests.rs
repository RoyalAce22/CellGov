//! The cause and MFC_DAR word of the exception event per refusal.

use cellgov_dma::{InvalidMfcCommand, MfcCommandError, MfcParameters};
use cellgov_event::UnitId;
use cellgov_ps3_abi::hw::spu::{
    MFC_GET, MFC_GETF, MFC_GETLLAR, MFC_PUT, MFC_PUTB, MFC_PUTF, MFC_PUTL, MFC_PUTLB, MFC_PUTLF,
    MFC_PUTLLC, MFC_PUTLLUC, MFC_PUTQLLUC, MFC_PUTR, MFC_PUTRB, MFC_PUTRF, MFC_PUTRL, MFC_PUTRLB,
    MFC_PUTRLF, MFC_SNDSIG, MFC_SNDSIGB, MFC_SNDSIGF,
};
use cellgov_ps3_abi::lv2::spu::event;

use super::{group_exception_cause, WindowSlot};

/// The command `word` refused with `error`, moving 128 bytes.
fn refused(word: u32, error: MfcCommandError) -> InvalidMfcCommand {
    refused_moving(word, error, 128)
}

/// The command `word` refused with `error`, with `size` in its size
/// parameter.
fn refused_moving(word: u32, error: MfcCommandError, size: u32) -> InvalidMfcCommand {
    InvalidMfcCommand {
        word,
        params: MfcParameters {
            lsa: 0x400,
            eah: 0,
            eal: 0,
            size,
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
/// the host. A put to caching-inhibited main storage stays with the host
/// too: in CellGov only a page the console maps read-write or not at all
/// refuses it.
#[test]
fn each_captured_refusal_names_its_cause_and_an_uncaptured_one_names_none() {
    const LINE: u64 = 0x6030_0400;
    const HELD: WindowSlot = WindowSlot::Held(UnitId::new(2));
    const INHIBITED: Page = Page::Inhibited;
    const CACHED: Page = Page::Cached;
    const READ_ONLY: Page = Page::ReadOnly;
    let storage = MfcCommandError::DataStorage { ea: LINE };
    let stored = Some((event::EXCEPTION_MFC_STORAGE, LINE));
    let outside = WindowSlot::Outside;
    // (command, refusal, the address's window slot, the kind of its page,
    // cause and MFC_DAR). Sorted by cause, uncaptured
    // last.
    let rows: [(u32, MfcCommandError, WindowSlot, Page, Option<Cause>); 20] = [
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
        (MFC_PUT, storage, outside, READ_ONLY, stored),
        (MFC_PUTR, storage, outside, READ_ONLY, stored),
        (MFC_GET, storage, outside, CACHED, None),
        (MFC_GET, storage, HELD, CACHED, None),
        (MFC_PUT, storage, outside, INHIBITED, None),
        (MFC_PUT, storage, WindowSlot::Empty, CACHED, None),
        (MFC_PUT, storage, HELD, CACHED, None),
        (MFC_PUTB, storage, outside, CACHED, None),
        (MFC_GET, storage, outside, READ_ONLY, None),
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
    for (word, error, slot, page, want) in rows {
        assert_eq!(
            group_exception_cause(
                refused(word, error),
                |ea| {
                    assert_eq!(ea, LINE, "the slot of the refused address");
                    slot
                },
                |ea| {
                    assert_eq!(ea, LINE, "the line of the refused address");
                    page == INHIBITED
                },
                |ea, len| {
                    assert_eq!((ea, len), (LINE, 128), "the refused range");
                    (page == READ_ONLY).then_some(ea)
                }
            ),
            want,
            "command 0x{word:x} in {slot:?} on a {page:?} page: {error:?}"
        );
    }
}

/// The `spu_mfc_put_forms_rodata` capture: every form of put, the signal
/// writes and the lock-line writes raise the storage cause on a
/// read-only page. MFC_DAR is the first byte that the page refuses,
/// which is the command's address when the page holds it
/// (`spu_mfc_put_crosses_rodata`).
#[test]
fn every_write_form_on_a_read_only_page_names_the_storage_cause_and_the_first_refused_byte() {
    const LINE: u64 = 0x6030_0400;
    // The bytes the page check covers: a lock-line command moves its whole
    // 128-byte line whatever its size parameter holds, and any other
    // command moves the bytes of its size parameter.
    const LINE_BYTES: u64 = 128;
    const MOVED: u32 = 0x40;
    const IGNORED_SIZE: u32 = 8;
    let storage = MfcCommandError::DataStorage { ea: LINE };
    // (command, the bytes the page check covers). Sorted by opcode.
    for (word, size, covered) in [
        (MFC_PUT, MOVED, u64::from(MOVED)),
        (MFC_PUTB, MOVED, u64::from(MOVED)),
        (MFC_PUTF, MOVED, u64::from(MOVED)),
        (MFC_PUTL, MOVED, u64::from(MOVED)),
        (MFC_PUTLB, MOVED, u64::from(MOVED)),
        (MFC_PUTLF, MOVED, u64::from(MOVED)),
        (MFC_PUTR, MOVED, u64::from(MOVED)),
        (MFC_PUTRB, MOVED, u64::from(MOVED)),
        (MFC_PUTRF, MOVED, u64::from(MOVED)),
        (MFC_PUTRL, MOVED, u64::from(MOVED)),
        (MFC_PUTRLB, MOVED, u64::from(MOVED)),
        (MFC_PUTRLF, MOVED, u64::from(MOVED)),
        (MFC_SNDSIG, 4, 4),
        (MFC_SNDSIGB, 4, 4),
        (MFC_SNDSIGF, 4, 4),
        (MFC_PUTLLC, IGNORED_SIZE, LINE_BYTES),
        (MFC_PUTLLUC, IGNORED_SIZE, LINE_BYTES),
        (MFC_PUTQLLUC, IGNORED_SIZE, LINE_BYTES),
    ] {
        // The first byte the page refuses is the DAR.
        for first in [LINE, LINE + 0x80] {
            assert_eq!(
                group_exception_cause(
                    refused_moving(word, storage, size),
                    |_| WindowSlot::Outside,
                    |_| false,
                    |ea, len| {
                        assert_eq!((ea, len), (LINE, covered), "the refused range");
                        Some(first)
                    }
                ),
                Some((event::EXCEPTION_MFC_STORAGE, first)),
                "command 0x{word:x}, first refused byte 0x{first:x}"
            );
        }
        assert_eq!(
            group_exception_cause(
                refused_moving(word, storage, size),
                |_| WindowSlot::Outside,
                |_| false,
                |_, _| None
            ),
            None,
            "command 0x{word:x} on a page that takes the write"
        );
    }
}

/// The kind of page that holds a refused address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    /// A cacheable page that takes writes.
    Cached,
    /// A caching-inhibited page.
    Inhibited,
    /// A read-only page of the program.
    ReadOnly,
}
