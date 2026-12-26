//! The stop of a kernel run at the fault of a unit that is no hardware
//! thread.

use cellgov_spu::SpuExecutionUnit;

use super::*;
use crate::kernel::from_entry::{run_started_kernel, start_kernel};

/// The address where the SPU starts and where its truncated local store ends.
const SPU_PC: u32 = 0x40;

#[test]
fn an_spu_fault_stops_the_run_and_names_the_unit_and_its_pc() {
    let (mut rt, threads) = start_kernel(&kernel_elf(&[B_SELF]), "4.93", 50).unwrap();
    let spu = rt.register_unit_with(|id| {
        let mut unit = SpuExecutionUnit::new(id);
        unit.state_mut().pc = SPU_PC;
        unit.state_mut().ls.truncate(SPU_PC as usize);
        unit
    });
    let run = run_started_kernel(&mut rt, "4.93", threads);
    let KernelRunStop::UnitFault { unit, pc, .. } = run.stop else {
        panic!("the run stopped at {:?}", run.stop);
    };
    assert_eq!((unit, pc), (spu, Some(u64::from(SPU_PC))));
}
