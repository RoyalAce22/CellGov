//! The MFC commands that an SPU behind the area of a physical SPU issues.
//!
//! The MFC of a kernel run translates its addresses. A command of this
//! module runs as any other command does, and gets the real address of its
//! main storage before it leaves the SPU. [`AreaMfc`] gives that address.
//!
//! The MFC of the model translates a command when the SPU issues it. The
//! console translates it when the MFC processes it. CellGov chose the time
//! of the issue, as for an MFC proxy command, and no source gives that
//! choice. A list that waits for an earlier command has no translation yet,
//! and CellGov does not run it.
//!
//! The main storage of a transfer can reach several pages, and their real
//! addresses need not be adjacent. The transfer then takes the time of its
//! size, with no more time for the other pages. The `spu_dma_contention`
//! capture shows no more time for a queue of gets with one get over a page
//! end. CellGov chose the same time for a put, and no capture checks it. If
//! one page refuses the transfer, the run stops before the transfer moves a
//! byte.
//!
//! A putllc that stores nothing sets C as well as R of its page table entry.
//! CellGov chose this form, and no source gives it. The architecture accepts
//! both forms.
//! [PPC-Book3 p:44 s:4.9] Figure 29: for a store that is not performed, it is acceptable to set R and C.
//!
//! A get, a put, a list element or an sdcrz that moves no byte translates no
//! address, so it raises no fault and does not change `MFC_DAR`. The console
//! raises no fault for one at an address that has no page. No capture shows
//! `MFC_DAR` after one, so CellGov chose to leave the register as it is.
//! [CBE-Handbook p:114 s:4.3.5.3] the MFC stores the effective address of each DMA command in MFC_DAR during the translation.
//!
//! Facts: `hw.spu.storage_control.no_byte_transfer`, `hw.spu.storage_control.no_element_list`, `hw.spu.storage_control.unmapped_no_blocks`.

use cellgov_dma::DmaRequest;
use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_exec::{last_translated_address, AreaMfc, MfcAccess, MfcRefusal, RefusedMfcCommand};
use cellgov_ps3_abi::hw::spu;
use cellgov_ps3_abi::hw::spu::MfcCmd;
use cellgov_sync::RESERVATION_LINE_BYTES;

use super::command::dispatch;
use super::list::restart_stalled_lists;
use crate::exec::channel::stall;
use crate::exec::outcome::{SpuFault, SpuStepOutcome};
use crate::exec::storage::{Cacheable, MainStorage};
use crate::state::SpuState;

/// Runs the write of `cmd` to `MFC_Cmd`. A command that CellGov does not
/// run changes nothing.
pub(super) fn execute_area_command(
    cmd: u32,
    state: &mut SpuState,
    unit_id: UnitId,
    storage: &dyn MainStorage,
) -> SpuStepOutcome {
    // [CBEA p:113 s:9.1.1] a write to MFC_Cmd with the command queue full stalls until a slot frees.
    if state.channels.cmd_queue_free == 0 {
        return stall();
    }
    let channels = &state.channels;
    let ea = (u64::from(channels.mfc_eah) << 32) | u64::from(channels.mfc_eal);
    run_or_refuse(cmd, ea, state, storage, |state, mfc| {
        let refuse = |what| Err(refused(cmd, ea, MfcRefusal::Unmodelled(what)));
        match MfcCmd::new(cmd).opcode() {
            // [CBEA p:64 s:7.7.4] R and C need no update for the command.
            spu::MFC_SDCRST | spu::MFC_SDCRF => {
                refuse("no source says which translation faults a cache store or flush raises")
            }
            spu::MFC_GETLLAR | spu::MFC_PUTLLC | spu::MFC_PUTLLUC | spu::MFC_PUTQLLUC => {
                issue_lock_line(cmd, ea, state, unit_id, mfc)
            }
            _ => {
                let outcome = dispatch(cmd, state, unit_id, &Cacheable);
                place_transfers(outcome, state, mfc)
            }
        }
    })
}

/// Runs the write of `value` to `MFC_WrListStallAck`, as
/// [`execute_area_command`] does.
pub(super) fn acknowledge_area_stall(
    value: u32,
    state: &mut SpuState,
    unit_id: UnitId,
    storage: &dyn MainStorage,
) -> SpuStepOutcome {
    let group = value & 0x1F;
    let mut lists = state.channels.lists.iter();
    let Some(list) = lists.find(|list| list.stalled && u32::from(list.tag.raw()) == group) else {
        return restart_stalled_lists(value, state, unit_id);
    };
    let (word, ea) = (list.word, u64::from(list.eah) << 32);
    run_or_refuse(word, ea, state, storage, |state, mfc| {
        let outcome = restart_stalled_lists(value, state, unit_id);
        place_transfers(outcome, state, mfc)
    })
}

fn refused(word: u32, ea: u64, refusal: MfcRefusal) -> RefusedMfcCommand {
    RefusedMfcCommand { word, ea, refusal }
}

/// Runs `issue` with the MFC of the area. After a refusal, the channels and
/// the reservation are as before.
fn run_or_refuse(
    word: u32,
    ea: u64,
    state: &mut SpuState,
    storage: &dyn MainStorage,
    issue: impl FnOnce(&mut SpuState, &dyn AreaMfc) -> Result<SpuStepOutcome, RefusedMfcCommand>,
) -> SpuStepOutcome {
    let unmodelled = |what| refused(word, ea, MfcRefusal::Unmodelled(what));
    let before = (state.channels.clone(), state.reservation());
    let issued = match storage.area_mfc() {
        None => Err(unmodelled("no runtime gives its main storage")),
        // [CBEA p:227 s:15.10] A suspended queue takes commands and runs none, and a queue in the purge state takes none.
        Some(mfc) if !mfc.queues_run() => {
            Err(unmodelled("MFC_CNTL holds the queue suspended or purged"))
        }
        Some(mfc) => {
            let issued = issue(state, mfc);
            // The elements after such a byte are unknown, so the refusal
            // names no element.
            state.take_unsourced_read().map_or(issued, |byte| {
                let refusal = MfcRefusal::UnwrittenLocalStore(byte);
                Err(refused(word, ea & !0xFFFF_FFFF, refusal))
            })
        }
    };
    issued.unwrap_or_else(|command| {
        let (channels, reservation) = before;
        state.channels = channels;
        state.set_reservation(reservation);
        state.drop_mfc_record();
        SpuStepOutcome::Fault(SpuFault::RefusedMfcCommand(command))
    })
}

/// Issues the atomic command `cmd` on the line that contains `ea`.
///
/// `MFC_DAR` gets the first address of the line, as it does for an atomic
/// command that faults.
///
/// Facts: `hw.spu.atomic_refusal.label_dar`, `hw.spu.atomic_refusal.read_only_dar`.
fn issue_lock_line(
    cmd: u32,
    ea: u64,
    state: &mut SpuState,
    unit_id: UnitId,
    mfc: &dyn AreaMfc,
) -> Result<SpuStepOutcome, RefusedMfcCommand> {
    // The bound of a real address is no bound of `ea`: a `ReservedLine` takes
    // only the translated address.
    // [CBEA p:120 s:9.1.7] The MFC translates all 64 bits of the address, and an address with no segment raises the MFC data-segment interrupt.
    let line = ea & !(RESERVATION_LINE_BYTES - 1);
    let access = match MfcCmd::new(cmd).opcode() {
        spu::MFC_GETLLAR => MfcAccess::Get,
        _ => MfcAccess::Put,
    };
    let refuse = |refusal| refused(cmd, line, refusal);
    let pages = mfc
        .main_storage_pages(line, RESERVATION_LINE_BYTES, access)
        .map_err(refuse)?;
    let what = "its line is not in one page";
    let [main] = <[_; 1]>::try_from(pages).map_err(|_| refuse(MfcRefusal::Unmodelled(what)))?;
    // [CBE-Handbook p:116 s:4.3.7] Table 4-15: the access sets A of MFC_DSISR, raises the MFC data storage interrupt and suspends the DMA controller.
    if main.caching_inhibited {
        return Err(refuse(MfcRefusal::Unmodelled(
            "an atomic access to a caching-inhibited page raises the MFC data storage interrupt",
        )));
    }
    // The reservation holds a real address, as the runtime's table does.
    let latched = (state.channels.mfc_eah, state.channels.mfc_eal);
    let real = main.range.start().raw();
    state.channels.mfc_eah = (real >> 32) as u32;
    state.channels.mfc_eal = real as u32;
    let outcome = dispatch(cmd, state, unit_id, &Cacheable);
    (state.channels.mfc_eah, state.channels.mfc_eal) = latched;

    for effect in outcome.effects() {
        check_line_effect(effect, state, mfc).map_err(refuse)?;
    }
    state.note_mfc_translation(line, main.entry_writes);
    Ok(outcome)
}

/// Checks `effect`, which an atomic command of the SPU asks for.
fn check_line_effect(
    effect: &Effect,
    state: &SpuState,
    mfc: &dyn AreaMfc,
) -> Result<(), MfcRefusal> {
    match effect {
        Effect::MfcInvalidCommand { command, .. } => Err(MfcRefusal::Invalid(command.error)),
        // The command reads its line now, so a queued get does not
        // give a byte of it.
        Effect::ConditionalStore { .. } | Effect::SharedWriteIntent { .. } => {
            let lsa = state.channels.mfc_lsa & !(RESERVATION_LINE_BYTES as u32 - 1);
            let at = state.ls_wrap(lsa) as usize;
            state
                .unwritten_byte(at, RESERVATION_LINE_BYTES as usize)
                .map_or(Ok(()), |byte| Err(MfcRefusal::UnwrittenLocalStore(byte)))
        }
        Effect::DmaEnqueue { request, .. } => check_local_store(request, state, mfc),
        _ => Ok(()),
    }
}

/// Gives each transfer of `outcome` the real address of its main storage. A
/// transfer whose main storage reaches several pages becomes one part for
/// each page.
fn place_transfers(
    outcome: SpuStepOutcome,
    state: &mut SpuState,
    mfc: &dyn AreaMfc,
) -> Result<SpuStepOutcome, RefusedMfcCommand> {
    let SpuStepOutcome::Yield { effects, reason } = outcome else {
        return Ok(outcome);
    };
    if let Some(list) = state.channels.lists.iter().find(|list| list.held) {
        let ea = u64::from(list.eah) << 32;
        let what = "the list waits for an earlier command, and the model translates no address \
                    after the issue";
        return Err(refused(list.word, ea, MfcRefusal::Unmodelled(what)));
    }
    let mut addresses = state.take_transfer_addresses().into_iter();
    let mut placed = Vec::with_capacity(effects.len());
    for effect in effects {
        match effect {
            Effect::MfcInvalidCommand { command, .. } => {
                let refusal = MfcRefusal::Invalid(command.error);
                return Err(refused(command.word, command.params.ea(), refusal));
            }
            // A transfer of no byte has no address.
            Effect::DmaEnqueue { request, payload } if request.length() > 0 => {
                let word = request.command_word().unwrap_or_default();
                let what = "its transfer has no effective address";
                let ea = addresses.next();
                debug_assert!(ea.is_some(), "{what}: {request:?}");
                let ea = ea.ok_or(refused(word, 0, MfcRefusal::Unmodelled(what)))?;
                let len = request.length();
                debug_assert!(
                    payload.as_ref().is_none_or(|b| b.len() as u64 == len),
                    "the split over the pages needs {len} inline bytes: {request:?}"
                );
                let parts =
                    place(request, ea, state, mfc).map_err(|refusal| refused(word, ea, refusal))?;
                let mut bytes = payload.map(Vec::into_iter);
                placed.extend(parts.into_iter().map(|request| {
                    let len = request.length() as usize;
                    let payload = bytes.as_mut().map(|bytes| bytes.take(len).collect());
                    Effect::DmaEnqueue { request, payload }
                }));
            }
            other => placed.push(other),
        }
    }
    debug_assert!(
        addresses.as_slice().is_empty(),
        "addresses with no transfer: {addresses:?}"
    );
    let effects = placed;
    Ok(SpuStepOutcome::Yield { effects, reason })
}

/// The part of `request` in each page of its main storage, with the real
/// address of that part. The main storage is at the effective address `ea`.
///
/// # Errors
///
/// Returns why CellGov does not run the transfer. A page that refuses it
/// refuses the whole transfer.
fn place(
    request: DmaRequest,
    ea: u64,
    state: &mut SpuState,
    mfc: &dyn AreaMfc,
) -> Result<Vec<DmaRequest>, MfcRefusal> {
    let access = match request.main_storage_write() {
        Some(_) => MfcAccess::Put,
        None => MfcAccess::Get,
    };
    check_local_store(&request, state, mfc)?;
    let pages = mfc.main_storage_pages(ea, request.length(), access)?;
    let main: Vec<_> = pages.iter().map(|page| page.range).collect();
    let what = "its real addresses give no transfer";
    let parts = request
        .placed_in(&main)
        .ok_or(MfcRefusal::Unmodelled(what))?;
    let last = last_translated_address(ea, request.length());
    let entry_writes = pages.into_iter().flat_map(|page| page.entry_writes);
    state.note_mfc_translation(last, entry_writes.collect());
    Ok(parts)
}

/// Checks the local-store range of `request`.
///
/// The put reads its bytes when it completes, so a queued get can give one
/// of them. The runtime checks them again at the completion.
fn check_local_store(
    request: &DmaRequest,
    state: &SpuState,
    mfc: &dyn AreaMfc,
) -> Result<(), MfcRefusal> {
    let Some(range) = request.local_store_range() else {
        return Ok(());
    };
    let (start, len) = (range.start().raw(), range.length());
    if start + len > u64::from(state.lslr()) + 1 {
        let what = "it runs past the end of the local store";
        return Err(MfcRefusal::Unmodelled(what));
    }
    if !request.local_store_source() {
        return Ok(());
    }
    // The range is inside the local store.
    let mut at = start as usize;
    let end = at + len as usize;
    while let Some(byte) = state.unwritten_byte(at, end - at) {
        mfc.queued_byte(request, byte)?;
        at = byte as usize + 1;
    }
    Ok(())
}

#[cfg(test)]
#[path = "tests/mfc_area_last_page_tests.rs"]
mod mfc_area_last_page_tests;

#[cfg(test)]
#[path = "tests/mfc_area_tests.rs"]
mod mfc_area_tests;
