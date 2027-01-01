//! Reports unsupported syscalls with data from the LV2 archive as one JSON line.

use cellgov_archive::parse;
use cellgov_core::Runtime;
use cellgov_diag::{Gap, System};
use cellgov_log::gap_line;
use cellgov_lv2_archive::{
    caller_rows, census_class_label, gate_rows, name_rows, takes_caller_evidence,
    unmodelled_syscalls, UnmodelledSyscall, CALLER, CAPABILITY_GATE, NAME,
};
use serde::Serialize;

use crate::boot_log::{out_line, Level};

const NAME_TSV: &str = include_str!("../../../../../docs/reference/lv2/tables/name.tsv");
const GATE_TSV: &str = include_str!("../../../../../docs/reference/lv2/tables/gate.tsv");
const CALLER_TSV: &str = include_str!("../../../../../docs/reference/lv2/tables/caller.tsv");

#[derive(Serialize)]
struct Name<'a> {
    name: &'a str,
    source: &'a str,
    reference: Option<&'a str>,
}

#[derive(Serialize)]
struct Gate<'a> {
    state: &'a str,
    reads: Option<&'a str>,
    fail_errno: Option<u32>,
    fail_errno_name: Option<&'static str>,
}

#[derive(Serialize)]
struct CallerEvidence<'a> {
    module: &'a str,
    sites: &'a [u64],
}

#[derive(Serialize)]
struct ReportRow<'a> {
    ordinal: u64,
    hits: u64,
    names: Vec<Name<'a>>,
    census: &'static str,
    gate: Option<Gate<'a>>,
    caller_evidence: Vec<CallerEvidence<'a>>,
}

impl<'a> From<UnmodelledSyscall<'a>> for ReportRow<'a> {
    fn from(row: UnmodelledSyscall<'a>) -> Self {
        ReportRow {
            ordinal: row.ordinal,
            hits: row.hits,
            names: row
                .names
                .into_iter()
                .map(|name| Name {
                    name: &name.name,
                    source: name.source.label(),
                    reference: name.reference.as_deref(),
                })
                .collect(),
            census: census_class_label(row.census),
            gate: row.gate.map(|gate| Gate {
                state: gate.state.label(),
                reads: gate.reads.as_deref(),
                fail_errno: gate.fail_errno,
                fail_errno_name: gate
                    .fail_errno
                    .and_then(|code| cellgov_log::CellError(code).name()),
            }),
            caller_evidence: row
                .callers
                .into_iter()
                .map(|caller| CallerEvidence {
                    module: &caller.module,
                    sites: &caller.sites,
                })
                .collect(),
        }
    }
}

/// The warning that names each system call of `rows`, by its number if no
/// source names it.
fn summary_line(rows: &[ReportRow<'_>]) -> String {
    let calls: Vec<String> = rows
        .iter()
        .map(|row| match row.names.first() {
            Some(name) => format!("{} {}", row.ordinal, name.name),
            None => row.ordinal.to_string(),
        })
        .collect();
    const CALLS: Gap = Gap::not_modelled(System::Lv2, "these system calls");
    format!("{}: {}", gap_line(&CALLS), calls.join(", "))
}

pub(super) fn print(rt: &Runtime) {
    let unsupported = &rt.lv2_host().observability().unsupported_syscalls;
    // The gate table spans several megabytes.
    if unsupported.is_empty() {
        return;
    }
    let pup = rt
        .lv2_host()
        .firmware_identity()
        .map(|identity| &identity.pup_sha256_bytes);
    // The caller table is the archive's largest; `print` parses it only
    // for a run whose PUP takes caller evidence.
    let callers = if takes_caller_evidence(pup) {
        parse(&CALLER, CALLER_TSV).and_then(|table| caller_rows(&table))
    } else {
        Ok(Vec::new())
    };
    let gates = parse(&CAPABILITY_GATE, GATE_TSV).and_then(|table| gate_rows(&table));
    let (Ok(names), Ok(gates), Ok(callers)) = (parse(&NAME, NAME_TSV), gates, callers) else {
        debug_assert!(false, "committed LV2 report archives must parse");
        crate::boot_log::warn_line(
            "unmodelled_syscall_report_error: committed LV2 archive did not parse",
        );
        return;
    };
    let names = name_rows(&names);
    let unsupported = unsupported
        .iter()
        .map(|(&ordinal, witness)| (ordinal, witness.hits));
    let rows: Vec<ReportRow<'_>> = unmodelled_syscalls(unsupported, pup, &names, &gates, &callers)
        .into_iter()
        .map(ReportRow::from)
        .collect();
    if !rows.is_empty() {
        match serde_json::to_string(&rows) {
            Ok(json) => {
                out_line(Level::Debug, &format!("unmodelled_syscall_report: {json}"));
                out_line(Level::Warn, &summary_line(&rows));
            }
            Err(error) => {
                debug_assert!(
                    false,
                    "unmodelled syscall report serialization failed: {error}"
                );
                crate::boot_log::warn_line(&format!("unmodelled_syscall_report_error: {error}"));
            }
        }
    }
}

#[cfg(test)]
#[path = "tests/unmodelled_tests.rs"]
mod tests;
