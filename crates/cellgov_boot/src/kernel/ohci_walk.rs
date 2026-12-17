//! The reader of a companion controller's periodic schedule: the 32
//! interrupt lists of the HCCA and the EDs that they reach.
//!
//! A running controller reads one interrupt list each frame, and the low 5
//! bits of the frame number select it. So over 32 frames it reads each
//! list. The reader walks each of them, and the isochronous list that each
//! one leads into. The reader does not walk the Control or Bulk list.
//!
//! [OHCI p:61 s:5.2.7.2] HC processes one interrupt ED list each frame, and the low five bits of the frame number select one of the 32 lists in the HCCA.
//! [OHCI p:36 s:4.5] The isochronous list is linked to the end of each interrupt list.

use std::collections::BTreeSet;

use cellgov_mem::{DmaView, RegisterWord};
use cellgov_ps3_abi::hw::ohci::{
    ED_CONTROL, ED_HEAD_P, ED_HEAD_P_H, ED_K, ED_NEXT_ED, ED_POINTER, ED_TAIL_P,
    HCCA_INTERRUPT_ENTRY_BYTES, HCCA_INTERRUPT_LISTS, HCCA_INTERRUPT_TABLE, HC_HCCA_BASE,
};

#[cfg(test)]
#[path = "tests/ohci_walk_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/ohci_walk_byte_order_tests.rs"]
mod byte_order_tests;

/// The most distinct EDs that the walk reads: twice the 63 EDs of the
/// kernel's interrupt tree, rounded up to a power of two
/// [OFW-4.93 lv2_kernel a:0x800000000024EB24-0x800000000024EB4C].
pub(super) const ED_WALK_LIMIT: usize = 128;

/// The guest memory that a companion controller reads by DMA: the view of
/// the memory and the bus id and device id of the controller's device.
#[derive(Clone, Copy)]
pub(super) struct CompanionMemory<'a> {
    pub(super) dma: DmaView<'a>,
    pub(super) bus: u64,
    pub(super) device: u64,
}

/// Why the reader refuses a walk of the periodic schedule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum WalkRefusal {
    /// A bit of 31:8 of HcHCCA is not known.
    UnknownHcca,
    /// No DMA window of the device holds the word at `bus_address`.
    OutsideWindows { bus_address: u64 },
    /// A DMA window maps the word at `bus_address` to `real`, but no
    /// `ReadWrite` region holds all 4 bytes there.
    Unbacked { bus_address: u64, real: u64 },
    /// A DMA window maps the word at `bus_address` to `real`, and a device
    /// owns a byte of it.
    Owned { bus_address: u64, real: u64 },
    /// The ED at `ed` can retire a TD.
    ActiveEd { ed: u32 },
    /// One path of the schedule reaches the ED at `ed` a second time.
    Cycle { ed: u32 },
    /// The schedule holds more than [`ED_WALK_LIMIT`] EDs.
    TooManyEds,
}

/// Walks the periodic schedule of the HCCA at `hcca`, and returns the real
/// address of each word that the walk read.
///
/// The walk reads each entry of the interrupt table. From each entry it
/// follows NextED until it meets a NextED of 0 or an ED that an earlier
/// path proved idle. Each pointer ignores its low 4 bits, because an ED is
/// 16 bytes and aligned to 16 bytes [OHCI p:16 s:4.2]. The walk reads all 4 words of each ED that it reaches.
///
/// # Errors
///
/// Returns the [`WalkRefusal`] of the first of these that the walk meets:
/// - a bit of 31:8 of `hcca` is not known;
/// - a word is outside the device's DMA windows;
/// - a word that a window maps has no `ReadWrite` backing;
/// - a device owns a byte of a word that a window maps;
/// - an ED is not idle ([`idle_ed`]);
/// - one path reaches an ED a second time;
/// - the walk reaches more than [`ED_WALK_LIMIT`] EDs.
pub(super) fn walk_periodic(
    hcca: RegisterWord,
    memory: CompanionMemory<'_>,
) -> Result<BTreeSet<u64>, WalkRefusal> {
    if hcca.known & HC_HCCA_BASE != HC_HCCA_BASE {
        return Err(WalkRefusal::UnknownHcca);
    }
    let table = u64::from(hcca.value & HC_HCCA_BASE) + HCCA_INTERRUPT_TABLE;
    let mut read = BTreeSet::new();
    let mut idle: BTreeSet<u32> = BTreeSet::new();
    for entry in 0..HCCA_INTERRUPT_LISTS {
        let head = word(
            memory,
            table + entry * HCCA_INTERRUPT_ENTRY_BYTES,
            &mut read,
        )?;
        let mut path: Vec<u32> = Vec::new();
        let mut at = head & ED_POINTER;
        while at != 0 && !idle.contains(&at) {
            if path.contains(&at) {
                return Err(WalkRefusal::Cycle { ed: at });
            }
            if idle.len() + path.len() == ED_WALK_LIMIT {
                return Err(WalkRefusal::TooManyEds);
            }
            path.push(at);
            at = idle_ed(at, memory, &mut read)? & ED_POINTER;
        }
        idle.extend(path);
    }
    Ok(read)
}

/// The big-endian word at `bus_address`. The real address of the word goes
/// into `read`.
///
/// The reader assumes that the controller reads descriptors big-endian.
/// The kernel's schedule is valid only in that byte order:
/// - The kernel stores each pointer of the schedule with a plain `stw` and
///   swaps no byte. Examples are HcHCCA [OFW-4.93 lv2_kernel a:0x800000000024EAE0],
///   the interrupt table [OFW-4.93 lv2_kernel a:0x800000000024EB38] and NextED
///   [OFW-4.93 lv2_kernel a:0x800000000024EAFC].
/// - The kernel sets the control word of each ED to 0x00004000
///   [OFW-4.93 lv2_kernel a:0x800000000024EB44]. It stores that word with
///   `stw` [OFW-4.93 lv2_kernel a:0x800000000024EB4C].
/// - Read big-endian, 0x00004000 is the sKip bit. Read little-endian, it is
///   a MaximumPacketSize of 0x40 with sKip clear.
///
/// The byte order is a mode of the controller. Linux runs these controllers
/// with little-endian descriptors: `config PPC_PS3` in
/// `arch/powerpc/platforms/ps3/Kconfig` selects `USB_OHCI_LITTLE_ENDIAN`
/// and leaves `USB_OHCI_BIG_ENDIAN_DESC` unselected. No source gives the
/// setting of the mode for the kernel's partition.
///
/// [OHCI p:16 s:4.2.1] Dword 0 of an ED holds MPS in bits 26:16 and K in bit 14.
///
/// # Errors
///
/// Returns one of these:
/// - [`WalkRefusal::OutsideWindows`] when no DMA window of the device
///   holds the word;
/// - [`WalkRefusal::Unbacked`] when a window maps the word, but no
///   `ReadWrite` region holds it;
/// - [`WalkRefusal::Owned`] when a device owns a byte of the word. That
///   device writes the byte with no write that expires the walk, so the
///   word does not stay as the walk read it.
///
/// [OHCI p:35 s:4.4.2.2] At each frame the controller writes HccaFrameNumber before it reads an ED.
fn word(
    memory: CompanionMemory<'_>,
    bus_address: u64,
    read: &mut BTreeSet<u64>,
) -> Result<u32, WalkRefusal> {
    let dma = memory.dma;
    let real = dma
        .real_address(memory.bus, memory.device, bus_address)
        .ok_or(WalkRefusal::OutsideWindows { bus_address })?;
    if dma.owned(real, 4) {
        return Err(WalkRefusal::Owned { bus_address, real });
    }
    let value = dma
        .read_be_u32(memory.bus, memory.device, bus_address)
        .ok_or(WalkRefusal::Unbacked { bus_address, real })?;
    read.insert(real);
    Ok(value)
}

/// The NextED word of the idle ED at `at`.
///
/// An ED is idle when one of these holds:
/// - its sKip bit or its Halted bit is set;
/// - its HeadP equals its TailP.
///
/// The controller then goes to the next ED and retires no TD. The reader
/// assumes that it also writes nothing back to the ED.
///
/// # Errors
///
/// Returns one of these:
/// - [`WalkRefusal::OutsideWindows`], [`WalkRefusal::Unbacked`] or
///   [`WalkRefusal::Owned`] when the reader refuses a word of the ED
///   ([`word`]);
/// - [`WalkRefusal::ActiveEd`] when the ED is not idle.
///
/// [OHCI p:18 s:4.2.3] When sKip or Halted is set, HC advances to the next ED. Otherwise it compares HeadP to TailP, and a difference names a TD to process.
/// [OHCI p:37 s:4.6] When HeadP and TailP are the same, the TD queue holds no TD that HC processes.
fn idle_ed(
    at: u32,
    memory: CompanionMemory<'_>,
    read: &mut BTreeSet<u64>,
) -> Result<u32, WalkRefusal> {
    let base = u64::from(at);
    let control = word(memory, base + ED_CONTROL, read)?;
    let tail = word(memory, base + ED_TAIL_P, read)?;
    let head = word(memory, base + ED_HEAD_P, read)?;
    let next = word(memory, base + ED_NEXT_ED, read)?;
    let idle =
        control & ED_K != 0 || head & ED_HEAD_P_H != 0 || head & ED_POINTER == tail & ED_POINTER;
    if idle {
        Ok(next)
    } else {
        Err(WalkRefusal::ActiveEd { ed: at })
    }
}
