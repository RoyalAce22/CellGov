//! Renders the stepper's PC and syscall rings into a report.

use cellgov_core::Runtime;
use cellgov_log::{CellError, SystemCall};

use crate::step_loop::{PcRing, SyscallRing};

use super::exit::ProcessExitInfo;
use super::{format_hle_idx, raw_and_mnemonic, space_tag};

pub(crate) fn append_pc_ring_with_decode(out: &mut String, rt: &Runtime, pc_ring: &PcRing) {
    let filled = pc_ring.filled();
    if filled == 0 {
        return;
    }
    out.push_str(&format!("\n  last {filled} PCs:"));
    for (space, pc) in pc_ring.iter() {
        let (raw, name) = match rt.space_memory(space) {
            // A unit that stepped executes in a live space; a miss is
            // runtime-state corruption and is named, not blanked.
            Err(e) => (
                format!("<space {} missing: {e}>", space.raw()),
                String::new(),
            ),
            Ok(mem) => raw_and_mnemonic(mem, pc),
        };
        out.push_str(&format!(
            "\n    0x{pc:08x}  raw={raw}  {name}{}",
            space_tag(space)
        ));
    }
}

pub(crate) fn append_pc_ring_terse(out: &mut String, pc_ring: &PcRing) {
    let filled = pc_ring.filled();
    if filled == 0 {
        return;
    }
    out.push_str(&format!("\n  last {filled} PCs:"));
    for (space, pc) in pc_ring.iter() {
        out.push_str(&format!("\n    0x{pc:08x}{}", space_tag(space)));
    }
}

pub(crate) fn append_syscall_ring(out: &mut String, syscall_ring: &SyscallRing) {
    let filled = syscall_ring.filled();
    if filled == 0 {
        return;
    }
    out.push_str(&format!("\n  last {filled} syscalls:"));
    for (nr, pc) in syscall_ring.iter() {
        if nr >= 0x10000 {
            let idx = (nr - 0x10000) as u32;
            let name = format_hle_idx(idx);
            out.push_str(&format!("\n    HLE {name} at 0x{pc:08x}"));
        } else {
            out.push_str(&format!("\n    LV2 {} at 0x{pc:08x}", SystemCall(nr)));
        }
    }
}

pub(crate) fn append_orphan_exit_info(
    diagnostic: &mut String,
    last_exit: Option<&ProcessExitInfo>,
) {
    let Some(exit) = last_exit else {
        return;
    };
    diagnostic.push_str(&format!(
        "\n  earlier exit: code={} PC=0x{:08x}",
        CellError(exit.code),
        exit.call_pc,
    ));
}

#[cfg(test)]
#[path = "tests/rings_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/rings_names_tests.rs"]
mod names_tests;
