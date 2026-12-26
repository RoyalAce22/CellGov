//! The MFC proxy commands that the kernel queues through the problem state
//! registers of a physical SPU's area.
//!
//! The kernel stores the parameters of a command in the order of their
//! addresses, and then loads `MFC_CMDStatus`. The commit of that load puts
//! the transfer in the runtime's queue of MFC transfers, with the real
//! address of its main storage. If the model does not run the command, the
//! kernel run stops before the commit of that load.
//!
//! The model runs the get commands. A command with the `s` modifier starts
//! the SPU after its transfer, and the unit does not run. From the
//! completion of such a command, the model answers only the registers that
//! a running SPU cannot change.
//!
//! CellGov declares the time of a proxy command: no source gives it. The
//! chosen time is that of a command of the same size from the SPU's own
//! queue, because one issue mechanism of the MFC takes the commands of both
//! queues. The time sets only when the command leaves the queue.
//! [CBE-Handbook p:515 s:19.2.6] The mechanism takes the oldest eligible proxy command when no command of the SPU's queue is eligible.
//!
//! The translation of a proxy command sets the R bit of its page table
//! entry. CellGov chose to charge no guest time for that write, and no
//! source gives it.
//!
//! Facts: `topic:hw.spu.area_start`.

use cellgov_dma::{
    range_fault, validate, DmaCompletion, DmaDirection, DmaRequest, MfcCommandClass, MfcOrdering,
    MfcParameters,
};
use cellgov_exec::{MfcAccess, MfcPage};
use cellgov_mem::{ByteRange, GuestAddr};
use cellgov_ps3_abi::hw::spu::{MfcCmd, MfcTagId, SPU_LS_SIZE};
use cellgov_ps3_abi::hw::spu_mfc::{MfcOpcodeClass, MfcQueues};
use cellgov_ps3_abi::hw::spu_proxy::MFC_PROXY_QUEUE_DEPTH;
use cellgov_trace::HostWriter;

use super::spu_area::{SpuArea, SpuAreaRefusal};
use super::Runtime;

/// A register of the problem state area that queues a proxy command or
/// gives its status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ProxyRegister {
    LocalStoreAddress,
    EffectiveAddress,
    Command,
    CommandStatus,
    QueryMask,
    TagStatus,
}

/// The parameters of the next proxy command that stores gave in the order
/// of their addresses.
///
/// [CBEA p:84 s:8.2] The parameters are written in increasing address order, and a wrong sequence queues no command.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum ProxySequence {
    #[default]
    Empty,
    LocalStore {
        lsa: u32,
    },
    Address {
        lsa: u32,
        ea: u64,
    },
    /// Every parameter. `command` holds the size, the tag, the class ids
    /// and the opcode.
    Command {
        lsa: u32,
        ea: u64,
        command: u64,
    },
}

/// The proxy command state of one SPU's area. The runtime's queue of MFC
/// transfers holds the commands themselves.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct ProxyCommands {
    pub(super) sequence: ProxySequence,
    /// `Prxy_QueryMask`, or `None` before the first store. No source gives
    /// the word that lv1's reset leaves.
    pub(super) query_mask: Option<u32>,
    /// A command with the `s` modifier completed, so the SPU runs.
    pub(super) started: bool,
}

impl ProxyCommands {
    /// Lands the checked store of `value` to `register`.
    pub(super) fn store(&mut self, register: ProxyRegister, value: u64) {
        use ProxySequence::{Address, Command, Empty, LocalStore};
        self.sequence = match (register, self.sequence) {
            // [CBEA p:76 s:8.1] The parameter registers of a proxy command do not include Prxy_QueryMask.
            (ProxyRegister::QueryMask, _) => {
                self.query_mask = Some(value as u32);
                return;
            }
            // [CBEA p:85 s:8.2] A second store of the local storage address starts the sequence again.
            (ProxyRegister::LocalStoreAddress, _) => LocalStore { lsa: value as u32 },
            (ProxyRegister::EffectiveAddress, LocalStore { lsa }) => Address { lsa, ea: value },
            (ProxyRegister::Command, Address { lsa, ea }) => Command {
                lsa,
                ea,
                command: value,
            },
            _ => Empty,
        };
    }
}

impl ProxyRegister {
    /// Whether the model answers the register after the SPU started: the
    /// SPU cannot change what the register gives.
    pub(super) fn answers_after_start(self) -> bool {
        matches!(self, Self::QueryMask | Self::TagStatus)
    }
}

/// The ordering of the get command `cmd`, or `None` for a command that the
/// model does not run.
fn get_ordering(cmd: MfcCmd) -> Option<MfcOrdering> {
    let MfcOpcodeClass::Defined(command) = cmd.class() else {
        return None;
    };
    match command.mnemonic {
        "get" | "gets" => Some(MfcOrdering::None),
        "getf" | "getfs" => Some(MfcOrdering::Fence),
        "getb" | "getbs" => Some(MfcOrdering::TagBarrier),
        _ => None,
    }
}

/// Whether the command `cmd` starts the SPU after its transfer.
fn starts_spu(cmd: MfcCmd) -> bool {
    // Each command that only the proxy queue takes has the `s` modifier.
    matches!(cmd.class(), MfcOpcodeClass::Defined(command) if command.queues == MfcQueues::ProxyOnly)
}

impl Runtime {
    /// The transfer that a load of `MFC_CMDStatus` in `area` of `spu`
    /// queues, with the page of its main storage.
    ///
    /// # Errors
    ///
    /// Returns why the model does not run the command.
    pub(super) fn next_spu_proxy_transfer(
        &self,
        spu: u64,
        area: &SpuArea,
    ) -> Result<(DmaRequest, MfcPage), SpuAreaRefusal> {
        let ProxySequence::Command { lsa, ea, command } = area.proxy.sequence else {
            return Err(SpuAreaRefusal::ProxySequence);
        };
        let unmodelled = SpuAreaRefusal::ProxyUnmodelled;
        let cmd = MfcCmd::new(command as u32);
        let ordering = get_ordering(cmd).ok_or(SpuAreaRefusal::ProxyOpcode(cmd.opcode() as u16))?;
        let params = MfcParameters {
            lsa,
            eah: (ea >> 32) as u32,
            eal: ea as u32,
            size: (command >> 48) as u32,
            tag: (command >> 32) as u32 & 0xFFFF,
        };
        validate(MfcCommandClass::Transfer, params).map_err(SpuAreaRefusal::ProxyParameter)?;
        let len = u64::from(params.size);
        // [CBEA p:80 s:8.1.4] The sizes of a proxy command do not include 0.
        if len == 0 {
            return Err(unmodelled("its size is 0"));
        }
        if u64::from(lsa) + len > SPU_LS_SIZE as u64 {
            return Err(unmodelled("it runs past the end of the local store"));
        }
        // [CBEA p:227 s:15.10] A suspended queue takes commands and runs none, and a queue in the purge state takes none.
        if area.mfc.suspended || area.mfc.purged {
            return Err(unmodelled("MFC_CNTL holds the queue suspended or purged"));
        }
        if self.dma_queue.proxy_view(area.unit).0 >= MFC_PROXY_QUEUE_DEPTH {
            return Err(unmodelled("the queue is full"));
        }
        let (source, page) = self.spu_proxy_get_source(spu, ea, len)?;
        let request = ByteRange::new(GuestAddr::new(u64::from(lsa)), len)
            .and_then(|into| DmaRequest::new(DmaDirection::Get, source, into, area.unit))
            .zip(MfcTagId::new(params.tag as u8))
            .map(|(request, tag)| {
                request
                    .with_proxy_queue()
                    .with_tag_id(tag)
                    .with_ordering(ordering)
                    .with_command_word(cmd.raw())
            })
            .ok_or(unmodelled("its parameters give no transfer"))?;
        Ok((request, page))
    }

    /// The main storage that a get of `len` bytes from the effective address
    /// `ea` reads for the MFC of `spu`, with the page that translates it.
    ///
    /// # Errors
    ///
    /// Returns why the model does not read it.
    fn spu_proxy_get_source(
        &self,
        spu: u64,
        ea: u64,
        len: u64,
    ) -> Result<(ByteRange, MfcPage), SpuAreaRefusal> {
        let unmodelled = SpuAreaRefusal::ProxyUnmodelled;
        let page = self
            .translate_spu_mfc_address(spu, ea, MfcAccess::Get)
            .map_err(SpuAreaRefusal::ProxyTranslation)?;
        let offset = ea - page.ea;
        if offset + len > page.len {
            return Err(unmodelled("its main storage crosses a page"));
        }
        let real = page.ra + offset;
        // [CBEA p:38 s:3.2] The effective address of a command can name the local store of an SPU.
        // The windows of an area show 0 for a byte or a bit that no source
        // gives, so a transfer from one would land made-up bytes.
        if self.spu_areas.at(real).is_some() {
            return Err(unmodelled("its main storage is in the area of an SPU"));
        }
        let source = ByteRange::new(GuestAddr::new(real), len)
            .filter(|&range| range_fault(&self.memory, range, false).is_none())
            .filter(|_| self.memory.owned_in(real, len).is_none())
            .ok_or(unmodelled(
                "the memory does not give the bytes at its real address",
            ))?;
        Ok((source, page))
    }

    /// Queues the checked proxy command of `spu` after the commit of a load
    /// of `MFC_CMDStatus`, and applies the changes that its translation
    /// makes to the page table entry.
    pub(super) fn queue_spu_proxy_command(&mut self, spu: u64) {
        let Some(area) = self.spu_areas.0.get(&spu) else {
            return;
        };
        let (request, page) = match self.next_spu_proxy_transfer(spu, area) {
            Ok(transfer) => transfer,
            Err(refusal) => {
                self.lv2_host.log_invariant_break(
                    "runtime.spu_proxy_command_refused",
                    format_args!("physical SPU {spu} refused a checked command: {refusal}"),
                );
                return;
            }
        };
        crate::commit::queue_transfer(
            &mut self.dma_queue,
            self.dma_latency.as_ref(),
            self.time,
            &request,
            None,
        );
        for (range, byte) in page.entry_writes {
            self.host_write_spu_area(spu, HostWriter::DmaCompletion, range, &[byte]);
        }
        if let Some(area) = self.spu_areas.0.get_mut(&spu) {
            let sequence = std::mem::take(&mut area.proxy.sequence);
            if let ProxySequence::Command { ea, .. } = sequence {
                area.mfc_dar = Some(ea);
            }
        }
        self.project_spu_area(spu);
    }

    /// Shows the bytes that the completed get `c` put in the local store of
    /// a physical SPU, and records the start of the SPU by an `s` command.
    pub(super) fn note_spu_area_get(&mut self, c: &DmaCompletion, bytes: &[u8]) {
        let holder = self.spu_areas.0.iter_mut();
        let Some((&spu, area)) = holder.into_iter().find(|(_, a)| a.unit == c.issuer()) else {
            return;
        };
        if area.released {
            return;
        }
        let into = c.destination();
        let start = into.start().raw();
        area.written.insert(start, start + into.length());
        let starts = c
            .request()
            .command_word()
            .is_some_and(|word| starts_spu(MfcCmd::new(word)));
        let first_start = starts && !area.proxy.started;
        area.proxy.started |= starts;
        let shown = ByteRange::new(GuestAddr::new(area.at.area + start), into.length());
        if let Some(shown) = shown {
            self.host_write_spu_area(spu, HostWriter::DmaCompletion, shown, bytes);
        }
        // A running SPU can change its interrupt status.
        if first_start {
            self.unmap_spu_privilege_1(spu);
        }
        self.project_spu_area(spu);
    }

    /// The word of `register` of `area` and the bits of it that a source
    /// gives.
    pub(super) fn spu_proxy_word(&self, area: &SpuArea, register: ProxyRegister) -> (u64, u64) {
        let (_, tags) = self.dma_queue.proxy_view(area.unit);
        let mask = area.proxy.query_mask;
        let (word, known) = match register {
            ProxyRegister::LocalStoreAddress
            | ProxyRegister::EffectiveAddress
            | ProxyRegister::Command => (0, 0),
            // The kernel stores the command again until the whole word is 0.
            // Facts: `hw.spu.area_start.command_status`.
            ProxyRegister::CommandStatus => (0, u32::MAX),
            ProxyRegister::QueryMask => (mask.unwrap_or(0), mask.map_or(0, |_| u32::MAX)),
            // [CBEA p:91 s:8.4.3] A selected group with no outstanding command gives 1, and a group outside the mask gives 0.
            ProxyRegister::TagStatus => (mask.unwrap_or(0) & !tags, mask.map_or(0, |_| u32::MAX)),
        };
        (u64::from(word), u64::from(known))
    }
}

#[cfg(test)]
#[path = "tests/spu_proxy_status_tests.rs"]
mod status_tests;

#[cfg(test)]
#[path = "tests/spu_proxy_tests.rs"]
mod tests;
