//! The MFC proxy commands that the kernel queues through the problem state
//! registers of a physical SPU's area.
//!
//! The kernel stores the parameters of a command in the order of their
//! addresses, and then loads `MFC_CMDStatus`. The commit of that load puts
//! the transfer in the runtime's queue of MFC transfers, with the real
//! address of its main storage. If the model does not run the command, the
//! kernel run stops before the commit of that load.
//!
//! The model runs the get and put commands. A command with the `s` modifier
//! starts the SPU when its transfer completes. A put stops the run at a local
//! store byte that nothing wrote and no queued get writes first. No source
//! gives such a byte. When the kernel prepares an SPU, its proxy get writes
//! the start of the local store, and the SPU program that the get loads
//! clears the rest.
//!
//! CellGov declares the time of a proxy command: no source gives it. The
//! chosen time is that of a command of the same size from the SPU's own
//! queue, because one issue mechanism of the MFC takes the commands of both
//! queues.
//! [CBE-Handbook p:515 s:19.2.6] The mechanism takes the oldest eligible proxy command when no command of the SPU's queue is eligible.
//!
//! CellGov chose these times also, and no source gives them:
//! - The main storage of a command can reach several pages. The command
//!   takes the time of its size, with no more time for the other pages. The
//!   parts of a get land together at its end.
//! - The translation of a command sets the R bit of its page table entries,
//!   and the C bit for a put. That write takes no time.
//!
//! Facts: `topic:hw.spu.area_start`, `topic:hw.spu.area_save`.

use cellgov_dma::{
    validate, DmaCompletion, DmaDirection, DmaRequest, MfcCommandClass, MfcOrdering, MfcParameters,
};
use cellgov_exec::{last_translated_address, MfcAccess, MfcRefusal};
use cellgov_mem::{ByteRange, GuestAddr};
use cellgov_ps3_abi::hw::spu::{MfcCmd, MfcTagId};
use cellgov_ps3_abi::hw::spu_mfc::{MfcOpcodeClass, MfcQueues};
use cellgov_ps3_abi::hw::spu_proxy::{MFC_PROXY_QUEUE_DEPTH, MFC_QSTATUS_E};
use cellgov_trace::HostWriter;

use super::spu_area::{SpuArea, SpuAreaRefusal};
use super::spu_commands::queued_byte;
use super::Runtime;

/// A register of the problem state area that queues a proxy command or
/// gives its status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ProxyRegister {
    LocalStoreAddress,
    /// `MFC_EAH` and `MFC_EAL` in one access.
    EffectiveAddress,
    /// `MFC_EAH`.
    EffectiveAddressHigh,
    /// `MFC_EAL`.
    EffectiveAddressLow,
    /// The size, the tag, the class ids and the opcode in one access.
    Command,
    /// `MFC_Size` and `MFC_Tag`.
    SizeAndTag,
    /// `MFC_CMDStatus` for a load, and `MFC_ClassID` with `MFC_Cmd` for a
    /// store.
    CommandStatus,
    QueueStatus,
    QueryType,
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
    /// The high word of the effective address, without the low word.
    AddressHigh {
        lsa: u32,
        eah: u32,
    },
    Address {
        lsa: u32,
        ea: u64,
    },
    /// Each parameter but the class ids and the opcode. `size_tag` holds the
    /// size and the tag.
    SizeAndTag {
        lsa: u32,
        ea: u64,
        size_tag: u32,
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
    /// `Prxy_QueryMask`. lv1's reset leaves 0. lv1's SPU loader can store
    /// another mask in the SPU of a type 1 or type 2 SPE. The SPU of the type
    /// 1 SPEs has no area here, and CellGov refuses a type 2 SPE.
    ///
    /// Facts: `hw.spu.area_reset.query_registers`,
    /// `lv1.spe.loader.query_mask`, `lv1.spe.loader.type_1_start`,
    /// `lv1.spe.loader.type_2_start`, `lv1.spe.scheduler_spu`.
    pub(super) query_mask: u32,
}

impl ProxyCommands {
    /// Lands the checked store of `value` to `register`.
    pub(super) fn store(&mut self, register: ProxyRegister, value: u64) {
        use ProxySequence::{Address, AddressHigh, Command, Empty, LocalStore, SizeAndTag};
        self.sequence = match (register, self.sequence) {
            // [CBEA p:76 s:8.1] The parameter registers of a proxy command do not include Prxy_QueryMask.
            (ProxyRegister::QueryMask, _) => {
                self.query_mask = value as u32;
                return;
            }
            // The store of 0 cancels a query, and the model holds none.
            (ProxyRegister::QueryType, _) => return,
            // [CBEA p:85 s:8.2] A second store of the local storage address starts the sequence again.
            (ProxyRegister::LocalStoreAddress, _) => LocalStore { lsa: value as u32 },
            // [CBEA p:82 s:8.1.6] MFC_EAH is optional, and it is 0 when no store writes it.
            (
                ProxyRegister::EffectiveAddress | ProxyRegister::EffectiveAddressLow,
                LocalStore { lsa },
            ) => Address { lsa, ea: value },
            // [CBEA p:84 s:8.2] Of the two 32-bit stores, the one to MFC_EAH comes first.
            (ProxyRegister::EffectiveAddressHigh, LocalStore { lsa }) => AddressHigh {
                lsa,
                eah: value as u32,
            },
            (ProxyRegister::EffectiveAddressLow, AddressHigh { lsa, eah }) => Address {
                lsa,
                ea: u64::from(eah) << 32 | value,
            },
            (ProxyRegister::Command, Address { lsa, ea }) => Command {
                lsa,
                ea,
                command: value,
            },
            // [CBEA p:85 s:8.2] One store writes the size with the tag, and the next one the class ids with the opcode.
            (ProxyRegister::SizeAndTag, Address { lsa, ea }) => SizeAndTag {
                lsa,
                ea,
                size_tag: value as u32,
            },
            (ProxyRegister::CommandStatus, SizeAndTag { lsa, ea, size_tag }) => Command {
                lsa,
                ea,
                command: u64::from(size_tag) << 32 | value,
            },
            _ => Empty,
        };
    }
}

/// The direction and the ordering of the transfer command `cmd`, or `None`
/// for a command that the model does not run.
fn transfer_form(cmd: MfcCmd) -> Option<(DmaDirection, MfcOrdering)> {
    use DmaDirection::{Get, Put};
    let MfcOpcodeClass::Defined(command) = cmd.class() else {
        return None;
    };
    match command.mnemonic {
        "get" | "gets" => Some((Get, MfcOrdering::None)),
        "getf" | "getfs" => Some((Get, MfcOrdering::Fence)),
        "getb" | "getbs" => Some((Get, MfcOrdering::TagBarrier)),
        "put" | "puts" | "putr" => Some((Put, MfcOrdering::None)),
        "putf" | "putfs" | "putrf" => Some((Put, MfcOrdering::Fence)),
        "putb" | "putbs" | "putrb" => Some((Put, MfcOrdering::TagBarrier)),
        _ => None,
    }
}

/// Whether the command `cmd` starts the SPU after its transfer.
fn starts_spu(cmd: MfcCmd) -> bool {
    // Each command that only the proxy queue takes has the `s` modifier.
    matches!(cmd.class(), MfcOpcodeClass::Defined(command) if command.queues == MfcQueues::ProxyOnly)
}

/// The refusal of a proxy command for the `refusal` of its MFC.
fn proxy_refusal(refusal: MfcRefusal) -> SpuAreaRefusal {
    match refusal {
        MfcRefusal::Translation(error) => SpuAreaRefusal::ProxyTranslation(error),
        MfcRefusal::Invalid(error) => SpuAreaRefusal::ProxyParameter(error),
        MfcRefusal::UnwrittenLocalStore(byte) => SpuAreaRefusal::ProxyLocalStore(byte),
        MfcRefusal::Unmodelled(what) => SpuAreaRefusal::ProxyUnmodelled(what),
    }
}

/// The transfer of a proxy command that the model runs.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct ProxyTransfer {
    /// The whole transfer, as if the first page held all its main storage.
    whole: DmaRequest,
    /// The part of the transfer in each page of its main storage, at the
    /// real address of the page.
    parts: Vec<DmaRequest>,
    /// The bytes of the page table entries that the translation changes.
    entry_writes: Vec<(ByteRange, u8)>,
}

impl Runtime {
    /// The transfer that a load of `MFC_CMDStatus` in `area` of `spu`
    /// queues.
    ///
    /// # Errors
    ///
    /// Returns why the model does not run the command.
    pub(super) fn next_spu_proxy_transfer(
        &self,
        spu: u64,
        area: &SpuArea,
    ) -> Result<ProxyTransfer, SpuAreaRefusal> {
        let ProxySequence::Command { lsa, ea, command } = area.proxy.sequence else {
            return Err(SpuAreaRefusal::ProxySequence);
        };
        let unmodelled = SpuAreaRefusal::ProxyUnmodelled;
        let cmd = MfcCmd::new(command as u32);
        let (direction, ordering) =
            transfer_form(cmd).ok_or(SpuAreaRefusal::ProxyOpcode(cmd.opcode() as u16))?;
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
        if u64::from(lsa) + len > self.spu_storage_end(area.unit) {
            return Err(unmodelled("it runs past the end of the local store"));
        }
        if !area.mfc.queues_run() {
            return Err(unmodelled("MFC_CNTL holds the queue suspended or purged"));
        }
        if self.dma_queue.proxy_view(area.unit).0 >= MFC_PROXY_QUEUE_DEPTH {
            return Err(unmodelled("the queue is full"));
        }
        let access = match direction {
            DmaDirection::Get => MfcAccess::Get,
            DmaDirection::Put => MfcAccess::Put,
        };
        let pages = self
            .spu_storage_view()
            .main_storage_pages(spu, ea, len, access)
            .map_err(proxy_refusal)?;
        let main: Vec<ByteRange> = pages.iter().map(|page| page.range).collect();
        let transfer = |main: ByteRange, tag| {
            let local = ByteRange::new(GuestAddr::new(u64::from(lsa)), len)?;
            let request = match direction {
                DmaDirection::Get => DmaRequest::new(direction, main, local, area.unit)?,
                DmaDirection::Put => {
                    DmaRequest::new(direction, local, main, area.unit)?.with_local_store_source()
                }
            };
            Some(
                request
                    .with_proxy_queue()
                    .with_tag_id(tag)
                    .with_ordering(ordering)
                    .with_command_word(cmd.raw()),
            )
        };
        let (whole, parts) = main
            .first()
            .and_then(|first| ByteRange::new(first.start(), len))
            .zip(MfcTagId::new(params.tag as u8))
            .and_then(|(main, tag)| transfer(main, tag))
            .and_then(|whole| Some((whole, whole.placed_in(&main)?)))
            .ok_or(unmodelled("its parameters give no transfer"))?;
        if whole.local_store_source() {
            self.check_spu_proxy_source(area, &whole)
                .map_err(proxy_refusal)?;
        }
        Ok(ProxyTransfer {
            whole,
            parts,
            entry_writes: pages.into_iter().flat_map(|p| p.entry_writes).collect(),
        })
    }

    /// Checks that a source gives each byte of the local store that `put`
    /// reads: an earlier write, or a get that lands before the read.
    ///
    /// The put reads its bytes when they land, as a put of the SPU does.
    fn check_spu_proxy_source(&self, area: &SpuArea, put: &DmaRequest) -> Result<(), MfcRefusal> {
        let source = put.source();
        let (mut at, end) = (source.start().raw(), source.end().raw());
        while let Some(byte) = area.written.first_unwritten(at, end) {
            // The local store ends below 2^32.
            queued_byte(&self.dma_queue, put, byte as u32)?;
            at = byte + 1;
        }
        Ok(())
    }

    /// Queues the checked proxy command of `spu` after the commit of a load
    /// of `MFC_CMDStatus`, and applies the changes that its translation
    /// makes to the page table entries.
    pub(super) fn queue_spu_proxy_command(&mut self, spu: u64) {
        let Some(area) = self.spu_areas.0.get(&spu) else {
            return;
        };
        let transfer = match self.next_spu_proxy_transfer(spu, area) {
            Ok(transfer) => transfer,
            Err(refusal) => {
                self.lv2_host.log_invariant_break(
                    "runtime.spu_proxy_command_refused",
                    format_args!("physical SPU {spu} refused a checked command: {refusal}"),
                );
                return;
            }
        };
        crate::commit::queue_transfer_parts(
            &mut self.dma_queue,
            self.dma_latency.as_ref(),
            self.time,
            &transfer.whole,
            &transfer.parts,
        );
        for (range, byte) in transfer.entry_writes {
            self.host_write_spu_area(spu, HostWriter::DmaCompletion, range, &[byte]);
        }
        if let Some(area) = self.spu_areas.0.get_mut(&spu) {
            let sequence = std::mem::take(&mut area.proxy.sequence);
            if let ProxySequence::Command { ea, .. } = sequence {
                let last = last_translated_address(ea, transfer.whole.length());
                area.mfc_dar = Some(last);
            }
        }
        self.project_spu_area(spu);
    }

    /// Shows the bytes that the landed get `c` of either queue put in the
    /// local store of a physical SPU, and starts the SPU after an `s`
    /// command.
    pub(super) fn note_spu_area_get(&mut self, c: &DmaCompletion, bytes: &[u8]) {
        let holder = self.spu_areas.0.iter_mut();
        let Some((&spu, area)) = holder.into_iter().find(|(_, a)| a.unit == c.issuer()) else {
            return;
        };
        let into = c.destination();
        let start = into.start().raw();
        area.written.insert(start, start + into.length());
        let shown = ByteRange::new(GuestAddr::new(area.at.area + start), into.length());
        if let Some(shown) = shown {
            self.host_write_spu_area(spu, HostWriter::DmaCompletion, shown, bytes);
        }
        self.start_spu_after(c);
        self.project_spu_area(spu);
    }

    /// Starts the physical SPU whose proxy command ends with the landed
    /// transfer `c`, if the command has the `s` modifier.
    pub(super) fn start_spu_after(&mut self, c: &DmaCompletion) {
        let request = c.request();
        let starts = request
            .command_word()
            .is_some_and(|word| starts_spu(MfcCmd::new(word)));
        // Only the last part of a command holds its slot.
        if !starts || !request.holds_slot() {
            return;
        }
        let Some(spu) = self.spu_areas.spu_of(c.issuer()) else {
            return;
        };
        if let Err(err) = self.start_spu(spu) {
            self.lv2_host.log_invariant_break(
                "runtime.spu_proxy_start_refused",
                format_args!("physical SPU {spu} takes no start: {err}"),
            );
        }
    }

    /// The word of `register` of `area` and the bits of it that a source
    /// gives.
    pub(super) fn spu_proxy_word(&self, area: &SpuArea, register: ProxyRegister) -> (u64, u64) {
        let (queued, tags) = self.dma_queue.proxy_view(area.unit);
        let mask = area.proxy.query_mask;
        let (word, known) = match register {
            ProxyRegister::LocalStoreAddress
            | ProxyRegister::EffectiveAddress
            | ProxyRegister::EffectiveAddressHigh
            | ProxyRegister::EffectiveAddressLow
            | ProxyRegister::Command
            | ProxyRegister::SizeAndTag => (0, 0),
            // The kernel stores the command again until the whole word is 0.
            // Facts: `hw.spu.area_start.command_status`.
            ProxyRegister::CommandStatus => (0, u32::MAX),
            // Facts: `hw.spu.area_registers.new_queue_status`.
            ProxyRegister::QueueStatus => {
                let empty = if queued == 0 { MFC_QSTATUS_E } else { 0 };
                let free = MFC_PROXY_QUEUE_DEPTH.saturating_sub(queued);
                (empty | free, u32::MAX)
            }
            // The model takes no store that asks for a query.
            // [CBEA p:89 s:8.4.1] A nonzero value is a query whose condition has not occurred.
            // Facts: `hw.spu.area_registers.new_query_type`.
            ProxyRegister::QueryType => (0, u32::MAX),
            ProxyRegister::QueryMask => (mask, u32::MAX),
            // [CBEA p:91 s:8.4.3] A selected group with no outstanding command gives 1, and a group outside the mask gives 0.
            ProxyRegister::TagStatus => (mask & !tags, u32::MAX),
        };
        (u64::from(word), u64::from(known))
    }
}

#[cfg(test)]
#[path = "tests/spu/spu_proxy_status_tests.rs"]
mod status_tests;

#[cfg(test)]
#[path = "tests/spu/spu_proxy_tests.rs"]
mod tests;
