//! A get, a put and a list element of size 0, and an sdcrz of less than one
//! block, at an address that has no page, as the `spu_mfc_empty_transfers`
//! capture shows them, run through the runtime.
//!
//! The console completes each of them with no exception. It refuses 16
//! bytes, or one block, at the same addresses.

use cellgov_core::Runtime;
use cellgov_dma::MfcCommandError;
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory, PageSize, Region};
use cellgov_ps3_abi::hw::spu::{
    MFC_CMD, MFC_EAH, MFC_EAL, MFC_GET, MFC_GETL, MFC_LSA, MFC_PUT, MFC_PUTL, MFC_RD_TAG_STAT,
    MFC_SDCRZ, MFC_SIZE, MFC_TAG_ID, MFC_TAG_UPDATE_ALL, MFC_WR_TAG_MASK, MFC_WR_TAG_UPDATE,
};
use cellgov_ps3_abi::lv2::spu::event;
use cellgov_time::Budget;

use crate::asm::{rdch, stop, wrch};
use crate::support::{loaded_spu, spu, words};

const PROBE: &str = "spu_mfc_empty_transfers";

/// The words of the capture's header.
const HEADER: usize = 8;

/// The words of one case of the capture.
const RECORD: usize = 16;

/// The report marker of a command that completed.
const EXIT_DONE: u32 = 0x600D;

/// The probe fills word `i` of its buffer with this plus `i`.
const BUFFER_FILL: u32 = 0x5A00_0000;

/// The probe fills word `i` of its local-store data with this plus `i`.
const DATA_FILL: u32 = 0xA5A5_0000;

/// The words of the buffer and of the local-store data.
const WORDS: u32 = 32;

const DATA: u32 = 0x400;

const LIST: u32 = 0x800;

const TAG: u32 = 1;

/// The page that the probe does not map.
const UNMAPPED: u64 = 0x10F0_0000;

/// The address past the effective-address limit.
const PAST_LIMIT: u64 = 0x0000_0400_0001_0000;

#[derive(Debug, Clone, Copy)]
enum Form {
    Single,
    OneElement,
    /// 16 bytes at the buffer, the size at the address, and 16 bytes at the
    /// buffer plus 16.
    ThreeElements,
    NoElements,
}

#[derive(Debug, PartialEq, Eq)]
struct Outcome {
    /// The exception of the command. `None` when the command completed.
    error: Option<MfcCommandError>,
    /// Words 0 and 4 of the local-store data.
    data: [u32; 2],
    /// Bit q is set when a word of quadword q of the buffer changed.
    changed: u32,
}

/// Case `k` as the console ran it.
fn console(capture: &[u32], k: usize, ea: u64, control: u32) -> Outcome {
    let case = &capture[HEADER + RECORD * k..][..RECORD];
    let dar = u64::from(case[3]) << 32 | u64::from(case[4]);
    assert_eq!(
        u64::from(case[12]) << 32 | u64::from(case[13]),
        ea,
        "case {k}: the address"
    );
    assert_eq!(case[14], control, "case {k}: the control word");
    let (error, data) = if case[0] == 0 {
        assert_eq!(case[8], 0, "case {k}: the SPU stopped at the command");
        let error = match case[2] {
            event::EXCEPTION_MFC_SEGMENT => MfcCommandError::DataSegment { ea: dar },
            event::EXCEPTION_MFC_STORAGE => MfcCommandError::DataStorage { ea: dar },
            cause => panic!("case {k}: cause {cause:#x}"),
        };
        // The SPU reports no data after an exception.
        (Some(error), [DATA_FILL, DATA_FILL + 4])
    } else {
        assert_eq!(case[8], EXIT_DONE, "case {k}: the command completed");
        assert_eq!(case[9], control, "case {k}: the SPU's control word");
        (None, [case[10], case[11]])
    };
    Outcome {
        error,
        data,
        changed: case[15],
    }
}

/// Runs the command of a case. Memory holds the 64 KiB page of the buffer
/// at `base`, and nothing at `ea`.
fn run(base: u32, ea: u64, form: Form, command: u32, size: u32) -> Outcome {
    let page = u64::from(base) & !0xFFFF;
    let mut memory = GuestMemory::from_regions(vec![Region::new(
        page,
        0x1_0000,
        "buffer",
        PageSize::Page64K,
    )])
    .expect("one region");
    let word_at =
        |i: u32| ByteRange::new(GuestAddr::new(u64::from(base + 4 * i)), 4).expect("in range");
    for i in 0..WORDS {
        memory
            .apply_commit(word_at(i), &(BUFFER_FILL + i).to_be_bytes())
            .expect("the page is writable");
    }
    let eal = ea as u32;
    let (low, bytes, elements) = match form {
        Form::Single => (eal, size, vec![]),
        Form::OneElement => (LIST, 8, vec![size, eal]),
        Form::ThreeElements => (LIST, 24, vec![16, base, size, eal, 16, base + 16]),
        Form::NoElements => (LIST, 0, vec![]),
    };
    let program = [
        wrch(MFC_LSA, 10),
        wrch(MFC_EAH, 11),
        wrch(MFC_EAL, 12),
        wrch(MFC_SIZE, 13),
        wrch(MFC_TAG_ID, 14),
        wrch(MFC_CMD, 15),
        wrch(MFC_WR_TAG_MASK, 16),
        wrch(MFC_WR_TAG_UPDATE, 17),
        rdch(31, MFC_RD_TAG_STAT),
        stop(0),
    ];
    let regs = [
        (10, DATA),
        (11, (ea >> 32) as u32),
        (12, low),
        (13, bytes),
        (14, TAG),
        (15, command),
        (16, 1 << TAG),
        (17, MFC_TAG_UPDATE_ALL),
    ];
    let mut rt = Runtime::new(memory, Budget::new(200), 100);
    let unit = rt.register_unit_with(|id| {
        let mut spu = loaded_spu(id, &program, &regs);
        let ls = &mut spu.state_mut().ls;
        let data = (0..WORDS).map(|i| (DATA + 4 * i, DATA_FILL + i));
        for (at, word) in data.chain((LIST..).step_by(4).zip(elements)) {
            ls[at as usize..][..4].copy_from_slice(&word.to_be_bytes());
        }
        spu
    });
    while let Ok(mut step) = rt.step() {
        rt.commit_step(&mut step).expect("the step commits");
    }
    let error = rt
        .take_mfc_exception()
        .map(|exception| exception.command.error);
    let state = spu(&rt, unit).state();
    let completed = state.reg_word(31) == 1 << TAG;
    assert_eq!(completed, error.is_none(), "{form:?} {command:#x} {ea:#x}");
    let changed = (0..WORDS)
        .filter(|&i| {
            let bytes = rt.memory().read(word_at(i)).expect("the page is mapped");
            bytes[..] != (BUFFER_FILL + i).to_be_bytes()
        })
        .fold(0, |mask, i| mask | 1 << (i / 4));
    let word = |at: u32| {
        let bytes = state.ls[at as usize..][..4].try_into().expect("4 bytes");
        u32::from_be_bytes(bytes)
    };
    Outcome {
        error,
        data: [word(DATA), word(DATA + 16)],
        changed,
    }
}

#[test]
fn a_command_that_moves_no_byte_completes_at_an_address_with_no_page_as_on_the_console() {
    let capture = words(PROBE);
    // The form, the command, its size, its address, and whether the console
    // completes it.
    let rows = [
        (Form::Single, MFC_GET, 0, UNMAPPED, true),
        (Form::Single, MFC_GET, 0, PAST_LIMIT, true),
        (Form::Single, MFC_PUT, 0, UNMAPPED, true),
        (Form::Single, MFC_PUT, 0, PAST_LIMIT, true),
        (Form::OneElement, MFC_GETL, 0, UNMAPPED, true),
        (Form::OneElement, MFC_GETL, 0, PAST_LIMIT, true),
        (Form::OneElement, MFC_PUTL, 0, UNMAPPED, true),
        (Form::OneElement, MFC_PUTL, 0, PAST_LIMIT, true),
        (Form::ThreeElements, MFC_GETL, 0, UNMAPPED, true),
        (Form::ThreeElements, MFC_PUTL, 0, UNMAPPED, true),
        (Form::NoElements, MFC_GETL, 0, PAST_LIMIT, true),
        (Form::NoElements, MFC_PUTL, 0, PAST_LIMIT, true),
        (Form::Single, MFC_SDCRZ, 16, UNMAPPED, true),
        (Form::Single, MFC_SDCRZ, 127, UNMAPPED, true),
        (Form::Single, MFC_GET, 16, UNMAPPED, false),
        (Form::Single, MFC_PUT, 16, PAST_LIMIT, false),
        (Form::OneElement, MFC_GETL, 16, UNMAPPED, false),
        (Form::OneElement, MFC_PUTL, 16, PAST_LIMIT, false),
        (Form::Single, MFC_SDCRZ, 128, UNMAPPED, false),
    ];
    // CellGov does not run the last case, a get from the page after the
    // program's data.
    let cases = rows.len() + 1;
    assert_eq!(capture.len(), HEADER + RECORD * cases);
    assert_eq!(capture[..3], [0, 0, cases as u32], "every step ran");
    let (base, page_after_data) = (capture[3], u64::from(capture[4]));
    let get = 16 << 8 | MFC_GET;
    let read = console(&capture, rows.len(), page_after_data, get);
    assert_eq!(read.error, None);
    assert_ne!(read.data[0], DATA_FILL, "the get reads the page");
    for (k, (form, command, size, ea, completes)) in rows.into_iter().enumerate() {
        let control = (form as u32) << 16 | size << 8 | command;
        let console = console(&capture, k, ea, control);
        assert_eq!(console.error.is_none(), completes, "case {k}: {console:?}");
        assert_eq!(run(base, ea, form, command, size), console, "case {k}");
    }
}
