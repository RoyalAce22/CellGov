//! The hypercalls in the log of a kernel run are those in its trace.

use std::cell::RefCell;

use cellgov_diag::{Level, Record, Value};
use cellgov_log::Hypercall;
use cellgov_ps3_abi::lv1::call::GET_LOGICAL_PPE_ID;
use cellgov_trace::{TraceReader, TraceRecord};

use super::page_table::{hypercall, li, send_r8, STOP_CALL};
use super::*;
use crate::kernel::{run_kernel_narrated, run_kernel_traced, KernelServices};
use crate::{BootSink, GuestStream, Stream};

const FW_KERNEL: &str = "4.93";

/// [`STOP_CALL`], which has no name, in the log.
const NAMELESS: &str = "hypercall 124";

/// Each record of a run.
#[derive(Default)]
struct Log(RefCell<Vec<(Stream, Record)>>);

impl BootSink for Log {
    fn record(&self, stream: Stream, record: &Record) {
        self.0.borrow_mut().push((stream, record.clone()));
    }
    fn guest_text(&self, _: GuestStream, _: &[u8]) {}
}

/// A kernel that sends a text, reads its PPE id and stops at [`STOP_CALL`],
/// with `padding` instructions before each of the last two calls.
///
/// The other hardware thread runs all the time. The hypervisor gets a call
/// only when the clock of that thread is there. The padding moves the calls
/// against that clock.
fn kernel(padding: usize) -> Vec<u8> {
    let mut code = vec![li(8, 1)];
    code.extend(send_r8());
    for number in [GET_LOGICAL_PPE_ID, STOP_CALL] {
        code.extend(vec![li(9, 0); padding]);
        code.extend(hypercall(number));
    }
    kernel_elf(&code)
}

fn text(record: &Record, field: &str) -> String {
    match record.event.field(field) {
        Some(Value::Text(text)) => text.to_string(),
        other => panic!("{field} is {other:?} in {record:?}"),
    }
}

#[test]
fn the_log_holds_each_hypercall_of_the_trace_in_its_order() {
    for padding in [0, 40, 130, 250, 300, 520] {
        let elf = kernel(padding);
        let services = KernelServices::default();
        let log = Log::default();
        let run = run_kernel_narrated(&elf, FW_KERNEL, 10_000, &services, &log).unwrap();
        let traced = run_kernel_traced(&elf, FW_KERNEL, 10_000, &services).unwrap();
        assert_eq!(run, traced.run, "{padding}");

        let calls: Vec<_> = TraceReader::new(&traced.records)
            .filter_map(|record| match record.expect("decode") {
                TraceRecord::HypercallEntered { number, args, .. } => {
                    let args = args.map(|arg| format!("0x{arg:x}")).join(" ");
                    let name = match number {
                        STOP_CALL => NAMELESS.to_owned(),
                        _ => Hypercall(number).to_string(),
                    };
                    Some((name, args))
                }
                _ => None,
            })
            .collect();
        let records = log.0.into_inner();
        let logged: Vec<_> = records
            .iter()
            .filter(|(_, record)| record.event.name.starts_with("call"))
            .map(|(_, record)| (text(record, "name"), text(record, "args")))
            .collect();
        assert_eq!(logged, calls, "{padding}");
        assert_eq!(logged.len(), 3, "{padding}");
        let last = run.thread0.and_then(|thread| thread.last_hypercall);
        assert_eq!(last.map(|call| call.number), Some(STOP_CALL), "{padding}");

        // The refusal ends the run.
        let mut gaps = records
            .iter()
            .filter(|(_, r)| r.event.name == "call_with_gap");
        let (stream, refused) = gaps.next_back().expect("a refused call");
        assert_eq!((*stream, refused.level), (Stream::LogOnly, Level::Fatal));
        assert_eq!(text(refused, "name"), NAMELESS, "{padding}");
    }
}
