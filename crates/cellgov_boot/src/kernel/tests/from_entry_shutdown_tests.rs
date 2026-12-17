//! A run from the kernel's entry that ends at the partition's shutdown.

use cellgov_ps3_abi::lv1::call::SHUTDOWN_LOGICAL_PARTITION;

use super::page_table::{hypercall, li, send_r8};
use super::*;

const MARK: u32 = 0x5D07;

/// The command that the program puts in r3 for the shutdown. It is not 0,
/// which the console send before it leaves in r3, and not the r4 of that
/// send, so only a read of the command from r3 gives it back.
const COMMAND: u32 = 0x0C0D;

#[test]
fn a_shutdown_ends_the_run_at_its_sc_with_the_command_and_keeps_the_earlier_console_bytes() {
    let mut code = vec![li(8, MARK)];
    code.extend(send_r8());
    code.push(li(3, COMMAND));
    let at = code.len() + 1;
    code.extend(hypercall(SHUTDOWN_LOGICAL_PARTITION));
    code.extend([li(8, 0), B_SELF]);
    let sc = ENTRY + 4 * at as u64;

    let run = run_kernel_from_entry(&kernel_elf(&code), "4.93", 10_000).unwrap();

    assert_eq!(
        run.stop,
        KernelRunStop::Refused(HypercallRefusal::PartitionShutdown {
            unit: UnitId::new(0),
            pc: sc,
            command: u64::from(COMMAND),
        })
    );
    assert_eq!(run.console, u64::from(MARK).to_be_bytes().to_vec());
    // The caller gets no return, so its pc stays on the `sc`.
    assert_eq!(run.thread0.map(|t| t.pc), Some(sc));
}
