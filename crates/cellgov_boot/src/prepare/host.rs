//! The boot banner, and the runtime plus LV2 host that every firmware
//! `module_start` and the title itself run against.

use cellgov_core::Runtime;
use cellgov_diag::{event, Place};

use super::image::LoadedImage;
use super::params::BootParams;
use super::types::{AuthorityIdSource, ExecutionOptions, TitleOptions};
use crate::error::narrow_u32;
use crate::prx::{HostLinkMaps, PrxLoadInfo, VerifiedFirmware};
use crate::BootError;

/// Why the runtime or its LV2 host could not be bound.
#[derive(Debug, thiserror::Error)]
pub enum HostBindError {
    /// A loaded module carries no filesystem stem, so the PRX registry
    /// could not reach it by path.
    #[error(
        "prx: module {name:?} loaded with empty stem; registry would not reach it via path lookup"
    )]
    EmptyStem {
        /// The module's own name from its PRX header.
        name: String,
    },
}

/// Seeded ring size per slot: the dispatcher's six non-zero field
/// budgets (56+8+76+4+22+10 = 176 bytes) drain inside it, so the
/// ring never depletes mid-record.
const CELLSYSUTIL_RING_LIMIT: u32 = 256;

/// Boot-state seed for the cellSysutil slot-state shm.
///
/// Models the first producer record an external firmware producer
/// would have delivered before the title ran. Field consumers are
/// the libsysutil wait-fn guard reads: state@+20 (`!= 2` falls
/// through), cursor@+16 vs limit@+4 (`<` enters the drain),
/// read_pos@+8 / write_pos@+12 / data_offset@+0 drive the
/// per-record memcpy, predicate@+30 (`0` avoids the early-exit
/// error path).
pub(super) fn cellsysutil_system_seed() -> cellgov_lv2::SystemStateSeed {
    use cellgov_ps3_abi::lv2::ipc::{
        CELLSYSUTIL_SHM_IPC_KEY, CELLSYSUTIL_SLOT_COUNT, CELLSYSUTIL_SLOT_CURSOR_OFFSET,
        CELLSYSUTIL_SLOT_DATA_OFFSET, CELLSYSUTIL_SLOT_LIMIT_OFFSET, CELLSYSUTIL_SLOT_STRIDE,
    };
    let mut writes = Vec::new();
    for slot in 0..CELLSYSUTIL_SLOT_COUNT {
        let base = slot * CELLSYSUTIL_SLOT_STRIDE;
        writes.push((base, CELLSYSUTIL_SLOT_DATA_OFFSET.to_be_bytes().to_vec()));
        writes.push((
            base + CELLSYSUTIL_SLOT_LIMIT_OFFSET,
            CELLSYSUTIL_RING_LIMIT.to_be_bytes().to_vec(),
        ));
        writes.push((base + 8, 0u32.to_be_bytes().to_vec()));
        writes.push((base + 12, CELLSYSUTIL_RING_LIMIT.to_be_bytes().to_vec()));
        writes.push((
            base + CELLSYSUTIL_SLOT_CURSOR_OFFSET,
            0u32.to_be_bytes().to_vec(),
        ));
        writes.push((base + 20, 1u32.to_be_bytes().to_vec()));
        writes.push((base + 30, vec![0u8]));
        writes.push((
            base + CELLSYSUTIL_SLOT_DATA_OFFSET,
            vec![0u8; CELLSYSUTIL_RING_LIMIT as usize],
        ));
    }
    cellgov_lv2::SystemStateSeed {
        shm_ipc_key: CELLSYSUTIL_SHM_IPC_KEY,
        writes,
    }
}

/// What the boot loaded, reported before the runtime exists.
pub(super) fn report_boot_banner(
    title: &TitleOptions<'_>,
    execution: &ExecutionOptions<'_>,
    sink: &dyn crate::BootSink,
    image: &LoadedImage,
    params: &BootParams,
    prx_modules: &[PrxLoadInfo],
) {
    let at = Place::START;
    let name = title.manifest.display_name().to_string();
    sink.debug(at, event!("title", "title: {name}", name));
    let path = title.elf_path.to_string();
    sink.note(at, event!("elf", "elf: {path}", path));
    let megabytes = image.mem_size / (1024 * 1024);
    sink.debug(
        at,
        event!("memory_size", "memory: {megabytes} MB", megabytes),
    );
    sink.debug(
        at,
        event!(
            "entry",
            "entry: 0x{entry:x} (OPD) -> pc=0x{pc:x} toc=0x{toc:x}",
            entry = image.entry,
            pc = image.state.pc,
            toc = image.state.gpr[2],
        ),
    );
    let proc_param = match params.proc_param {
        Some(p) => event!(
            "sys_proc_param",
            "sys_proc_param: sdk=0x{sdk:x} prio={prio} stack=0x{stack:x} \
             malloc_pagesize=0x{malloc_pagesize:x}",
            sdk = p.sdk_version,
            prio = p.primary_prio,
            stack = p.primary_stacksize,
            malloc_pagesize = p.malloc_pagesize,
        ),
        None => event!(
            "sys_proc_param_absent",
            "sys_proc_param: not found, using malloc_pagesize=0x{malloc_pagesize:x}",
            malloc_pagesize = params.malloc_pagesize,
        ),
    };
    sink.debug(at, proc_param);
    for info in prx_modules {
        sink.debug(
            at,
            event!(
                "prx",
                "prx: {name} at 0x{base:x} (toc=0x{toc:x}, {relocs} relocs)",
                name = info.name.clone(),
                base = info.base,
                toc = info.toc,
                relocs = info.relocs_applied,
            ),
        );
    }
    let steps = execution.runtime_max_steps;
    sink.note(at, event!("max_steps", "max_steps: {steps}", steps));
    let budget = event!(
        "budget",
        "budget: {budget} ({source})",
        budget = params.step_budget.raw(),
        source = if execution.budget_override.is_some() {
            "override"
        } else {
            "mode-default"
        },
    );
    sink.debug(at, budget);
    // An empty line ends the banner on a terminal.
    sink.note(at, event!("banner_end", ""));
}

/// The writer a run's trace starts in: the identity header, then the
/// scheme ids of the PPU state hash, the commit checkpoints and the SPU
/// state hash.
///
/// The header leads the stream, so the writer takes it before the
/// runtime that appends to it exists.
pub(super) fn run_trace_writer(
    identity: &cellgov_compare::RunIdentity,
) -> cellgov_trace::TraceWriter {
    let mut trace = cellgov_trace::TraceWriter::new();
    trace.record_header(&identity.trace_header());
    trace.record(&cellgov_trace::TraceRecord::StateHashScheme {
        ppu: cellgov_ppu::state::STATE_HASH_SCHEME,
        checkpoint: cellgov_compare::CHECKPOINT_HASH_SCHEME,
        spu: cellgov_spu::state::STATE_HASH_SCHEME,
    });
    trace
}

/// Binds the run's verified firmware, or its absence, into `rt`.
///
/// - The LV2 host takes the PUP identity, so the boot's state hash is a
///   function of the firmware revision that fed it.
/// - The hypervisor answers for the firmware's version. With no verified
///   firmware it answers for none, and it refuses each call whose answer
///   depends on the firmware.
fn bind_verified_firmware(rt: &mut Runtime, verified_firmware: Option<&VerifiedFirmware>) {
    let Some(fw) = verified_firmware else {
        return;
    };
    rt.lv2_host_mut()
        .set_firmware_identity(&fw.image_version, fw.pup_sha256);
    rt.set_hypervisor_firmware(&fw.version);
}

/// Binds the console identity of the boot overrides `overrides` into the
/// hypervisor of `rt`.
///
/// With no `console_identity` override, the hypervisor keeps the
/// committed synthetic identity. The run identity names the override, so
/// the run identity and the served bytes change together.
fn bind_console_identity(rt: &mut Runtime, overrides: &cellgov_compare::BootOverrides) {
    let Some(identity) = overrides.console_identity else {
        return;
    };
    rt.set_hypervisor_console_identity(cellgov_lv1::ConsoleIdentity {
        product_code: identity.product_code,
        product_sub_code: identity.product_sub_code,
        mac_address: identity.mac_address,
        ..cellgov_lv1::SYNTHETIC_CONSOLE_IDENTITY
    });
}

/// Binds the `TITLE_ID` of the title's PARAM.SFO into the LV2 host, for
/// `_sys_process_get_paramsfo`.
///
/// A title with no PARAM.SFO, or a PARAM.SFO that gives no title id,
/// leaves the host's title id zero. Each of these is a warning, except
/// for an executable from the firmware image, which has no PARAM.SFO.
fn bind_title_id(rt: &mut Runtime, title: &TitleOptions<'_>, sink: &dyn crate::BootSink) {
    let source = &title.manifest.source;
    let elf = std::path::Path::new(title.elf_path);
    let Some(path) = super::title_sfo::title_param_sfo_path(source, elf) else {
        if super::title_sfo::boots_with_param_sfo(source) {
            sink.warn(
                Place::START,
                event!(
                    "param_sfo_absent",
                    "param_sfo: no PARAM.SFO found for {elf}; the title id stays zero",
                    elf = title.elf_path.to_string(),
                ),
            );
        }
        return;
    };
    match super::title_sfo::read_title_id(&path) {
        Ok(title_id) => rt.lv2_host_mut().set_title_id(&title_id),
        Err(e) => sink.warn(
            Place::START,
            event!(
                "param_sfo_no_title_id",
                "param_sfo: no title id ({error})",
                error = e.to_string(),
            ),
        ),
    }
}

/// Build the runtime and bind the boot's identity into its LV2 host.
///
/// Runs before any `module_start` so every PRX's init runs in the same
/// host the title later runs against.
pub(super) fn build_runtime(
    mem: cellgov_mem::GuestMemory,
    title: &TitleOptions<'_>,
    sink: &dyn crate::BootSink,
    params: &BootParams,
    alloc_base: u32,
    verified_firmware: Option<&VerifiedFirmware>,
    host_link: HostLinkMaps,
) -> (Runtime, AuthorityIdSource) {
    let trace = run_trace_writer(title.identity);
    let mut rt =
        Runtime::with_trace_writer(mem, params.step_budget, params.adjusted_max_steps, trace);
    rt.set_mode(params.mode);
    // An MFC transfer takes the time the console measures for it.
    rt.use_measured_dma_latency();
    rt.lv2_host_mut().set_mem_alloc_base(alloc_base);
    bind_verified_firmware(&mut rt, verified_firmware);
    bind_console_identity(&mut rt, &title.identity.overrides);
    // `sys_process_get_sdk_version` reports the title's SDK version.
    // An absent param segment leaves the PSL1GHT homebrew sentinel.
    if let Some(p) = params.proc_param {
        rt.lv2_host_mut().set_sdk_version(p.sdk_version);
    }
    bind_title_id(&mut rt, title, sink);
    // Pre-game system state: the cellSysutil slot-state shm arrives
    // seeded with one producer record per slot, applied when the
    // keyed shm is first mapped (sc 337).
    rt.lv2_host_mut()
        .register_system_seed(cellsysutil_system_seed());
    // Boot identity served by sys_ss_access_control_engine pkg 2.
    // Firmware modules classify callers by this value; libsysmodule's
    // module_start runs full init only for non-system authids.
    if let Some(authid) = title.authority_id {
        rt.lv2_host_mut().set_program_authority_id(authid);
    }
    let (authid_label, authid_source) = if title.identity.overrides.force_system_authid {
        rt.lv2_host_mut()
            .set_program_authority_id(cellgov_ps3_abi::format::sce::BDJ_SELF_PROGRAM_AUTHORITY_ID);
        (
            "forced system authid (boot override force_system_authid)",
            AuthorityIdSource::Forced,
        )
    } else if title.authority_id.is_some() {
        (
            "from SELF identification header",
            AuthorityIdSource::SelfHeader,
        )
    } else {
        (
            "raw-ELF input -- retail-application fallback",
            AuthorityIdSource::Fallback,
        )
    };
    sink.debug(
        Place::START,
        event!(
            "program_authority_id",
            "program_authority_id: 0x{id:016x} ({source})",
            id = rt.lv2_host().program_authority_id(),
            source = authid_label,
        ),
    );
    // Process privilege, from the SELF's plaintext capability header.
    if let Some(flags) = title.control_flags1 {
        rt.lv2_host_mut().set_control_flags1(flags);
    }
    // Resolution source for the sc 484 CoreOS manual import link, and
    // the requester map behind the unresolved-import diagnostic.
    rt.lv2_host_mut().set_firmware_exports(host_link.exports);
    rt.lv2_host_mut()
        .set_unresolved_import_requesters(host_link.unresolved_requesters);
    {
        let h = rt.lv2_host();
        sink.debug(
            Place::START,
            event!(
                "control_flags1",
                "ctrl_flags1: 0x{flags:08x} (root={root} debug_or_root={debug_or_root} \
                 debug={debug} coreos={coreos})",
                flags = h.control_flags1(),
                root = h.boot_privilege().root(),
                debug_or_root = h.boot_privilege().debug_or_root(),
                debug = h.boot_privilege().debug(),
                coreos = h.is_coreos(),
            ),
        );
    }
    sink.debug(
        Place::START,
        event!(
            "sdk_version",
            "process_param: sdk_version=0x{version:08x} ({source})",
            version = params
                .proc_param
                .map(|p| p.sdk_version)
                .unwrap_or(cellgov_ps3_abi::format::elf::SYS_PROCESS_PARAM_SDK_VERSION_UNKNOWN),
            source = if params.proc_param.is_some() {
                "from sys_proc_param segment"
            } else {
                "absent -- PSL1GHT homebrew sentinel"
            },
        ),
    );
    (rt, authid_source)
}

/// Publish each loaded firmware module in the host's PRX registry,
/// already marked started.
///
/// Cross-module contract: firmware-side `_sys_prx_load_module(path)`
/// resolves the guest path against this registry to recover the
/// kernel id; an empty stem makes the module unreachable from
/// libsysmodule's load worker.
pub(super) fn register_prx_modules(
    rt: &mut Runtime,
    prx_modules: &[PrxLoadInfo],
) -> Result<(), BootError> {
    for info in prx_modules {
        if info.is_synthetic() {
            continue;
        }
        if info.stem.is_empty() {
            return Err(HostBindError::EmptyStem {
                name: info.name.clone(),
            }
            .into());
        }
        // Narrowed in field order: a module with two fields too wide
        // for the registry is refused by the first of them.
        let base = narrow_u32("prx base", info.base)?;
        let data_end = narrow_u32("prx data_end", info.data_end)?;
        let toc = narrow_u32("prx toc", info.toc)?;
        let module_start = info
            .module_start
            .map(|opd| narrow_u32("prx module_start", opd.code))
            .transpose()?;
        let module_stop = info
            .module_stop
            .map(|opd| narrow_u32("prx module_stop", opd.code))
            .transpose()?;
        let id = rt.lv2_host_mut().prx_registry_mut().register(
            info.stem.clone(),
            info.name.clone(),
            base,
            data_end,
            toc,
            module_start,
            module_stop,
        );
        // Boot runs every firmware module's module_start, so these
        // enter the resident/started state LV2 refuses to unload;
        // only sc 480 miss stubs stay unstarted.
        rt.lv2_host_mut().prx_registry_mut().mark_started(id);
    }
    Ok(())
}

#[cfg(test)]
#[path = "tests/host_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/run_trace_tests.rs"]
mod run_trace_tests;

#[cfg(test)]
#[path = "tests/hypervisor_firmware_tests.rs"]
mod hypervisor_firmware_tests;

#[cfg(test)]
#[path = "tests/console_identity_override_tests.rs"]
mod console_identity_override_tests;
