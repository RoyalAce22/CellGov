//! The names of the system calls in the syscall ring.

use super::*;

#[test]
fn the_syscall_ring_names_each_call_that_has_a_name() {
    let mut ring = SyscallRing::new();
    for call in [(22, 0x100), (900, 0x104)] {
        ring.push(call);
    }
    let mut text = String::new();
    append_syscall_ring(&mut text, &ring);
    assert_eq!(
        text,
        "\n  last 2 syscalls:\n    LV2 sys_process_exit (22) at 0x00000100\n    LV2 900 at 0x00000104"
    );
}
