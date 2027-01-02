//! `cellgov scenario dump`.

use cellgov_diag::CallNumber;
use cellgov_log::call_name;
use cellgov_testkit::runner::ScenarioResult;
use cellgov_trace::{TraceReader, TracedSyscallDisposition};

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, Reads, ReadsGlobals};
use crate::cli::reference::Examples;
use crate::cli::scenarios::{run_scenario, SCENARIOS};

pub(super) const EXAMPLES: Examples = Examples {
    path: "scenario dump",
    lines: &["cellgov scenario dump dma"],
};

/// `cellgov scenario dump`
#[derive(Debug, clap::Args)]
pub(crate) struct DumpArgs {
    /// Scenario name.
    #[arg(value_name = "NAME")]
    pub name: String,
}

impl ReadsGlobals for DumpArgs {
    fn globals_read(&self) -> GlobalsRead {
        GlobalsRead {
            vfs_root: Reads::No,
            format: Reads::No,
            quiet: Reads::No,
            verbose: Reads::No,
            force_ansi: Reads::No,
        }
    }
}

pub(super) fn run(args: &DumpArgs, _globals: &Globals) -> Result<CommandExitCode, CommandError> {
    let name = &args.name;
    match run_scenario(name) {
        Some((_label, result)) => {
            dump_trace(&result)?;
            Ok(CommandExitCode::SUCCESS)
        }
        None => Err(CommandError::failed(format!(
            "unknown scenario: {name}\navailable: {}",
            SCENARIOS.join(", ")
        ))),
    }
}

/// The name and the number of the call in a record of an entered system call.
fn entered_call(number: u64, disposition: TracedSyscallDisposition) -> String {
    call_name(match disposition {
        TracedSyscallDisposition::Hypercall => CallNumber::Hypercall(number),
        _ => CallNumber::System(number),
    })
}

fn dump_trace(result: &ScenarioResult) -> Result<(), CommandError> {
    use cellgov_trace::{
        TraceRecord, TracedBlockReason, TracedInvariantBreakReason, TracedWakeReason,
    };

    let mut count = 0usize;
    for (i, rec) in TraceReader::new(&result.trace_bytes).enumerate() {
        let rec = rec.map_err(|error| {
            CommandError::failed(format!(
                "trace decode failed at record index {i}: {error:?}"
            ))
        })?;
        count = i + 1;
        match rec {
            TraceRecord::RunIdentity {
                format_version,
                firmware,
                game,
                overrides,
            } => {
                println!(
                    "{i:4}  RunIdentity        format_version={format_version} \
                     firmware=0x{firmware:016x} game=0x{game:016x} \
                     overrides=0x{overrides:016x}"
                );
            }
            TraceRecord::UnitScheduled {
                unit,
                granted_budget,
                time,
                epoch,
            } => {
                println!(
                    "{i:4}  UnitScheduled      unit={} budget={} time={} epoch={}",
                    unit.raw(),
                    granted_budget.raw(),
                    time.raw(),
                    epoch.raw()
                );
            }
            TraceRecord::StepCompleted {
                unit,
                yield_reason,
                consumed_cost,
                time_after,
            } => {
                println!(
                    "{i:4}  StepCompleted      unit={} yield={:?} consumed={} time_after={}",
                    unit.raw(),
                    yield_reason,
                    consumed_cost.raw(),
                    time_after.raw()
                );
            }
            TraceRecord::EffectEmitted {
                unit,
                sequence,
                kind,
            } => {
                println!(
                    "{i:4}  EffectEmitted      unit={} seq={} kind={:?}",
                    unit.raw(),
                    sequence,
                    kind
                );
            }
            TraceRecord::CommitApplied {
                unit,
                writes_committed,
                effects_deferred,
                fault_discarded,
                epoch_after,
            } => {
                println!(
                    "{i:4}  CommitApplied      unit={} writes={} deferred={} fault={} epoch_after={}",
                    unit.raw(),
                    writes_committed,
                    effects_deferred,
                    fault_discarded,
                    epoch_after.raw()
                );
            }
            TraceRecord::StateHashCheckpoint { kind, hash } => {
                println!(
                    "{i:4}  StateHashCheckpoint kind={:?} hash=0x{:016x}",
                    kind,
                    hash.raw()
                );
            }
            TraceRecord::UnitBlocked { unit, reason } => {
                let reason_str = match reason {
                    TracedBlockReason::WaitOnEvent => "WaitOnEvent",
                    TracedBlockReason::MailboxEmpty => "MailboxEmpty",
                    TracedBlockReason::DmaWait => "DmaWait",
                    TracedBlockReason::OutboundMailboxFull => "OutboundMailboxFull",
                    TracedBlockReason::SignalEmpty => "SignalEmpty",
                    TracedBlockReason::AtomicStatusEmpty => "AtomicStatusEmpty",
                    TracedBlockReason::EventWait => "EventWait",
                };
                println!(
                    "{i:4}  UnitBlocked        unit={} reason={}",
                    unit.raw(),
                    reason_str
                );
            }
            TraceRecord::UnitWoken { unit, reason } => {
                let reason_str = match reason {
                    TracedWakeReason::WakeEffect => "WakeEffect",
                    TracedWakeReason::DmaCompletion => "DmaCompletion",
                    TracedWakeReason::Timer => "Timer",
                };
                println!(
                    "{i:4}  UnitWoken          unit={} reason={}",
                    unit.raw(),
                    reason_str
                );
            }
            TraceRecord::PpuStateHash { step, pc, hash } => {
                println!(
                    "{i:4}  PpuStateHash       step={step} pc=0x{pc:x} hash=0x{:x}",
                    hash.raw()
                );
            }
            TraceRecord::PpuStateFull { step, pc, .. } => {
                println!("{i:4}  PpuStateFull       step={step} pc=0x{pc:x} (window capture)");
            }
            TraceRecord::HostInvariantBreak { reason } => {
                let reason_str = match reason {
                    TracedInvariantBreakReason::Unspecified => "Unspecified",
                };
                println!("{i:4}  HostInvariantBreak reason={reason_str}");
            }
            TraceRecord::SyscallEntered {
                unit,
                num,
                args,
                disposition,
            } => {
                let disposition_str = match disposition {
                    TracedSyscallDisposition::Implemented => "Implemented",
                    TracedSyscallDisposition::Unsupported => "Unsupported",
                    TracedSyscallDisposition::UnresolvedImport => "UnresolvedImport",
                    TracedSyscallDisposition::Malformed => "Malformed",
                    TracedSyscallDisposition::Hypercall => "Hypercall",
                    TracedSyscallDisposition::TimerFastPath => "TimerFastPath",
                    TracedSyscallDisposition::NoSuchSyscall => "NoSuchSyscall",
                };
                let call = entered_call(num, disposition);
                println!(
                    "{i:4}  SyscallEntered     unit={} call={call} disposition={disposition_str} \
                     args=[0x{:x},0x{:x},0x{:x},0x{:x},0x{:x},0x{:x},0x{:x},0x{:x}]",
                    unit.raw(),
                    args[0],
                    args[1],
                    args[2],
                    args[3],
                    args[4],
                    args[5],
                    args[6],
                    args[7],
                );
            }
            TraceRecord::ReservedRegionRead {
                unit,
                step,
                addr,
                len,
                hits,
            } => {
                println!(
                    "{i:4}  ReservedRegionRead unit={} step={step} addr=0x{addr:x} len={len} hits={hits}",
                    unit.raw(),
                );
            }
            TraceRecord::SyscallReturned { unit, code, time } => {
                println!(
                    "{i:4}  SyscallReturned    unit={} code=0x{code:x} time={}",
                    unit.raw(),
                    time.raw()
                );
            }
            TraceRecord::HostWrite {
                writer,
                space,
                addr,
                len,
                reservations_cleared,
            } => {
                println!(
                    "{i:4}  HostWrite          writer={writer:?} space={space} \
                     addr=0x{addr:x} len={len} cleared={reservations_cleared}"
                );
            }
            TraceRecord::StateHashScheme {
                ppu,
                checkpoint,
                spu,
            } => {
                println!(
                    "{i:4}  StateHashScheme    ppu=0x{ppu:016x} checkpoint=0x{checkpoint:016x} \
                     spu=0x{spu:016x}"
                );
            }
            TraceRecord::UnitStopped { unit, status, npc } => {
                println!(
                    "{i:4}  UnitStopped        unit={} status=0x{status:08x} npc=0x{npc:05x}",
                    unit.raw()
                );
            }
            TraceRecord::Barrier { unit, pc, kind } => {
                println!(
                    "{i:4}  Barrier            unit={} pc=0x{pc:016x} kind={kind:?}",
                    unit.raw()
                );
            }
            TraceRecord::SpuStateHash {
                unit,
                step,
                pc,
                hash,
            } => {
                println!(
                    "{i:4}  SpuStateHash       unit={} step={step} pc=0x{pc:x} hash=0x{:x}",
                    unit.raw(),
                    hash.raw()
                );
            }
            TraceRecord::SpuStateFull { unit, step, pc, .. } => {
                println!(
                    "{i:4}  SpuStateFull       unit={} step={step} pc=0x{pc:x} (window capture)",
                    unit.raw()
                );
            }
            TraceRecord::SpuRegisters {
                unit, step, first, ..
            } => {
                println!(
                    "{i:4}  SpuRegisters       unit={} step={step} first=r{first} (window capture)",
                    unit.raw()
                );
            }
            TraceRecord::UnsyncedCodeFetch {
                unit,
                pc,
                space,
                line,
                writer,
                store_step,
                sequence,
                patch_class,
            } => {
                println!(
                    "{i:4}  UnsyncedCodeFetch  unit={} pc=0x{pc:016x} space={space} line=0x{line:016x} writer={} store_step={store_step} sequence=0b{sequence:03b} patch_class={patch_class}",
                    unit.raw(),
                    writer.raw()
                );
            }
            TraceRecord::InterruptDelivered {
                unit,
                vector,
                srr0,
                srr1,
                thread,
                time,
            } => {
                let thread = thread.map_or_else(|| "-".to_owned(), |t| t.to_string());
                println!(
                    "{i:4}  InterruptDelivered unit={} vector=0x{vector:x} srr0=0x{srr0:016x} \
                     srr1=0x{srr1:016x} thread={thread} time={}",
                    unit.raw(),
                    time.raw()
                );
            }
            TraceRecord::HypercallEntered {
                unit,
                number,
                args,
                pc,
                thread,
                disposition,
                time,
            } => {
                let thread = thread.map_or_else(|| "-".to_owned(), |t| t.to_string());
                let call = call_name(CallNumber::Hypercall(number));
                println!(
                    "{i:4}  HypercallEntered   unit={} call={call} pc=0x{pc:016x} \
                     thread={thread} disposition={disposition:?} time={} \
                     args=[0x{:x},0x{:x},0x{:x},0x{:x},0x{:x},0x{:x},0x{:x},0x{:x}]",
                    unit.raw(),
                    time.raw(),
                    args[0],
                    args[1],
                    args[2],
                    args[3],
                    args[4],
                    args[5],
                    args[6],
                    args[7],
                );
            }
            TraceRecord::HypercallReturned {
                unit,
                status,
                outputs,
                written,
                untimed,
                time,
            } => {
                let shown = &outputs[..usize::from(written).min(outputs.len())];
                println!(
                    "{i:4}  HypercallReturned  unit={} status=0x{status:x} outputs={shown:x?} \
                     untimed={untimed} time={}",
                    unit.raw(),
                    time.raw()
                );
            }
            TraceRecord::HypervisorConsole {
                unit,
                console,
                len,
                bytes,
            } => {
                let text = bytes[..usize::from(len).min(bytes.len())].escape_ascii();
                println!(
                    "{i:4}  HypervisorConsole  unit={} console={console} text=\"{text}\"",
                    unit.raw()
                );
            }
        }
    }
    println!("--- {count} records total ---");
    Ok(())
}

#[cfg(test)]
#[path = "tests/dump_tests.rs"]
mod tests;
