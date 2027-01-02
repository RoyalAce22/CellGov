//! The MFC commands that a physical SPU of a kernel run issues itself.
//!
//! A step of the SPU asks [`SpuMfcView`] for the real address of the main
//! storage of each command. The commit of the step then puts the command in
//! the runtime's queue of MFC transfers.
//!
//! CellGov does not run some commands. The runtime keeps the first command
//! that it does not run, and refuses every later step. A queued command
//! stops the run in the same way in these cases:
//! - lv1 takes the SPU back ([`SpuMfcStop::TakenBack`]);
//! - a hypercall writes bytes that no source gives over the main storage
//!   that the command reads ([`SpuMfcStop::UnsourcedMainStorage`]).
//!
//! The translation of a command sets the R bit of its page table entry, and
//! the C bit for a put. CellGov chose to charge no guest time for that
//! write, and no source gives it.

use cellgov_diag::{Gap, System};
use cellgov_dma::{range_fault, DmaDirection, DmaQueue, DmaRequest};
use cellgov_event::UnitId;
use cellgov_exec::{AreaMainStorage, AreaMfc, MfcAccess, MfcRefusal, RefusedMfcCommand};
use cellgov_mem::{ByteRange, GuestAddr, UnsourcedOrigin};
use cellgov_ps3_abi::hw::spu::MFC_BUS_REQUEST_BYTES;

use super::spu_slb::SpuStorageView;
use super::{Runtime, StepError};

/// The stop of a run at the MFC of a physical SPU.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the MFC of physical SPU {spu}: {stop}")]
pub struct RefusedSpuMfc {
    /// The physical SPU, by the index that `enable_logical_spe` takes.
    pub spu: u64,
    /// Why the run stops.
    #[source]
    pub stop: SpuMfcStop,
}

/// Why a run stops at the MFC of a physical SPU.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SpuMfcStop {
    /// The SPU issued a command that CellGov does not run. The command had
    /// no effect.
    #[error("{command}, at the local store address 0x{pc:05x}")]
    Command {
        /// The local store address of the write to `MFC_Cmd`, or to
        /// `MFC_WrListStallAck` for a list that it starts again.
        pc: u64,
        /// The command, and why CellGov does not run it.
        #[source]
        command: RefusedMfcCommand,
    },
    /// lv1 took the SPU back while its MFC held a command. The reset of lv1
    /// purges the queues, and no source says which transfers land first.
    ///
    /// Facts: `hw.spu.area_reset.take_back`, `hw.spu.area_reset.mfc_purge`.
    #[error("lv1 took the SPU back while the MFC held a command")]
    TakenBack,
    /// A hypercall wrote bytes that no source gives over the source of a
    /// queued command. The run stops at that write, whatever the completion
    /// time of the command. A command that was due before the call stops the
    /// run too, although the console moves the old bytes for it.
    #[error("a queued command reads the unknown value at real 0x{real:016x}")]
    UnsourcedMainStorage {
        /// The real address of the first byte that the hypercall wrote there.
        real: u64,
        /// The write that left the bytes.
        origin: UnsourcedOrigin,
    },
}

impl SpuMfcStop {
    /// The part of the MFC that CellGov does not model.
    pub const fn gap(&self) -> Gap {
        match self {
            Self::Command { command, .. } => command.refusal.gap(),
            Self::TakenBack => Gap::not_modelled(System::Spu, "a queued MFC command")
                .when("lv1 takes the SPU back"),
            Self::UnsourcedMainStorage { .. } => Gap::not_modelled(
                System::Spu,
                "the value of a byte that a queued command reads",
            ),
        }
    }
}

impl SpuStorageView<'_> {
    /// The main storage that a command of the MFC of `spu` reaches with
    /// `access` at the `len` bytes from the effective address `ea`. The
    /// result has one entry for each page that the bytes reach, in the order
    /// of their addresses.
    ///
    /// [CBE-Handbook p:285 s:9.8.3.1] A 16 KB DMA transfer can cross a page boundary, and the DMA controller unrolls each transfer into transfers of one cache line.
    ///
    /// # Errors
    ///
    /// Returns the refusal of the first page that has one:
    ///
    /// - [`MfcRefusal::Translation`] when an address gets no page;
    /// - [`MfcRefusal::Unmodelled`] when CellGov does not move the bytes, or
    ///   when they run past the last effective address.
    ///
    /// The command then moves no byte, also in front of that page. On the
    /// console, a put lands the bytes in front of a read-only page
    /// (`spu_mfc_put_crosses_rodata`, `spu_mfc_put_partial_rodata`).
    ///
    /// Facts: `hw.mfc.translation.put_into_read_only_page_dar`.
    pub(super) fn main_storage_pages(
        &self,
        spu: u64,
        ea: u64,
        len: u64,
        access: MfcAccess,
    ) -> Result<Vec<AreaMainStorage>, MfcRefusal> {
        let mut pages = Vec::new();
        let mut at = 0;
        while at < len {
            let what = "its main storage runs past the last effective address";
            let ea = ea.checked_add(at).ok_or(MfcRefusal::Unmodelled(what))?;
            let page = self.main_storage_in_page(spu, ea, len - at, access)?;
            at += page.range.length();
            pages.push(page);
        }
        Ok(pages)
    }

    /// The main storage at the `len` bytes from `ea`, up to the end of the
    /// page of `ea`.
    fn main_storage_in_page(
        &self,
        spu: u64,
        ea: u64,
        len: u64,
        access: MfcAccess,
    ) -> Result<AreaMainStorage, MfcRefusal> {
        let page = self
            .translate(spu, ea, access)
            .map_err(MfcRefusal::Translation)?;
        let offset = ea - page.ea;
        // An empty rest of the page would keep the walk over the pages at
        // one address.
        debug_assert!(offset < page.len, "the translator's page holds {ea:#x}");
        let len = len.min(page.len - offset);
        let real = page.ra + offset;
        // [CBEA p:38 s:3.2] The effective address of a command can name the local store of an SPU.
        // The windows of an area show 0 for a byte or a bit that no source
        // gives, so a transfer from one would land made-up bytes.
        if self.areas.at(real).is_some() {
            let what = "its main storage is in the area of an SPU";
            return Err(MfcRefusal::Unmodelled(what));
        }
        let write = access == MfcAccess::Put;
        let range = ByteRange::new(GuestAddr::new(real), len)
            .filter(|&range| range_fault(self.memory, range, write).is_none())
            .filter(|_| self.memory.owned_in(real, len).is_none())
            .ok_or(MfcRefusal::Unmodelled(
                "the memory does not give the bytes at its real address",
            ))?;
        Ok(AreaMainStorage {
            range,
            caching_inhibited: page.caching_inhibited,
            entry_writes: page.entry_writes,
        })
    }
}

/// The MFC of one physical SPU, for a step of its unit.
pub(super) struct SpuMfcView<'a> {
    storage: SpuStorageView<'a>,
    queue: &'a DmaQueue,
    spu: u64,
}

impl<'a> SpuMfcView<'a> {
    /// The view for `unit`, or `None` for a unit behind no area.
    pub(super) fn of(
        storage: SpuStorageView<'a>,
        queue: &'a DmaQueue,
        unit: UnitId,
    ) -> Option<Self> {
        Some(Self {
            storage,
            queue,
            spu: storage.areas.spu_of(unit)?,
        })
    }
}

impl core::fmt::Debug for SpuMfcView<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let mut out = f.debug_struct("SpuMfcView");
        out.field("spu", &self.spu).finish_non_exhaustive()
    }
}

impl AreaMfc for SpuMfcView<'_> {
    fn queues_run(&self) -> bool {
        let area = self.storage.areas.0.get(&self.spu);
        area.is_some_and(|area| area.mfc.queues_run())
    }

    fn main_storage_pages(
        &self,
        ea: u64,
        len: u64,
        access: MfcAccess,
    ) -> Result<Vec<AreaMainStorage>, MfcRefusal> {
        self.storage.main_storage_pages(self.spu, ea, len, access)
    }

    fn queued_byte(&self, put: &DmaRequest, lsa: u32) -> Result<(), MfcRefusal> {
        queued_byte(self.queue, put, lsa)
    }
}

/// See [`AreaMfc::queued_byte`]. The get can be in either queue of the MFC
/// that issues `put`.
pub(super) fn queued_byte(queue: &DmaQueue, put: &DmaRequest, lsa: u32) -> Result<(), MfcRefusal> {
    let at = GuestAddr::new(u64::from(lsa));
    let mut gets = queue
        .pending()
        .map(|(get, _)| get)
        .filter(|get| get.issuer() == put.issuer() && get.direction() == DmaDirection::Get)
        .filter(|get| get.destination().contains_addr(at))
        .peekable();
    if gets.peek().is_none() {
        return Err(MfcRefusal::UnwrittenLocalStore(lsa));
    }
    // The model completes a put of one bus request after each earlier
    // transfer. The first requests of a longer put can come before the
    // end of a get, unless a fence or a barrier holds them.
    // [CBEA p:53 s:7.1.1] Data transfer commands can execute in any order unless noted.
    let one_request = put.length() <= MFC_BUS_REQUEST_BYTES;
    let floor = queue.ordering_floor(put);
    if one_request || gets.any(|get| get.completion_time() <= floor) {
        return Ok(());
    }
    let what = "it can read the local store before a queued get writes it";
    Err(MfcRefusal::Unmodelled(what))
}

impl Runtime {
    /// The first stop at the MFC of a physical SPU, or `None`. Every step
    /// after it refuses with [`StepError::SpuMfcRefused`].
    pub fn refused_spu_mfc(&self) -> Option<RefusedSpuMfc> {
        self.spu_areas.1
    }

    /// Keeps the first stop at the MFC of `spu`.
    pub(super) fn refuse_spu_mfc(&mut self, spu: u64, stop: SpuMfcStop) {
        self.spu_areas.1.get_or_insert(RefusedSpuMfc { spu, stop });
    }

    /// Keeps the refused `command` that `unit` issued at `pc`, and returns
    /// the error of the step.
    pub(super) fn refuse_spu_command(
        &mut self,
        unit: UnitId,
        pc: Option<u64>,
        command: RefusedMfcCommand,
    ) -> StepError {
        let spu = self.spu_areas.spu_of(unit);
        debug_assert!(
            spu.is_some() && pc.is_some(),
            "only a unit behind an area refuses an MFC command, and it names its pc: {spu:?} {pc:?}"
        );
        let (spu, pc) = (spu.unwrap_or_default(), pc.unwrap_or_default());
        self.refuse_spu_mfc(spu, SpuMfcStop::Command { pc, command });
        StepError::SpuMfcRefused
    }
}

#[cfg(test)]
#[path = "tests/spu/spu_commands_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/spu/spu_commands_pages_tests.rs"]
mod pages_tests;
