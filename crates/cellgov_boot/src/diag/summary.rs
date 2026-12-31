//! End-of-run tallies, reported to the caller's sink.

use cellgov_core::{AddressSpaceId, Runtime};

use super::{format_hle_idx, ranked, raw_and_mnemonic, space_tag};
use crate::BootSink;

/// Which HLE imports the run called, and how often.
pub fn report_hle_summary(hle_calls: &std::collections::BTreeMap<u32, usize>, sink: &dyn BootSink) {
    let called_count = hle_calls.len();
    if called_count == 0 {
        return;
    }
    sink.note(&format!(
        "hle_imports: {called_count} called (no binder; routed to LV2 Unsupported)"
    ));
    let rows = hle_calls.iter();
    sink.debug_block(
        "hle_imports: calls by import:",
        rows.map(|(idx, count)| format!("  {}: {count}x", format_hle_idx(*idx))),
    );
}

/// Which instruction variants the run retired, most frequent first.
pub fn report_insn_coverage(
    insn_coverage: &std::collections::BTreeMap<&'static str, usize>,
    sink: &dyn BootSink,
) {
    if insn_coverage.is_empty() {
        sink.debug("instruction_coverage: none");
        return;
    }
    let sorted = ranked(insn_coverage);
    sink.debug_block(
        &format!("instruction_coverage: {} variants executed", sorted.len()),
        sorted
            .iter()
            .map(|(name, count)| format!("  {name}: {count}x")),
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
        sink.debug("shadow: no fetches recorded");
        return;
    }
    let hit_pct = (total_hits as f64 / total as f64) * 100.0;
    let active = per_unit.len();
    let header = format!(
        "shadow: {total_hits}/{total} via shadow ({hit_pct:.1}%), {total_misses} decode-on-fetch ({active} active / {total_units} registered)"
    );
    // The total is the row of a single unit.
    let rows = per_unit.iter().filter(|_| active > 1);
    sink.debug_block(
        &header,
        rows.map(|(unit_id, h, m)| {
            let t = h + m;
            let pct = (*h as f64 / t as f64) * 100.0;
            format!("  unit {unit_id}: {h}/{t} via shadow ({pct:.1}%), {m} decode-on-fetch")
        }),
    );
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
        format!(
            "  {count:>10}x  PC=0x{pc:08x}  raw={raw}  {disasm}{}",
            space_tag(space)
        )
    });
    sink.debug_block("top_pcs_by_hit_count:", rows);
}
