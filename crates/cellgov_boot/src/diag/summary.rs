//! End-of-run tallies, reported to the caller's sink.

use cellgov_core::{AddressSpaceId, Runtime};

use cellgov_diag::{event, Place};

use super::{format_hle_idx, ranked, raw_and_mnemonic, space_tag};
use crate::{now, BootSink};

/// Which HLE imports the run that stopped `at` called, and how often.
pub fn report_hle_summary(
    at: Place,
    hle_calls: &std::collections::BTreeMap<u32, usize>,
    sink: &dyn BootSink,
) {
    let called = hle_calls.len();
    if called == 0 {
        return;
    }
    sink.note(
        at,
        event!(
            "hle_imports",
            "hle_imports: {called} called (no binder; routed to LV2 Unsupported)",
            called,
        ),
    );
    let rows = hle_calls.iter().map(|(idx, count)| {
        event!(
            "hle_import",
            "  {import}: {count}x",
            import = format_hle_idx(*idx),
            count = *count,
        )
    });
    sink.debug(
        at,
        event!("hle_import_calls", "hle_imports: calls by import:").with_rows(rows),
    );
}

/// Which instruction variants the run that stopped `at` retired, most frequent
/// first.
pub fn report_insn_coverage(
    at: Place,
    insn_coverage: &std::collections::BTreeMap<&'static str, usize>,
    sink: &dyn BootSink,
) {
    if insn_coverage.is_empty() {
        sink.debug(
            at,
            event!("instruction_coverage", "instruction_coverage: none"),
        );
        return;
    }
    let sorted = ranked(insn_coverage);
    let rows = sorted.iter().map(|(name, count)| {
        event!(
            "instruction",
            "  {name}: {count}x",
            name = **name,
            count = **count,
        )
    });
    sink.debug(
        at,
        event!(
            "instruction_coverage",
            "instruction_coverage: {variants} variants executed",
            variants = sorted.len(),
        )
        .with_rows(rows),
    );
}

/// Predecode-shadow hit rate, per unit and in total.
///
/// A rising per-unit miss count means its fetches moved outside the
/// shadowed region (PRX bodies above 0x10000000).
pub fn report_shadow_stats(rt: &mut Runtime, sink: &dyn BootSink) {
    let mut per_unit: Vec<(u64, u64, u64)> = Vec::new();
    let mut total_hits = 0u64;
    let mut total_misses = 0u64;
    let mut total_units = 0usize;
    for (id, unit) in rt.units_mut() {
        total_units += 1;
        let (h, m) = unit.shadow_stats();
        if h + m == 0 {
            continue;
        }
        per_unit.push((id.raw(), h, m));
        total_hits += h;
        total_misses += m;
    }
    let total = total_hits + total_misses;
    if total == 0 {
        sink.debug(now(rt), event!("shadow", "shadow: no fetches recorded"));
        return;
    }
    let percent = |hits: u64, total: u64| (hits as f64 / total as f64) * 100.0;
    let active = per_unit.len();
    let summary = event!(
        "shadow",
        "shadow: {hits}/{total} via shadow ({percent:.1}%), {misses} decode-on-fetch \
         ({active} active / {registered} registered)",
        hits = total_hits,
        total,
        percent = percent(total_hits, total),
        misses = total_misses,
        active,
        registered = total_units,
    );
    // The total is the row of a single unit.
    let rows = per_unit.iter().filter(|_| active > 1);
    let rows = rows.map(|&(unit, hits, misses)| {
        event!(
            "shadow_unit",
            "  unit {unit}: {hits}/{total} via shadow ({percent:.1}%), {misses} decode-on-fetch",
            unit,
            hits,
            total = hits + misses,
            percent = percent(hits, hits + misses),
            misses,
        )
    });
    sink.debug(now(rt), summary.with_rows(rows));
}

/// The twenty hottest PCs of the run, with the instruction at each.
pub fn report_top_pcs(
    rt: &Runtime,
    pc_hits: &std::collections::BTreeMap<(AddressSpaceId, u64), u64>,
    sink: &dyn BootSink,
) {
    if pc_hits.is_empty() {
        return;
    }
    let rows = ranked(pc_hits).into_iter().take(20).map(|(key, count)| {
        let (space, pc) = *key;
        let (raw, disasm) = match rt.space_memory(space) {
            // A unit that stepped executes in a live space; a miss here
            // is runtime-state corruption and is named, not blanked.
            Err(e) => (
                format!("<space {} missing: {e}>", space.raw()),
                String::new(),
            ),
            Ok(mem) => raw_and_mnemonic(mem, pc),
        };
        event!(
            "top_pc",
            "  {count:>10}x  PC=0x{pc:08x}  raw={raw}  {disasm}{space}",
            count = *count,
            pc,
            raw,
            disasm,
            space = space_tag(space),
        )
    });
    sink.debug(
        now(rt),
        event!("top_pcs", "top_pcs_by_hit_count:").with_rows(rows),
    );
}
