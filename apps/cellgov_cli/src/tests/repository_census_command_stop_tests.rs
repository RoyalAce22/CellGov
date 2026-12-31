//! A census stop at a GPU command that CellGov does not run names the command.

use cellgov_core::{GpuCommandStop, RefusedGpuCommand};

use super::*;

#[test]
fn a_refused_gpu_command_stop_names_the_context_the_offset_and_the_reason() {
    let stop = KernelRunStop::GpuCommand(RefusedGpuCommand {
        slot: 1,
        get: 0x40,
        stop: GpuCommandStop::NestedCall,
    });
    assert_eq!(
        stop_text(&stop),
        "a refused GPU command: GPU context 1 at offset 0x40: a CALL inside a subroutine"
    );
}
