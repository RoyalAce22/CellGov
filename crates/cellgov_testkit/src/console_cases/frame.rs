//! The capture reader: a probe's committed frame as runs of record slots.

use super::table::SLOTS;

/// Bytes one run of one case takes in the frame.
pub const RUN_BYTES: usize = 64;

/// The frame's header bytes.
const HEADER_BYTES: usize = 16;

/// Word 0 of a frame whose cases all ran.
const DONE: u32 = 0x4341_5345;

/// Word 0 of a progress record.
const PROGRESS: u32 = 0x5052_4f47;

/// One run of one case as the console recorded it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Run {
    /// The record slots, in table order; a VR takes two, high half
    /// first, and an unused slot holds 0.
    pub slots: [u64; SLOTS],
    /// XER.
    pub xer: u64,
    /// CR.
    pub cr: u32,
    /// The FPSCR word of the `mffs` result.
    pub fpscr: u32,
}

/// What a probe's committed capture holds.
#[derive(Debug)]
pub enum Capture {
    /// Every case ran: each case's two runs.
    Done(Vec<[Run; 2]>),
    /// The run ended inside the case the progress record names.
    Ended {
        /// The index of that case.
        case: usize,
    },
}

/// The payload of the probe's frame, or `None` when the probe has no
/// capture under the reference profile.
fn payload(probe: &str) -> Option<Vec<u8>> {
    let path = cellgov_micro_suite::reference_capture!(probe, "cgov_frame.bin")?;
    let frame = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    assert_eq!(&frame[0..4], b"CGOV", "{probe}: frame magic");
    Some(frame[8..].to_vec())
}

fn word(p: &[u8], at: usize) -> u32 {
    u32::from_be_bytes(p[at..at + 4].try_into().expect("4 bytes"))
}

fn dword(p: &[u8], at: usize) -> u64 {
    u64::from_be_bytes(p[at..at + 8].try_into().expect("8 bytes"))
}

/// Reads the probe's committed capture, or `None` when the probe has no
/// capture under the reference profile.
///
/// # Panics
///
/// Panics if the frame cannot be read, or if its magic, size, case count
/// or status disagrees with a capture of `cases` cases.
pub fn capture(probe: &str, cases: usize) -> Option<Capture> {
    let p = payload(probe)?;
    assert_eq!(
        p.len(),
        HEADER_BYTES + 2 * RUN_BYTES * cases,
        "{probe}: payload size"
    );
    assert_eq!(word(&p, 4) as usize, cases, "{probe}: case count");
    match word(&p, 0) {
        DONE => {}
        PROGRESS => {
            return Some(Capture::Ended {
                case: word(&p, 8) as usize,
            })
        }
        other => panic!("{probe}: frame status {other:#010x}"),
    }
    let runs = (0..cases)
        .map(|c| {
            [0, 1].map(|run| {
                let at = HEADER_BYTES + (2 * c + run) * RUN_BYTES;
                Run {
                    slots: [0, 1, 2, 3].map(|s| dword(&p, at + 8 * s)),
                    xer: dword(&p, at + 32),
                    cr: word(&p, at + 40),
                    fpscr: dword(&p, at + 48) as u32,
                }
            })
        })
        .collect();
    Some(Capture::Done(runs))
}
