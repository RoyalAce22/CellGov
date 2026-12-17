use cellgov_event::UnitId;
use cellgov_ps3_abi::lv1::call::SHUTDOWN_LOGICAL_PARTITION;
use cellgov_ps3_abi::lv1::partition::SHUTDOWN_COMMAND_KERNEL;
use cellgov_time::GuestTicks;

use crate::{HypercallDisposition, HypercallRefusal, HypercallRequest, Hypervisor};

/// The address of the 4.93 kernel's `sc` for hypercall 44
/// [OFW-4.93 lv2_kernel a:0x8000000000261630].
const KERNEL_SHUTDOWN_PC: u64 = 0x8000_0000_0026_1630;

fn request(command: u64) -> HypercallRequest {
    HypercallRequest {
        unit: UnitId::new(1),
        number: SHUTDOWN_LOGICAL_PARTITION,
        inputs: [command, 7, 7, 7, 7, 7, 7, 7],
        pc: KERNEL_SHUTDOWN_PC,
        lr: 0,
        thread: Some(0),
        problem_state: false,
        tick: GuestTicks::new(5),
        time_base: 0,
    }
}

#[test]
fn a_shutdown_with_any_command_ends_the_run_with_that_command() {
    // lv1 keeps the command and does not check it
    // [OFW-4.93 lv1 a:0x2CBD58-0x2CBD74].
    for command in [SHUTDOWN_COMMAND_KERNEL, 1, 2, u64::MAX] {
        let mut hv = Hypervisor::new();
        hv.set_firmware("4.93");
        let before = hv.sync_term();
        let expected = HypercallRefusal::PartitionShutdown {
            unit: UnitId::new(1),
            pc: KERNEL_SHUTDOWN_PC,
            command,
        };
        assert_eq!(
            hv.dispatch(&request(command)),
            HypercallDisposition::Refused(expected),
            "{command:#x}"
        );
        assert_eq!(hv.refusal(), Some(expected), "{command:#x}");
        assert_eq!(expected.number(), Some(SHUTDOWN_LOGICAL_PARTITION));
        assert!(hv.witnesses().is_empty(), "{command:#x}");
        assert_eq!(hv.sync_term(), before, "{command:#x}");
    }
}
