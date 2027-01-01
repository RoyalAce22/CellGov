//! Reads the text that a program gives to `sys_tty_write` while a real kernel
//! runs.
//!
//! The kernel reads neither the text nor the channel, so the text is only in
//! the program's buffer. The reads here change nothing: they leave the R and C
//! bits of the page table entries and the counts of the memory as they are.

use std::borrow::Cow;

use cellgov_exec::{MfcAccess, MfcSlbEntry, MfcTranslationRegisters};
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_ppu::supervisor::SupervisorState;
use cellgov_ppu::translate_mfc_address;
use cellgov_ps3_abi::hw::ppu_mmu::SEGMENT_LOG2;
use cellgov_ps3_abi::hw::spu_slb::MFC_SLB_ENTRIES;

use crate::GuestProcess;

/// The most bytes that one call gives. CellGov chose the size.
pub(super) const TEXT_LIMIT: u64 = 0x1_0000;

/// The firmware whose kernel has the layout of [`process_of_thread`].
const LAYOUT_FIRMWARE: &str = "4.93";

/// The text of one call.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct ProgramText {
    pub(super) channel: u32,
    pub(super) process: GuestProcess,
    /// The address of the buffer.
    pub(super) buffer: u64,
    /// The length that the kernel takes from the call.
    pub(super) length: u32,
    /// The bytes up to the first page whose part of the text the program cannot
    /// read in full, and at most [`TEXT_LIMIT`].
    pub(super) bytes: Vec<u8>,
}

/// The text of the `sys_tty_write` that a program just made with `arguments`
/// in r3 to r5 and the supervisor registers `sup`.
///
/// The kernel of `firmware` has not run since the call.
///
/// Facts: `topic:lv2.tty.write`.
pub(super) fn program_text(
    firmware: &str,
    arguments: [u64; 3],
    sup: &SupervisorState,
    memory: &GuestMemory,
) -> ProgramText {
    let [channel, buffer, length] = arguments;
    // The kernel takes the low word of r5.
    let length = length as u32;
    memory.with_reads_unlogged(|memory| {
        let view = |problem_state| View {
            sup,
            memory,
            problem_state,
        };
        ProgramText {
            channel: u32::try_from(channel).unwrap_or(u32::MAX),
            process: process_of_thread(firmware, sup.sprg[0], &view(false))
                .map_or(GuestProcess::Unknown, GuestProcess::Id),
            buffer,
            length,
            bytes: view(true).read_up_to(buffer, u64::from(length).min(TEXT_LIMIT)),
        }
    })
}

/// The id of the process whose thread runs on the hardware thread with the
/// kernel's `record`, or `None` if the kernel's data does not give it.
///
/// `sys_process_getpid` returns the same id to the thread.
///
/// Facts: `topic:lv2.process.current`.
fn process_of_thread(firmware: &str, record: u64, kernel: &View<'_>) -> Option<u32> {
    const RUNS_A_THREAD: u16 = 3;
    if firmware != LAYOUT_FIRMWARE {
        return None;
    }
    let pointer = |ea| kernel.read(ea).map(u64::from_be_bytes).filter(|&p| p != 0);
    let state = kernel.read(record.checked_add(192)?)?;
    if u16::from_be_bytes(state) != RUNS_A_THREAD {
        return None;
    }
    let thread = pointer(pointer(record.checked_add(104)?)?)?;
    let process = pointer(thread.checked_add(128)?)?;
    kernel
        .read(process.checked_add(40)?)
        .map(u32::from_be_bytes)
}

/// The storage that a thread reaches with address translation on.
struct View<'a> {
    sup: &'a SupervisorState,
    memory: &'a GuestMemory,
    problem_state: bool,
}

impl View<'_> {
    /// The `N` bytes at `ea`, or `None` if the thread cannot read them all.
    fn read<const N: usize>(&self, ea: u64) -> Option<[u8; N]> {
        self.read_up_to(ea, N as u64).try_into().ok()
    }

    /// The `length` bytes at `ea`, up to the first page that the thread cannot
    /// read.
    fn read_up_to(&self, ea: u64, length: u64) -> Vec<u8> {
        let end = ea.saturating_add(length);
        let mut bytes = Vec::new();
        let mut at = ea;
        while at < end {
            let Some(part) = self.part_in_page(at, end - at) else {
                break;
            };
            at += part.len() as u64;
            bytes.extend_from_slice(&part);
        }
        bytes
    }

    /// The bytes at `ea` that lie in its page, at most `length`, or `None` if
    /// the thread cannot read them.
    fn part_in_page(&self, ea: u64, length: u64) -> Option<Cow<'_, [u8]>> {
        let segment = |esid: u64| esid >> SEGMENT_LOG2;
        let mut held = self.sup.slb.iter();
        let entry = held.find(|e| e.valid() && segment(e.esid_v) == segment(ea))?;
        let mut slb = [MfcSlbEntry::default(); MFC_SLB_ENTRIES];
        slb[0] = MfcSlbEntry {
            esid: entry.esid_v,
            vsid: entry.vsid_flags,
        };
        let registers = MfcTranslationRegisters {
            slb,
            sdr: self.sup.partition.sdr1()?,
            page_sizes: self.sup.partition.lb(),
            problem_state: self.problem_state,
        };
        // The search of the MFC is that of the PPE, and it returns the R and C
        // writes for its caller to make. This caller drops them.
        let page = translate_mfc_address(&registers, self.memory, ea, MfcAccess::Get).ok()?;
        let offset = ea - page.ea;
        let real = GuestAddr::new(page.ra + offset);
        let range = ByteRange::new(real, length.min(page.len - offset))?;
        self.memory.read(range)
    }
}
