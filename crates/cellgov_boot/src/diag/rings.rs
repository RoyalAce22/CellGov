//! Renders the stepper's PC ring and an earlier exit into a report.

use cellgov_core::Runtime;
use cellgov_log::CellError;

use crate::step_loop::PcRing;

use super::exit::ProcessExitInfo;
use super::{raw_and_mnemonic, space_tag};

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
