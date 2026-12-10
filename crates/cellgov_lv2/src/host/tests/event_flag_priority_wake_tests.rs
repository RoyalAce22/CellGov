//! A set on a priority event flag ranks a root process's negative
//! thread priority as the most urgent, breaks a tie by park order and
//! ranks a parked waiter by the priority its thread has when the set
//! runs. The last three answer the `lv2_event_flag_wake_ties` and
//! `lv2_event_flag_wake_negative` probes as the reference console does.

use super::*;
use crate::host::test_support::{
    console_payload, extract_write_u32, payload_u32, seed_primary_ppu, FakeRuntime,
};
use crate::ppu_thread::PpuThreadId;
use crate::request::Lv2Request;
use cellgov_ps3_abi::lv2::sync::event_flag_wait_mode as wait_mode;
use cellgov_ps3_abi::lv2::sync::{
    event_flag_attribute as layout, SYS_SYNC_NOT_PROCESS_SHARED, SYS_SYNC_PRIORITY,
    SYS_SYNC_WAITER_MULTIPLE,
};
use cellgov_ps3_abi::lv2::syscall;

const MAIN: UnitId = UnitId::new(0);
const PRIO_PTR: u32 = 0x2000;

/// A priority flag with one waiter parked per entry of `priorities`, in
/// order, each for bit 0 with the OR and clear rules.
struct Parked {
    host: Lv2Host,
    rt: FakeRuntime,
    id: u32,
    units: Vec<UnitId>,
    threads: Vec<PpuThreadId>,
}

/// Park one thread at each of `priorities`, in order, on one priority
/// flag. A root process gets the window that admits a negative priority.
fn park(priorities: &[i32], root: bool) -> Parked {
    let mut mem = cellgov_mem::GuestMemory::new(0x10000);
    for (off, word) in [
        (layout::PROTOCOL_OFFSET, SYS_SYNC_PRIORITY),
        (4, SYS_SYNC_NOT_PROCESS_SHARED),
        (layout::TYPE_OFFSET, SYS_SYNC_WAITER_MULTIPLE),
    ] {
        let at = 0x800 + off as u64;
        mem.apply_commit(
            cellgov_mem::ByteRange::new(cellgov_mem::GuestAddr::new(at), 4).unwrap(),
            &word.to_be_bytes(),
        )
        .unwrap();
    }
    let rt = FakeRuntime::with_memory(mem);
    let mut host = Lv2Host::new();
    if root {
        host.set_control_flags1(cellgov_ps3_abi::format::sce::CTRL_FLAGS1_ROOT_MASK);
    }
    seed_primary_ppu(&mut host, MAIN);
    let mut units = Vec::new();
    let mut threads = Vec::new();
    for (i, &prio) in priorities.iter().enumerate() {
        let unit = UnitId::new(1 + i as u64);
        let thread = host
            .ppu_threads_mut()
            .create(
                unit,
                crate::ppu_thread::PpuThreadAttrs {
                    entry: 0x10_1000,
                    arg: 0,
                    stack_base: 0xD001_0000 + 0x1_0000 * i as u32,
                    stack_size: 0x4000,
                    // `sys_ppu_thread_set_priority` stores the signed
                    // priority bit for bit.
                    priority: prio as u32,
                    tls_base: 0,
                },
            )
            .unwrap();
        units.push(unit);
        threads.push(thread);
    }
    let id = match host.dispatch(
        Lv2Request::EventFlagCreate {
            id_ptr: 0x100,
            attr_ptr: 0x800,
            init: 0,
        },
        MAIN,
        &rt,
    ) {
        Lv2Dispatch::Immediate { code: 0, effects } => extract_write_u32(&effects[0]),
        other => panic!("expected Immediate(0), got {other:?}"),
    };
    for (k, &unit) in units.iter().enumerate() {
        match host.dispatch(
            Lv2Request::EventFlagWait {
                id,
                bits: 1,
                mode: (wait_mode::OR | wait_mode::CLEAR).into(),
                result_ptr: 0x300 + 8 * k as u32,
                timeout: 0,
            },
            unit,
            &rt,
        ) {
            Lv2Dispatch::Block { .. } => {}
            other => panic!("expected Block, got {other:?}"),
        }
    }
    Parked {
        host,
        rt,
        id,
        units,
        threads,
    }
}

impl Parked {
    /// `sys_ppu_thread_set_priority` on parked waiter `k`: its return code.
    fn set_priority(&mut self, k: usize, prio: i64) -> u32 {
        let mut args = [0u64; 8];
        args[0] = self.threads[k].raw();
        args[1] = prio as u64;
        let d = self.host.dispatch(
            Lv2Request::Unsupported {
                number: syscall::PPU_THREAD_SET_PRIORITY,
                args,
            },
            MAIN,
            &self.rt,
        );
        match d {
            Lv2Dispatch::Immediate { code, .. } => code as u32,
            other => panic!("expected Immediate, got {other:?}"),
        }
    }

    /// `sys_ppu_thread_get_priority` on parked waiter `k`: the word it
    /// writes.
    fn priority(&mut self, k: usize) -> u32 {
        let mut args = [0u64; 8];
        args[0] = self.threads[k].raw();
        args[1] = u64::from(PRIO_PTR);
        let d = self.host.dispatch(
            Lv2Request::Unsupported {
                number: syscall::PPU_THREAD_GET_PRIORITY,
                args,
            },
            MAIN,
            &self.rt,
        );
        match d {
            Lv2Dispatch::Immediate { code: 0, effects } => extract_write_u32(&effects[0]),
            other => panic!("expected Immediate(0), got {other:?}"),
        }
    }

    /// One set of bit 0: its return code and the units it wakes.
    fn set(&mut self) -> (u32, Vec<UnitId>) {
        let id = self.id;
        match self
            .host
            .dispatch(Lv2Request::EventFlagSet { id, bits: 1 }, MAIN, &self.rt)
        {
            Lv2Dispatch::WakeAndReturn {
                code,
                woken_unit_ids,
                ..
            } => (code as u32, woken_unit_ids),
            other => panic!("expected WakeAndReturn, got {other:?}"),
        }
    }

    /// One set per waiter: the receipt words the probes record, the
    /// park index plus one of each set's one woken waiter, and the
    /// return code of each set.
    fn receipts(&mut self) -> (Vec<u32>, Vec<u32>) {
        let (mut receipts, mut codes) = (Vec::new(), Vec::new());
        for _ in 0..self.units.len() {
            let (code, woken) = self.set();
            let [unit] = woken[..] else {
                panic!("one set wakes one waiter, got {woken:?}");
            };
            receipts.push(1 + self.units.iter().position(|&u| u == unit).unwrap() as u32);
            codes.push(code);
        }
        (receipts, codes)
    }
}

#[test]
fn a_negative_priority_waiter_wakes_first_on_a_priority_flag() {
    // (priority of each park index, park index the one set wakes).
    for (priorities, expected) in [([1000, 999], 1), ([1000, -1], 1), ([-1, 1000], 0)] {
        let mut parked = park(&priorities, false);
        let (_, woken) = parked.set();
        assert_eq!(woken, vec![parked.units[expected]], "{priorities:?}");
    }
}

/// The console's words `from..from + n` of probe `name`, after a check
/// that the probe ran every step.
fn console_words(name: &str, from: usize, n: usize) -> Vec<u32> {
    let payload = console_payload(name)
        .unwrap_or_else(|| panic!("{name}: no capture under the reference profile"));
    assert_eq!(
        (payload_u32(&payload, 0), payload_u32(&payload, 4)),
        (0, 0),
        "{name} ran every step"
    );
    (from..from + n)
        .map(|i| payload_u32(&payload, 4 * i))
        .collect()
}

#[test]
fn equal_priority_waiters_wake_in_park_order_as_the_console_does() {
    // Class A of `lv2_event_flag_wake_ties`: four waiters park in the
    // order 0..=3 at 1000, 1002, 1000, 1000.
    let sets = console_words("lv2_event_flag_wake_ties", 7, 4);
    let receipts = console_words("lv2_event_flag_wake_ties", 11, 4);
    assert_eq!(
        park(&[1000, 1002, 1000, 1000], false).receipts(),
        (receipts, sets)
    );
}

#[test]
fn a_parked_waiter_is_ranked_by_its_priority_at_the_set_as_the_console_does() {
    // Class B of `lv2_event_flag_wake_ties`: three waiters park in the
    // order 0..=2 at 1000, 1002, 998, then move to 1004, 996, 1000.
    let console = console_words("lv2_event_flag_wake_ties", 28, 12);
    let mut parked = park(&[1000, 1002, 998], false);
    let mut words = Vec::new();
    for (k, prio) in [1004, 996, 1000].into_iter().enumerate() {
        words.push(parked.set_priority(k, prio));
    }
    for k in 0..3 {
        words.push(parked.priority(k));
    }
    let (receipts, codes) = parked.receipts();
    words.extend(codes);
    words.extend(receipts);
    assert_eq!(words, console);
}

#[test]
fn a_negative_priority_ranks_most_urgent_as_the_console_does() {
    // `lv2_event_flag_wake_negative`: three waiters park in the order
    // 0..=2 at 1002, 998, 1000; waiter 0 moves to -1 and waiter 2 to -5.
    // The probe process takes the root window, as the console captures
    // `lv2_ppu_thread_priority_bounds` and `lv2_ppu_thread_priority_ceiling`
    // show of a probe's priority calls.
    let console = console_words("lv2_event_flag_wake_negative", 6, 12);
    let mut parked = park(&[1002, 998, 1000], true);
    // The probe leaves waiter 1 where it is, and its word reads 0.
    let mut words = vec![parked.set_priority(0, -1), 0, parked.set_priority(2, -5)];
    for k in 0..3 {
        words.push(parked.priority(k));
    }
    let (receipts, codes) = parked.receipts();
    words.extend(codes);
    words.extend(receipts);
    assert_eq!(words, console);
}
