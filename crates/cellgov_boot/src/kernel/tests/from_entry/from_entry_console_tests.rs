use std::cell::RefCell;

use super::page_table::{hypercall, lis, ori, send_r8, STOP_CALL};
use super::*;
use crate::kernel::{run_kernel_narrated, KernelServices};
use crate::{BootSink, GuestStream};

/// The pieces of guest text in the order that the run gives them.
#[derive(Default)]
struct Pieces(RefCell<Vec<(GuestStream, Vec<u8>)>>);

impl BootSink for Pieces {
    fn record(&self, _stream: crate::Stream, _record: &cellgov_diag::Record) {}
    fn guest_text(&self, stream: GuestStream, bytes: &[u8]) {
        self.0.borrow_mut().push((stream, bytes.to_vec()));
    }
}

/// The code that loads the four characters `text` into the low word of r8 and
/// sends r8.
fn send(text: &[u8; 4]) -> Vec<u32> {
    let word = u32::from_be_bytes(*text);
    let mut code = vec![lis(8, word >> 16), ori(8, 8, word & 0xFFFF)];
    code.extend(send_r8());
    code
}

#[test]
fn a_narrated_run_gives_the_sink_each_console_send_by_itself_and_the_same_result() {
    let mut code = send(b"lv2(");
    code.extend(send(b"2):\n"));
    code.extend(hypercall(STOP_CALL));
    let elf = kernel_elf(&code);
    let pieces = Pieces::default();
    let services = KernelServices::default();
    let run = run_kernel_narrated(&elf, "4.93", 10_000, &services, &pieces).unwrap();
    assert!(
        matches!(
            run.stop,
            KernelRunStop::Refused(HypercallRefusal::Unmodelled {
                number: STOP_CALL,
                ..
            })
        ),
        "the run stopped at {:?}",
        run.stop
    );
    let (first, second) = (b"\0\0\0\0lv2(", b"\0\0\0\x002):\n");
    assert_eq!(
        pieces.0.into_inner(),
        [
            (GuestStream::LogicalConsole, first.to_vec()),
            (GuestStream::LogicalConsole, second.to_vec()),
        ]
    );
    assert_eq!(run.console, [&first[..], second].concat());
    assert_eq!(run, run_kernel_from_entry(&elf, "4.93", 10_000).unwrap());
}
