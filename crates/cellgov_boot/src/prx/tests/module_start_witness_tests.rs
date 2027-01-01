//! The system IPC counters that a module_start gives the bench parser stay on
//! the stream of the warnings, at the level `Debug`.

use std::cell::RefCell;
use std::rc::Rc;

use cellgov_diag::{Gap, Level, Record, System, Value};
use cellgov_log::gap_line;
use cellgov_lv2::SystemStateSeed;
use cellgov_ps3_abi::lv2::ipc::CELLSYSUTIL_SHM_IPC_KEY;

use super::tty_tests::run_code;
use crate::{BootSink, GuestStream, Stream};

/// The records for the stream of the warnings.
#[derive(Default)]
struct WarningStream(RefCell<Vec<Record>>);

impl BootSink for WarningStream {
    fn record(&self, stream: Stream, record: &Record) {
        if stream == Stream::Warnings {
            self.0.borrow_mut().push(record.clone());
        }
    }
    fn guest_text(&self, _stream: GuestStream, _bytes: &[u8]) {}
}

/// Reserves an area, creates the shared memory of the cellSysutil ring, maps it
/// in the area, and returns.
const MAP_THE_RING: [u32; 25] = [
    0x3C60_1000, // lis r3, 0x1000
    0x3880_0200, // li r4, 0x200
    0x3CA0_1000, // lis r5, 0x1000
    0x3CC0_0003, // lis r6, 3
    0x3960_014A, // li r11, 330
    0x4400_0002, // sc
    0x3C60_8006, // lis r3, 0x8006
    0x6063_0100, // ori r3, r3, 0x0100
    0x7863_07C6, // sldi r3, r3, 32
    0x6063_0010, // ori r3, r3, 0x0010
    0x3C80_0010, // lis r4, 0x10
    0x38A0_0400, // li r5, 0x400
    0x3CC0_0003, // lis r6, 3
    0x38C6_0004, // addi r6, r6, 4
    0x3960_014C, // li r11, 332
    0x4400_0002, // sc
    0x3CC0_0003, // lis r6, 3
    0x8066_0000, // lwz r3, 0(r6)
    0x8086_0004, // lwz r4, 4(r6)
    0x38A0_0000, // li r5, 0
    0x38C6_0008, // addi r6, r6, 8
    0x3960_0151, // li r11, 337
    0x4400_0002, // sc
    0x3860_0000, // li r3, 0
    0x4E80_0020, // blr
];

#[test]
fn the_ipc_counters_of_a_module_start_are_reports_on_the_stream_of_the_warnings() {
    let sink = Rc::new(WarningStream::default());
    let seed = SystemStateSeed {
        shm_ipc_key: CELLSYSUTIL_SHM_IPC_KEY,
        writes: vec![(0, vec![0; 4])],
    };
    run_code(
        "ring",
        &MAP_THE_RING,
        |rt| rt.lv2_host_mut().register_system_seed(seed),
        sink.clone(),
    );
    // The warnings of the two stubbed calls are on the same stream.
    let (warnings, records): (Vec<Record>, Vec<Record>) = sink
        .0
        .take()
        .into_iter()
        .partition(|record| record.level == Level::Warn);
    let gaps: Vec<Option<Value>> = warnings
        .iter()
        .map(|record| record.event.field("gap").cloned())
        .collect();
    let stubbed = [
        "the shared memory that a system process creates",
        "the data that a system process writes in shared memory",
    ]
    .map(|thing| gap_line(&Gap::not_modelled(System::Lv2, thing)))
    .map(|line| Some(Value::from(line)));
    assert_eq!(gaps, stubbed, "{warnings:?}");
    let names: Vec<(Level, &str)> = records
        .iter()
        .map(|record| (record.level, record.event.words))
        .map(|(level, words)| (level, words.split(':').next().unwrap_or(words)))
        .collect();
    assert_eq!(
        names,
        [
            (Level::Debug, "BENCH_SYSTEM_IPC_WITNESS_AT_MODULE_START"),
            (Level::Debug, "BENCH_SYSTEM_IPC_KEYS_AT_MODULE_START"),
            (Level::Debug, "BENCH_CELLSYSUTIL_SEED_WITNESS"),
        ],
        "{records:?}"
    );
    // The module_start has four system calls and a return.
    assert!(records.iter().all(|record| record.at.step == 5));
}
