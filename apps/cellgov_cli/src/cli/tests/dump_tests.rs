//! The names of the calls in a dump of a trace.

use super::*;

#[test]
fn an_entered_call_has_the_name_from_the_table_of_its_system() {
    use TracedSyscallDisposition::{Hypercall, Implemented, NoSuchSyscall};
    let cases = [
        (22, Implemented, "sys_process_exit (22)"),
        (91, Hypercall, "read_repository_node (91)"),
        (1024, NoSuchSyscall, "system call 1024"),
    ];
    for (number, disposition, name) in cases {
        assert_eq!(entered_call(number, disposition), name);
    }
}
