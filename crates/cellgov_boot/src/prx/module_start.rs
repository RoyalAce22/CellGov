//! `run_module_start`: drive a PRX's module_start to completion or
//! fault on the title's `Runtime`. An instruction storage interrupt
//! at PC=0 with LR=0 at fault time is the clean-return sentinel.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use std::time::Instant;

use cellgov_core::{AddressSpaceId, Runtime, RuntimeStep, StepError};
use cellgov_diag::{event, Event, Gap, Level, Place, System};
use cellgov_event::UnitId;
use cellgov_exec::ExecutionStepResult;
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_ppu::sprx::LoadedOpd;
use cellgov_ppu::PpuExecutionUnit;

use crate::diag::{
    append_pc_ring_with_decode, append_syscall_ring, fetch_raw_at, format_fault, is_hypercall,
    ranked, raw_and_mnemonic, raw_word_text,
};
use crate::sink::{now_in, tty_taken_since, tty_text};
use crate::step_loop::tty::{classify_tty_capture, TtyCaptureDecision};
use crate::step_loop::{system_ipc_fields, system_ipc_keys, PcRing, SyscallRing};
use crate::{now, BootSink, GuestProcess, GuestStream, Stream};

use super::tls::TlsArea;
use super::types::PrxLoadInfo;

/// Per-module step cap inside the module_start loop.
pub const PER_MODULE_STEP_BUDGET: usize = 1_000_000;

/// Outcome of [`run_module_start`] on a single PRX.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModuleStartOutcome {
    /// PRX has no `module_start` OPD; nothing was run.
    Skipped,
    /// `module_start` returned via the LR=0 sentinel after `steps`
    /// `rt.step()` calls.
    Completed {
        /// `rt.step()` calls the module took to return.
        steps: usize,
    },
    /// `module_start` is HLE-stubbed; treated as CELL_OK without
    /// running.
    HleStubbed,
}

/// module_start entries HLE-stubbed to CELL_OK -- declared LLE
/// divergences.
///
/// `cellSysutil_Library`: its init dispatcher terminally waits on a
/// producer-fed shared-memory ring; the producer lives outside
/// cellSysutil in real PS3 firmware and CellGov has no equivalent,
/// so the LLE path stalls AllBlocked.
const HLE_STUBBED_MODULE_STARTS: &[&str] = &["cellSysutil_Library"];

/// Why a module_start failed to complete.
#[derive(Debug, thiserror::Error)]
pub enum ModuleStartError {
    /// Per-module step cap reached without the LR=0 return sentinel.
    /// `detail` carries the same rings as [`Self::Stalled`]: a spin
    /// names the dependency it polled through its syscall ring.
    #[error(
        "module_start: {module} did not return in {budget} steps, last pc=0x{last_pc:016x}{detail}"
    )]
    Incomplete {
        /// The module whose init did not return.
        module: String,
        /// The per-module step cap it ran out of.
        budget: usize,
        /// The last PC it retired.
        last_pc: u64,
        /// Its last PCs and syscalls, already rendered.
        detail: String,
    },
    /// The unit faulted at something other than the LR=0 sentinel.
    #[error("module_start: {module} faulted after {steps} steps:\n{detail}")]
    Faulted {
        /// The module whose init faulted.
        module: String,
        /// Steps it took before faulting.
        steps: usize,
        /// The fault report, already rendered.
        detail: String,
    },
    /// `commit_step` refused the step.
    #[error("module_start: {module}: commit refused at step {steps}: {detail}")]
    Commit {
        /// The module whose init was running.
        module: String,
        /// The step the commit was refused on.
        steps: usize,
        /// The commit pipeline's own account of the refusal.
        detail: String,
    },
    /// Runtime scheduler reached a non-runnable state (stall / max-
    /// steps from `rt.max_steps`) before the module returned.
    /// `detail` carries the last-PC and syscall rings so the stall
    /// names the wait site it parked at.
    #[error("module_start: {module} stalled after {steps} steps: {reason}{detail}")]
    Stalled {
        /// The module whose init stalled.
        module: String,
        /// Steps it took before the scheduler stopped.
        steps: usize,
        /// Which scheduler state it stopped in.
        reason: String,
        /// Its last PCs and syscalls, already rendered.
        detail: String,
    },
    /// The owner unit holds no PPU thread record, so the TLS header has
    /// no thread id to seed.
    #[error("module_start: unit {} has no PPU thread", owner.raw())]
    NoThreadRecord {
        /// The unit whose thread the transient unit dispatches as.
        owner: UnitId,
    },
    /// The TLS thread-id seed write was refused.
    #[error("module_start: write the TLS thread id at 0x{addr:016x}: {detail}")]
    TlsSeed {
        /// The TLS header word the seed targets.
        addr: u64,
        /// The commit pipeline's own account of the refusal.
        detail: String,
    },
    /// The address space the module was loaded into is gone.
    #[error("module_start: address space {space} is gone: {detail}")]
    SpaceMissing {
        /// The address space the module was loaded into.
        space: u32,
        /// The runtime's own account of the miss.
        detail: String,
    },
    /// The transient unit could not be tagged to the module's space.
    #[error(
        "module_start: {module}: unit {} cannot enter address space {space}: {detail}",
        unit.raw()
    )]
    SpaceAssign {
        /// The module whose init was to run.
        module: String,
        /// The transient unit that could not be tagged.
        unit: UnitId,
        /// The address space it was to be tagged to.
        space: u32,
        /// The runtime's own account of the refusal.
        detail: String,
    },
    /// The transient unit could not alias to its process's primary
    /// thread, so its sync syscalls would not resolve a caller.
    #[error(
        "module_start: {module}: unit {} cannot alias the thread of unit {}",
        unit.raw(),
        owner.raw()
    )]
    AliasFailed {
        /// The module whose init was to run.
        module: String,
        /// The transient unit that could not alias.
        unit: UnitId,
        /// The unit whose thread it was to alias to.
        owner: UnitId,
    },
}

fn stall_detail(rt: &Runtime, pc_ring: &PcRing, sc_ring: &SyscallRing) -> String {
    let mut text = String::new();
    append_pc_ring_with_decode(&mut text, rt, pc_ring);
    append_syscall_ring(&mut text, sc_ring);
    text
}

/// Where a module_start runs: the process it belongs to and the
/// register seeds that differ between the boot process and a spawned
/// child.
#[derive(Clone)]
pub struct ModuleStartEnv {
    /// Address space the module was loaded into.
    pub space: AddressSpaceId,
    /// Unit whose PPU thread the transient unit dispatches as: the
    /// boot primary, or a spawned child's primary.
    pub thread_owner: UnitId,
    /// Pid the transient unit is bound to; `None` for the boot
    /// process, whose units stay unbound.
    pub pid: Option<u32>,
    /// The process's TLS area in `space`. Its base holds the thread-id
    /// word, and its last 16 bytes hold the kernel-context OPD (r11 / r12).
    pub tls: TlsArea,
    /// Initial r1, inside a stack region of `space`.
    pub stack_pointer: u64,
    /// `--dump-at-pc` / `--dump-skip`: the transient unit faults with
    /// a register dump when it reaches the PC, like a title unit.
    pub break_pc: Option<(u64, u32)>,
    /// `--dump-mem-fault`: guest ranges hex-dumped alongside the
    /// register dump when the transient unit faults or breaks.
    pub dump_mem_fault_ranges: Vec<(u64, u64)>,
    /// Run the LLE path of each HLE-stubbed `module_start` in place of its `CELL_OK` stub.
    pub run_hle_stubbed: bool,
    /// Where the pass reports each module it runs.
    pub sink: Rc<dyn BootSink>,
    /// The observer the transient unit reports its dispatches to.
    pub ppu_tap: Option<Rc<dyn cellgov_ppu::PpuTap>>,
    /// `--profile-pairs` / `--save-operand-profile`: the transient unit
    /// counts its retirements, as a title unit does.
    pub profile_mode: bool,
}

/// Write the id of the thread the transient unit dispatches as into
/// its TLS header, as LV2 does for every thread it starts.
///
/// liblv2's lwmutex unlock checks the owner against this word (vsh
/// `sys_lwmutex_lock` / `sys_lwmutex_unlock`). A lock that the kernel
/// grants writes the owner as the primary's `PpuThreadId`. Any other
/// value in the header makes the unlock return `CELL_EPERM`.
fn seed_tls_thread_id(rt: &mut Runtime, env: &ModuleStartEnv) -> Result<(), ModuleStartError> {
    let tid = rt
        .lv2_host()
        .ppu_thread_id_for_unit(env.thread_owner)
        .ok_or(ModuleStartError::NoThreadRecord {
            owner: env.thread_owner,
        })?
        .raw();
    // liblv2 reads the word back through `r13 - 0x7030`.
    let addr = env.tls.base();
    let range = ByteRange::new(GuestAddr::new(addr), 8).ok_or(ModuleStartError::TlsSeed {
        addr,
        detail: "the thread-id word is not an addressable range".to_string(),
    })?;
    rt.place_bytes(env.space, range, &tid.to_be_bytes())
        .map_err(|e| ModuleStartError::TlsSeed {
            addr,
            detail: format!("{e:?}"),
        })?;
    Ok(())
}

fn space_memory(rt: &Runtime, space: AddressSpaceId) -> Result<&GuestMemory, ModuleStartError> {
    rt.space_memory(space)
        .map_err(|e| ModuleStartError::SpaceMissing {
            space: space.raw(),
            detail: e.to_string(),
        })
}

/// Drive a single PRX's `module_start` on the supplied `Runtime`.
///
/// Mutex / TLS state created here persists in the caller's
/// `Runtime` / `Lv2Host` / `GuestMemory` and is visible to every
/// later module_start and to the process `env` names.
///
/// # Errors
///
/// Every [`ModuleStartError`]. Only [`ModuleStartError::Faulted`]
/// leaves the runtime fit to continue; the rest stop a unit
/// mid-execution.
pub fn run_module_start(
    rt: &mut Runtime,
    prx_info: &PrxLoadInfo,
    env: &ModuleStartEnv,
) -> Result<ModuleStartOutcome, ModuleStartError> {
    let sink = env.sink.as_ref();
    let ms = match prx_info.module_start {
        Some(opd) => opd,
        None => {
            sink.debug(
                now(rt),
                event!(
                    "module_start_absent",
                    "module_start: {module} has none",
                    module = prx_info.name.clone(),
                ),
            );
            return Ok(ModuleStartOutcome::Skipped);
        }
    };

    if HLE_STUBBED_MODULE_STARTS.contains(&prx_info.name.as_str()) {
        if env.run_hle_stubbed {
            sink.debug(
                now(rt),
                event!(
                    "module_start_stub_off",
                    "module_start: {module} not stubbed (disable_module_start_hle_stubs)",
                    module = prx_info.name.clone(),
                ),
            );
        } else {
            const PRODUCER: Gap =
                Gap::not_modelled(System::ModuleStart, "the producer that a module waits for");
            let stubbed = PRODUCER.event("module_start_stubbed");
            sink.report(Stream::Notes, Level::Warn, now(rt), stubbed);
            let result = event!(
                "module_start_stub_result",
                "module_start: {module} stubbed, CELL_OK",
                module = prx_info.name.clone(),
            );
            sink.debug(now(rt), result);
            return Ok(ModuleStartOutcome::HleStubbed);
        }
    }

    sink.debug(
        now(rt),
        event!(
            "module_start",
            "module_start: {module} at pc=0x{pc:x} toc=0x{toc:x}",
            module = prx_info.name.clone(),
            pc = ms.code,
            toc = ms.toc,
        ),
    );
    let ms_unit_id = spawn_module_start_unit(rt, prx_info, env, ms)?;

    // Wall-clock display only: never feeds `sync_state_hash` or a
    // scheduling decision.
    let t_start = Instant::now();
    let mut stats = ModuleStartStats::new(ms.code);
    let result: Result<usize, ModuleStartError> = loop {
        if stats.steps >= PER_MODULE_STEP_BUDGET {
            break Err(ModuleStartError::Incomplete {
                module: prx_info.name.clone(),
                budget: PER_MODULE_STEP_BUDGET,
                last_pc: stats.last_pc,
                detail: stall_detail(rt, &stats.pc_ring, &stats.sc_ring),
            });
        }
        let mut step = match rt.step() {
            Ok(step) => step,
            Err(e) => {
                crate::call_log::report_calls(rt, sink);
                break Err(stalled_error(rt, &prx_info.name, e, &stats));
            }
        };
        stats.record_step(env.space, &step.result);
        if stats.steps.is_multiple_of(10_000) {
            sink.debug(now(rt), stats.progress());
        }
        let logged = rt.lv2_host().observability().tty_log.len();
        let committed = rt.commit_step(&mut step);
        crate::call_log::report_calls(rt, sink);
        if let Err(e) = committed {
            let refused = event!(
                "module_start_commit_refused",
                "module_start: commit refused at step {step}: {error}",
                step = stats.steps,
                error = format!("{e:?}"),
            );
            let at = now_in(rt, step.unit, step.result.local_diagnostics.pc);
            sink.report(Stream::Warnings, Level::Fatal, at, refused);
            break Err(ModuleStartError::Commit {
                module: prx_info.name.clone(),
                steps: stats.steps,
                detail: format!("{e:?}"),
            });
        }
        // The commit landed the stores that the step made ahead of its
        // `sc`, and then dispatched the call.
        let taken = tty_taken_since(rt, logged);
        // The unit is mid-flight, so this refusal leaves the loop
        // through `break`: the alias drop and the witness lines below
        // still run.
        if let Err(e) = echo_module_start_tty(rt, step.unit, &step.result, taken, sink) {
            break Err(e);
        }
        let Some(fault) = &step.result.fault else {
            continue;
        };
        match classify_ms_fault(rt, env, &prx_info.name, ms_unit_id, &step, fault, &stats) {
            FaultDisposition::Foreign => continue,
            FaultDisposition::Returned => break Ok(stats.steps),
            FaultDisposition::Faulted(err) => break Err(err),
        }
    };

    let elapsed = t_start.elapsed();
    sink.debug(
        now(rt),
        event!(
            "module_start_ended",
            "module_start: {outcome}, {steps} steps, {pcs} distinct PCs, {time}",
            // A record of its own has the error.
            outcome = if result.is_ok() { "returned" } else { "failed" },
            steps = stats.steps,
            pcs = stats.distinct_pcs.len(),
            time = format!("{elapsed:.1?}"),
        ),
    );
    if !stats.hle_calls.is_empty() {
        let calls = event!("module_start_hle_calls", "module_start: HLE calls:");
        let rows = top10(&stats.hle_calls).map(|(idx, count)| {
            event!(
                "module_start_hle_call",
                "  {count:>8}x  hle_{idx}",
                count,
                idx
            )
        });
        sink.debug(now(rt), calls.with_rows(rows));
    }
    if !stats.lv2_calls.is_empty() {
        let calls = event!("module_start_syscalls", "module_start: LV2 syscalls:");
        let rows = top10(&stats.lv2_calls).map(|(number, count)| {
            event!(
                "module_start_syscall",
                "  {count:>8}x  {call}",
                count,
                call = cellgov_log::SystemCall(number),
            )
        });
        sink.debug(now(rt), calls.with_rows(rows));
    }
    report_ipc_witness(rt, sink, &prx_info.name);
    report_sysutil_seed_witness(rt, sink, &prx_info.name, result.is_err(), stats.steps);
    report_top_pcs(rt, env, &prx_info.name, &stats.pc_hits);

    retire_module_start_unit(rt, sink, &prx_info.name, ms_unit_id, &result);
    result.map(|steps| ModuleStartOutcome::Completed { steps })
}

/// Run each module's `module_start` in order, for the boot or for a
/// spawned child. Returns the count that completed (an HLE-stubbed one
/// counts) and the modules whose `module_start` faulted.
///
/// A guest fault leaves the module un-started and the process alive:
/// the runner already tore the transient unit down (alias dropped, unit
/// Faulted and skipped). The other error kinds can leave a parked unit
/// behind, so they stop the batch.
///
/// # Errors
///
/// The first [`ModuleStartError`] other than `Faulted`.
pub(crate) fn run_module_start_batch(
    rt: &mut Runtime,
    modules: &[PrxLoadInfo],
    env: &ModuleStartEnv,
) -> Result<(usize, Vec<String>), ModuleStartError> {
    let mut completed: usize = 0;
    let mut faulted: Vec<String> = Vec::new();
    for info in modules {
        match run_module_start(rt, info, env) {
            Ok(ModuleStartOutcome::Completed { .. }) | Ok(ModuleStartOutcome::HleStubbed) => {
                completed += 1;
            }
            Ok(ModuleStartOutcome::Skipped) => {}
            Err(ModuleStartError::Faulted { module, .. }) => faulted.push(module),
            Err(e) => {
                // The error ends the run before its summary.
                crate::call_log::report_gaps(rt, env.sink.as_ref());
                return Err(e);
            }
        }
    }
    Ok((completed, faulted))
}

/// Build the transient unit that runs `ms`, tag it to the module's
/// space, alias it to its process's primary thread, and bind it to the
/// process's pid.
fn spawn_module_start_unit(
    rt: &mut Runtime,
    prx_info: &PrxLoadInfo,
    env: &ModuleStartEnv,
    ms: LoadedOpd,
) -> Result<UnitId, ModuleStartError> {
    let mut ms_state = cellgov_ppu::state::PpuState::new();
    ms_state.pc = ms.code;
    ms_state.set_gpr(2, ms.toc);
    ms_state.set_gpr(1, env.stack_pointer);
    ms_state.set_gpr(11, env.tls.kernel_context_opd());
    ms_state.set_gpr(12, env.tls.kernel_context_opd());
    ms_state.set_gpr(13, env.tls.thread_pointer());
    // LR=0 sentinel: blr from module_start jumps to PC=0. Address 0 is
    // unmapped, so the fetch there takes the instruction storage
    // interrupt, and that fault signals a return.
    ms_state.set_lr(0);
    seed_tls_thread_id(rt, env)?;

    let ms_unit_id = rt.register_unit_with(|id| {
        let mut unit = PpuExecutionUnit::new(id);
        *unit.state_mut() = ms_state;
        if let Some((pc, skip)) = env.break_pc {
            unit.set_break_pc(pc, skip);
        }
        if let Some(tap) = &env.ppu_tap {
            unit.set_tap(Rc::clone(tap));
        }
        unit.set_profile_mode(env.profile_mode);
        unit
    });
    // A child's module_start executes and faults in the child's
    // space; every memory consumer resolves through the unit's tag.
    rt.assign_unit_space(ms_unit_id, env.space)
        .map_err(|e| ModuleStartError::SpaceAssign {
            module: prx_info.name.clone(),
            unit: ms_unit_id,
            space: env.space.raw(),
            detail: e.to_string(),
        })?;
    // LV2 dispatch resolves synchronization syscalls to the process's primary
    // PPU thread through this alias. `retire_module_start_unit` removes the alias
    // after the loop.
    if !rt
        .lv2_host_mut()
        .alias_unit_to_thread_of(ms_unit_id, env.thread_owner)
    {
        return Err(ModuleStartError::AliasFailed {
            module: prx_info.name.clone(),
            unit: ms_unit_id,
            owner: env.thread_owner,
        });
    }
    // Spawned-process units are bound to their pid so process-scoped
    // dispatch (getpid, exit sweeps) attributes them correctly.
    if let Some(pid) = env.pid {
        rt.lv2_host_mut().bind_unit_process(ms_unit_id, pid);
    }
    Ok(ms_unit_id)
}

/// Counts and rings the module_start loop keeps over its steps.
struct ModuleStartStats {
    steps: usize,
    distinct_pcs: BTreeSet<u64>,
    hle_calls: BTreeMap<u32, usize>,
    lv2_calls: BTreeMap<u64, usize>,
    pc_hits: BTreeMap<u64, u64>,
    pc_ring: PcRing,
    sc_ring: SyscallRing,
    last_pc: u64,
}

impl ModuleStartStats {
    fn new(entry_pc: u64) -> Self {
        Self {
            steps: 0,
            distinct_pcs: BTreeSet::new(),
            hle_calls: BTreeMap::new(),
            lv2_calls: BTreeMap::new(),
            pc_hits: BTreeMap::new(),
            pc_ring: PcRing::new(),
            sc_ring: SyscallRing::new(),
            last_pc: entry_pc,
        }
    }

    /// Count one step, the PC it retired at, and the syscall it made.
    fn record_step(&mut self, space: AddressSpaceId, result: &ExecutionStepResult) {
        self.steps += 1;
        if let Some(pc) = result.local_diagnostics.pc {
            self.last_pc = pc;
            self.distinct_pcs.insert(pc);
            *self.pc_hits.entry(pc).or_insert(0) += 1;
            self.pc_ring.push((space, pc));
        }
        let Some(args) = &result.syscall_args else {
            return;
        };
        // [PPC-Book3 p:12 s:2.3.1] LEV = 1 invokes the hypervisor, so r11 holds no LV2 number.
        if is_hypercall(result) {
            return;
        }
        if args[0] >= 0x10000 {
            let idx = (args[0] - 0x10000) as u32;
            *self.hle_calls.entry(idx).or_insert(0) += 1;
        } else {
            *self.lv2_calls.entry(args[0]).or_insert(0) += 1;
        }
        let sc_pc = result.local_diagnostics.pc.unwrap_or(0);
        self.sc_ring.push((args[0], sc_pc));
    }

    /// Return the periodic progress event.
    fn progress(&self) -> Event {
        event!(
            "module_start_progress",
            "  module_start [{steps:>6}] {pcs} distinct PCs, {hle} HLE / {lv2} LV2 calls",
            steps = self.steps,
            pcs = self.distinct_pcs.len(),
            hle = self.hle_calls.values().sum::<usize>(),
            lv2 = self.lv2_calls.values().sum::<usize>(),
        )
    }
}

/// Sends the sink the TTY write that `unit` made in the committed step
/// `result`. `taken` is what LV2 took from the buffer.
///
/// The function reads the buffer in the space of `unit`, because a thread of
/// another process can wake and run during a child's module_start. A
/// hypercall carries no LV2 number, so the function sends no text for it.
///
/// # Errors
///
/// Returns [`ModuleStartError::SpaceMissing`] if the address space of `unit`
/// is gone.
fn echo_module_start_tty(
    rt: &Runtime,
    unit: UnitId,
    result: &ExecutionStepResult,
    taken: Vec<u8>,
    sink: &dyn BootSink,
) -> Result<(), ModuleStartError> {
    let Some(args) = &result.syscall_args else {
        return Ok(());
    };
    if is_hypercall(result) || args[0] != cellgov_ps3_abi::lv2::syscall::TTY_WRITE {
        return Ok(());
    }
    let mem = space_memory(rt, rt.unit_space(unit))?;
    let at = now_in(rt, unit, result.local_diagnostics.pc);
    let process = GuestProcess::Id(rt.lv2_host().process_of_unit(unit));
    handle_module_start_tty(args, process, unit, at, mem, taken, sink);
    Ok(())
}

/// Build the refusal for a scheduler that stopped before the module
/// returned.
fn stalled_error(
    rt: &Runtime,
    module: &str,
    e: StepError,
    stats: &ModuleStartStats,
) -> ModuleStartError {
    let reason = match e {
        StepError::NoRunnableUnit | StepError::AllBlocked => "no runnable unit".to_string(),
        StepError::MaxStepsExceeded => "step cap".to_string(),
        StepError::HypercallRefused => rt.hypervisor().refusal().map_or_else(
            || "hypercall refused".to_string(),
            |refusal| format!("hypercall refused: {refusal}"),
        ),
        other => format!("{other:?}"),
    };
    ModuleStartError::Stalled {
        module: module.to_string(),
        steps: stats.steps,
        reason,
        detail: stall_detail(rt, &stats.pc_ring, &stats.sc_ring),
    }
}

/// What a faulted step means for the module_start loop.
enum FaultDisposition {
    /// Another unit faulted; the loop continues.
    Foreign,
    /// The module_start unit returned through the LR=0 sentinel.
    Returned,
    /// The module_start unit faulted.
    Faulted(ModuleStartError),
}

/// Classify the fault `step` ended on, and report a fault that is not
/// the return sentinel.
fn classify_ms_fault(
    rt: &Runtime,
    env: &ModuleStartEnv,
    module: &str,
    ms_unit_id: UnitId,
    step: &RuntimeStep,
    fault: &cellgov_effects::FaultKind,
    stats: &ModuleStartStats,
) -> FaultDisposition {
    let sink = env.sink.as_ref();
    let fault_pc = step.result.local_diagnostics.pc.unwrap_or(0);
    let at = now_in(rt, step.unit, step.result.local_diagnostics.pc);
    let guest_code = match fault {
        cellgov_effects::FaultKind::Guest(c) => Some(*c),
        _ => None,
    };

    // The scheduler runs every runnable unit here, so a thread that a
    // module_start spawned can fault while the transient unit waits.
    // Only the transient unit's own fault decides the module_start.
    if step.unit != ms_unit_id {
        sink.error(
            at,
            event!(
                "module_start_other_unit_fault",
                "module_start: {module}: fault of unit {unit}, not of its unit \
                 {module_start_unit}\n{report}",
                module = module.to_string(),
                unit = step.unit.raw(),
                module_start_unit = ms_unit_id.raw(),
                report = fault_report(rt, env, step.unit, &step.result, fault, stats),
            ),
        );
        return FaultDisposition::Foreign;
    }

    // LR=0 sentinel guards against a corrupted call
    // target that happens to jump to PC=0 mid-run.
    let lr_at_fault = step
        .result
        .local_diagnostics
        .fault_regs
        .as_ref()
        .map(|r| r.lr)
        .unwrap_or(u64::MAX);
    let unfetchable = guest_code.and_then(cellgov_ppu::PpuFaultClass::of_code)
        == Some(cellgov_ppu::PpuFaultClass::InstructionStorage);
    if fault_pc == 0 && lr_at_fault == 0 && unfetchable {
        return FaultDisposition::Returned;
    }
    let fault_text = fault_report(rt, env, ms_unit_id, &step.result, fault, stats);
    sink.error(
        at,
        event!(
            "module_start_fault",
            "module_start {report}",
            report = fault_text.clone(),
        ),
    );
    let code_str = guest_code
        .map(|c| format!("0x{c:08x}"))
        .unwrap_or_else(|| format!("{fault:?}"));
    let raw_str = fault_word_text(rt, env.space, fault_pc);
    FaultDisposition::Faulted(ModuleStartError::Faulted {
        module: module.to_string(),
        steps: stats.steps,
        detail: format!("{code_str} at pc=0x{fault_pc:x} (raw={raw_str})\n{fault_text}"),
    })
}

/// Render `unit`'s fault with the loop's PC and syscall rings.
fn fault_report(
    rt: &Runtime,
    env: &ModuleStartEnv,
    unit: UnitId,
    result: &ExecutionStepResult,
    fault: &cellgov_effects::FaultKind,
    stats: &ModuleStartStats,
) -> String {
    let mut fault_text = format_fault(
        rt,
        unit,
        result,
        fault,
        stats.steps,
        &stats.pc_ring,
        &env.dump_mem_fault_ranges,
    );
    append_syscall_ring(&mut fault_text, &stats.sc_ring);
    fault_text
}

/// Render the instruction word at the fault PC for the report.
///
/// A space miss goes in the text, so the refusal stays `Faulted`, the
/// one refusal that the callers continue past.
fn fault_word_text(rt: &Runtime, space: AddressSpaceId, fault_pc: u64) -> String {
    let mem = match space_memory(rt, space) {
        Ok(mem) => mem,
        Err(e) => return format!("<{e}>"),
    };
    match fetch_raw_at(mem, fault_pc) {
        Some(w) => raw_word_text(w),
        None => "<unmapped>".to_string(),
    }
}

/// The ten most-hit entries of `counts`, highest count first and lowest
/// key on a tie.
fn top10<K: Ord + Copy>(counts: &BTreeMap<K, usize>) -> impl Iterator<Item = (K, usize)> + '_ {
    let ranked = ranked(counts).into_iter().take(10);
    ranked.map(|(key, count)| (*key, *count))
}

/// Report the system IPC namespace witness, as well as at bench close
/// because a module_start that stalls never reaches the step loop.
/// Counters are cumulative across every module_start so far. The
/// fields come from the same formatter as the bench-close line.
fn report_ipc_witness(rt: &Runtime, sink: &dyn BootSink, module: &str) {
    let ipc = &rt.lv2_host().observability().system_ipc_witness;
    if ipc.is_silent() {
        return;
    }
    let counters = event!(
        "system_ipc",
        "BENCH_SYSTEM_IPC_WITNESS_AT_MODULE_START: module={module} {counters}",
        module = module.to_string(),
        counters = system_ipc_fields(ipc),
    );
    sink.report(Stream::Warnings, Level::Debug, now(rt), counters);
    let keys = event!(
        "system_ipc_keys",
        "BENCH_SYSTEM_IPC_KEYS_AT_MODULE_START: {keys}",
        keys = system_ipc_keys(ipc).join(" "),
    );
    sink.report(Stream::Warnings, Level::Debug, now(rt), keys);
}

/// Report the seeded-ring stall witnesses once the cellSysutil ring is
/// seeded; the producer-fed waits these count are the declared
/// cellSysutil module_start wall.
fn report_sysutil_seed_witness(
    rt: &Runtime,
    sink: &dyn BootSink,
    module: &str,
    stalled: bool,
    steps: usize,
) {
    let host = rt.lv2_host();
    if !host.system_seed_applied(cellgov_ps3_abi::lv2::ipc::CELLSYSUTIL_SHM_IPC_KEY) {
        return;
    }
    sink.debug(
        now(rt),
        event!(
            "sysutil_seed",
            "module_start: seed witnesses: ring_wakes={ring_wakes} \
             cond0_producer_waits={producer_waits} cond_signals={signals}",
            ring_wakes = host.observability().cond_ring_wakes,
            producer_waits = host.observability().cond0_producer_waits(),
            signals = host.observability().cond_signal_dispatches,
        ),
    );
    let by_slot: Vec<String> = host
        .observability()
        .cond0_producer_waits_by_slot
        .iter()
        .map(|(slot, n)| format!("slot{slot}={n}"))
        .collect();
    if !by_slot.is_empty() {
        sink.debug(
            now(rt),
            event!(
                "sysutil_producer_waits",
                "module_start: cond0 producer waits by slot: {slots}",
                slots = by_slot.join(" "),
            ),
        );
    }
    let keyed: Vec<String> = host
        .observability()
        .cond_keyed_signal_counts
        .iter()
        .map(|(key, n)| format!("{key:#018x}={n}"))
        .collect();
    if !keyed.is_empty() {
        sink.debug(
            now(rt),
            event!(
                "sysutil_keyed_signals",
                "module_start: keyed cond signals: {keys}",
                keys = keyed.join(" "),
            ),
        );
    }
    let cond0_slot0_key = cellgov_ps3_abi::lv2::ipc::CELLSYSUTIL_COND0_IPC_KEY_BASE;
    let cond0_slot0_signals = host
        .observability()
        .cond_keyed_signal_counts
        .get(&cond0_slot0_key)
        .copied()
        .unwrap_or(0);
    let slot0_producer_waits = host
        .observability()
        .cond0_producer_waits_by_slot
        .get(&0)
        .copied()
        .unwrap_or(0);
    let counters = event!(
        "sysutil_seed_counters",
        "BENCH_CELLSYSUTIL_SEED_WITNESS: module={module} stalled={stalled} steps={steps} \
         ring_wakes={ring_wakes} cond0_producer_waits={producer_waits} \
         slot0_producer_waits={slot0_producer_waits} cond_signals={signals} \
         cond0_slot0_signals={slot0_signals}",
        module = module.to_string(),
        stalled = u8::from(stalled),
        steps,
        ring_wakes = host.observability().cond_ring_wakes,
        producer_waits = host.observability().cond0_producer_waits(),
        slot0_producer_waits,
        signals = host.observability().cond_signal_dispatches,
        slot0_signals = cond0_slot0_signals,
    );
    sink.report(Stream::Warnings, Level::Debug, now(rt), counters);
}

/// Note the twenty most-hit PCs with their instruction words.
///
/// The function reports a space miss as an error and skips the disassembly.
/// The miss does not change the module's result.
fn report_top_pcs(rt: &Runtime, env: &ModuleStartEnv, module: &str, pc_hits: &BTreeMap<u64, u64>) {
    if pc_hits.is_empty() {
        return;
    }
    let sink = env.sink.as_ref();
    let mem = match space_memory(rt, env.space) {
        Ok(mem) => mem,
        Err(e) => {
            let refused = event!(
                "module_start_no_top_pcs",
                "module_start: {module}: no top PCs: {error}",
                module = module.to_string(),
                error = e.to_string(),
            );
            return sink.error(now(rt), refused);
        }
    };
    let rows = ranked(pc_hits).into_iter().take(20).map(|(pc, count)| {
        let (raw, disasm) = raw_and_mnemonic(mem, *pc);
        event!(
            "module_start_top_pc",
            "  {count:>10}x  PC=0x{pc:08x}  raw={raw}  {disasm}",
            count = *count,
            pc = *pc,
            raw,
            disasm,
        )
    });
    let hottest = event!(
        "module_start_top_pcs",
        "module_start: top PCs by hit count:"
    );
    sink.debug(now(rt), hottest.with_rows(rows));
}

/// Drop the transient unit's thread alias, and check in debug builds
/// that the unit no longer runs.
fn retire_module_start_unit(
    rt: &mut Runtime,
    sink: &dyn BootSink,
    module: &str,
    ms_unit_id: UnitId,
    result: &Result<usize, ModuleStartError>,
) {
    // After the drop, a syscall against this retired UnitId gets ESRCH.
    // The transient unit stays in the registry as Faulted.
    if !rt.lv2_host_mut().drop_ppu_thread_alias(ms_unit_id) {
        sink.error(
            now(rt),
            event!(
                "module_start_alias_missing",
                "module_start: {module}: unit {unit} has no thread alias",
                module = module.to_string(),
                unit = ms_unit_id.raw(),
            ),
        );
    }

    // A runnable transient unit would resume module_start code under a
    // dropped alias. The check covers only this unit: a `module_start`
    // can leave PPU threads of its own running. It applies only where
    // the caller continues; the other errors stop the unit mid-execution.
    let caller_continues = matches!(result, Ok(_) | Err(ModuleStartError::Faulted { .. }));
    debug_assert!(
        !caller_continues
            || rt.registry().effective_status(ms_unit_id)
                != Some(cellgov_exec::UnitStatus::Runnable),
        "module_start {module} left its own transient unit ({ms_unit_id:?}) runnable",
    );
}

fn handle_module_start_tty(
    args: &[u64; 9],
    process: GuestProcess,
    unit: UnitId,
    at: Place,
    mem: &cellgov_mem::GuestMemory,
    taken: Vec<u8>,
    sink: &dyn BootSink,
) {
    match classify_tty_capture(args, mem) {
        TtyCaptureDecision::InBounds { fd, bytes, .. } => {
            let bytes = tty_text(taken, bytes);
            let stream = GuestStream::Tty {
                process,
                unit: Some(unit),
                channel: fd,
            };
            sink.guest_text(stream, &bytes);
        }
        TtyCaptureDecision::Oob { buf, len, reason } => {
            sink.warn(
                at,
                event!(
                    "module_start_tty_dropped",
                    "module_start: TTY dropped, buf=0x{buf:x}+0x{len:x}: {reason}",
                    buf,
                    len,
                    reason = reason.to_string(),
                ),
            );
        }
    }
}

#[cfg(test)]
#[path = "tests/module_start_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/module_start_tty_tests.rs"]
mod tty_tests;

#[cfg(test)]
#[path = "tests/module_start_calls_tests.rs"]
mod calls_tests;

#[cfg(test)]
#[path = "tests/module_start_refused_call_tests.rs"]
mod refused_call_tests;

#[cfg(test)]
#[path = "tests/module_start_witness_tests.rs"]
mod witness_tests;

#[cfg(test)]
#[path = "tests/module_start_override_tests.rs"]
mod override_tests;

#[cfg(test)]
#[path = "tests/module_start_return_tests.rs"]
mod return_tests;

#[cfg(test)]
#[path = "tests/module_start_profile_tests.rs"]
mod profile_tests;
