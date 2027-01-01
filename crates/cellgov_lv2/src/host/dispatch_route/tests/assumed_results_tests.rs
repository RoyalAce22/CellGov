//! The paths of handled system calls whose result CellGov assumes.

use super::*;
use crate::dispatch::Lv2Answer;
use crate::host::test_support::{create_mutex_host, create_shared_mutex_host, seed_primary_ppu};
use cellgov_diag::{Gap, Outcome, System};
use cellgov_ps3_abi::lv2::{sync, syscall, uart};

#[path = "dropped_parts_tests.rs"]
mod dropped_parts;

const OUT: u32 = 0x100;
/// Past the attributes that the shared runtime helpers write.
const AT: u32 = 0x4000;

/// One host, and the memory that its next call reads.
struct Calls {
    host: Lv2Host,
    memory: cellgov_mem::GuestMemory,
}

impl Calls {
    fn new() -> Self {
        let mut host = Lv2Host::new();
        seed_primary_ppu(&mut host, UnitId::new(0));
        Self {
            host,
            memory: cellgov_mem::GuestMemory::new(0x10000),
        }
    }

    fn put(&mut self, at: u32, bytes: &[u8]) {
        let start = cellgov_mem::GuestAddr::new(u64::from(at));
        let range = ByteRange::new(start, bytes.len() as u64).unwrap();
        self.memory.apply_commit(range, bytes).unwrap();
    }

    fn put_words(&mut self, at: u32, words: &[u32]) {
        let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_be_bytes()).collect();
        self.put(at, &bytes);
    }

    fn put_doublewords(&mut self, at: u32, words: &[u64]) {
        let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_be_bytes()).collect();
        self.put(at, &bytes);
    }

    /// Adds a live child of the boot process and returns its pid.
    fn add_child(&mut self) -> u32 {
        use cellgov_ps3_abi::lv2::process::BOOT_PROCESS_PID;
        let pid = BOOT_PROCESS_PID + 0x100;
        let entry = crate::host::process::ProcessEntry {
            ppid: BOOT_PROCESS_PID,
            authority_id: 0,
            control_flags1: 0,
            exit_status: None,
            module_registered: false,
        };
        assert!(self.host.state.processes.insert_child(pid, entry));
        pid
    }

    fn runtime(&self) -> FakeRuntime {
        FakeRuntime::with_memory(self.memory.clone())
    }

    fn answer(&mut self, request: Lv2Request) -> Lv2Answer {
        let rt = self.runtime();
        self.host.answer(request, UnitId::new(0), &rt, None)
    }

    fn outcome(&mut self, request: Lv2Request) -> Outcome {
        self.answer(request).outcome
    }

    /// Sends `request`, and checks that it is a stub for `gap`, or handled.
    fn check(&mut self, request: Lv2Request, gap: Option<&'static str>) -> Lv2Dispatch {
        let answer = self.answer(request);
        assert_eq!(answer.outcome, expected(gap), "{request:?}");
        answer.dispatch
    }
}

/// The outcome of a call that is a stub for `gap`, or handled.
fn expected(gap: Option<&'static str>) -> Outcome {
    gap.map_or(Outcome::Handled, |thing| {
        Outcome::Stubbed(Gap::not_modelled(System::Lv2, thing))
    })
}

/// The id that a create call writes.
fn created(dispatch: &Lv2Dispatch) -> u32 {
    let Lv2Dispatch::Immediate { code: 0, effects } = dispatch else {
        panic!("not created: {dispatch:?}");
    };
    crate::host::test_support::extract_write_u32(&effects[0])
}

fn raw(number: u64, args: [u64; 3]) -> Lv2Request {
    let [a, b, c] = args;
    let args = [a, b, c, 0, 0, 0, 0, 0];
    Lv2Request::Unsupported { number, args }
}

#[test]
fn a_shared_object_create_and_a_signal_with_no_waiter_are_stubs() {
    let mut calls = Calls::new();
    for (pshared, shared) in [
        (sync::SYS_SYNC_NOT_PROCESS_SHARED, false),
        (sync::SYS_SYNC_PROCESS_SHARED, true),
    ] {
        let waiters = sync::SYS_SYNC_WAITER_MULTIPLE;
        calls.put_words(AT, &[sync::SYS_SYNC_FIFO, pshared, 0, 0, 0, waiters, 0, 0]);
        let semaphore = Lv2Request::SemaphoreCreate {
            id_ptr: OUT,
            attr_ptr: AT,
            initial: 0,
            max: 1,
        };
        calls.check(
            semaphore,
            shared.then_some("a semaphore that processes share"),
        );
        let flag = Lv2Request::EventFlagCreate {
            id_ptr: OUT,
            attr_ptr: AT,
            init: 0,
        };
        calls.check(flag, shared.then_some("an event flag that processes share"));

        let rt = calls.runtime();
        let mutex_id = if shared {
            create_shared_mutex_host(&mut calls.host, UnitId::new(0), &rt)
        } else {
            create_mutex_host(&mut calls.host, UnitId::new(0), &rt)
        };
        const KEY: u32 = 9;
        calls.put_words(AT, &[pshared, 1, 0, KEY, 0, 0]);
        let cond = Lv2Request::CondCreate {
            id_ptr: OUT,
            mutex_id,
            attr_ptr: AT,
        };
        let gap = shared.then_some("a condition variable that processes share");
        let id = created(&calls.check(cond, gap));
        let own_thread = calls.host.ppu_thread_id_for_unit(UnitId::new(0)).unwrap();
        for (target_thread, gap) in [
            (
                own_thread.raw() as u32,
                Some("a signal to a thread that does not wait"),
            ),
            (0x7FFF, None),
        ] {
            calls.check(Lv2Request::CondSignalTo { id, target_thread }, gap);
        }
    }
}

#[test]
fn a_module_start_or_stop_is_a_stub_where_cellgov_departs_from_the_kernel() {
    const START: u64 = syscall::SYS_PRX_START_MODULE;
    const STOP: u64 = syscall::SYS_PRX_STOP_MODULE;
    let start_entry = Some("the start entry that the kernel gives for a module");
    let stop_entry = Some("the stop entry that the kernel gives for a module");
    let report = Some("this report of a module stop");
    let starting = Some("the stop of a module that is starting");
    let mut calls = Calls::new();
    let name = String::from("libprobe");
    let registry = calls.host.prx_registry_mut();
    let id = registry.register(name.clone(), name, 0x0100_0000, 0x0108_0000, 0, None, None);
    // The call, the command and the result that the option holds.
    let steps = [
        (STOP, 1, 0, None),
        (START, 1, 0, start_entry),
        (STOP, 1, 0, starting),
        (STOP, 4, 0, starting),
        (STOP, 8, 0, starting),
        // The kernel makes a module that refuses the stop a started one.
        (STOP, 2, 1, report),
        // The kernel refuses a second start in each state.
        (START, 1, 0, None),
        (START, 2, 0, None),
        (START, 1, 0, None),
        // A stop report with no stop before it.
        (STOP, 2, 0, report),
        (STOP, 4, 0, stop_entry),
        (STOP, 1, 0, stop_entry),
        (STOP, 1, 0, None),
        (STOP, 2, 1, None),
        (STOP, 2, 1, None),
        (STOP, 1, 0, stop_entry),
        (STOP, 2, 7, report),
        (STOP, 2, 0, None),
        (STOP, 4, 0, None),
        (STOP, 8, 0, Some("a teardown report for a stopped module")),
        (STOP, 2, 1, report),
    ];
    for (step, (number, command, result, gap)) in steps.into_iter().enumerate() {
        calls.put_doublewords(AT, &[0x28, command, 0, result, 0]);
        let request = raw(number, [u64::from(id), 0, u64::from(AT)]);
        assert_eq!(calls.outcome(request), expected(gap), "step {step}");
    }
}

#[test]
fn a_module_registration_is_a_stub_where_cellgov_drops_a_part() {
    let mut calls = Calls::new();
    let register = raw(syscall::SYS_PRX_REGISTER_MODULE, [0, u64::from(AT), 0]);
    // The kernel refuses an option of this size too.
    calls.put_doublewords(AT, &[0x99]);
    calls.check(register, None);
    let size = cellgov_ps3_abi::lv2::prx::register_module_option::SIZE;
    calls.put_doublewords(AT, &[size, 0]);
    calls.check(register, None);

    let library = |at| raw(syscall::SYS_PRX_REGISTER_LIBRARY, [at, 0, 0]);
    calls.check(library(0), None);
    let exports = "the exports of a library that a module registers";
    calls.check(library(u64::from(AT)), Some(exports));
}

#[test]
fn an_rsx_call_is_a_stub_where_cellgov_picks_the_result() {
    use cellgov_ps3_abi::lv2::rsx::{iomap, package};
    let mut calls = Calls::new();
    calls.host.state.rsx_context.allocated = true;
    calls.host.state.rsx_context.driver_info_addr = AT;
    let context_id = calls.host.state.rsx_context.context_id;
    let attribute = |package_id, a3, a4| Lv2Request::SysRsxContextAttribute {
        context_id,
        package_id,
        a3,
        a4,
        a5: 0,
        a6: 0,
    };
    let map = |io| Lv2Request::SysRsxContextIomap {
        context_id: iomap::CONTEXT_ID,
        io,
        ea: 0x10_0000,
        size: 0x10_0000,
        flags: 0,
    };
    let buffer = Some("a flip to a buffer that is not registered");
    let head = Some("a flip status for a head outside the driver info block");
    let package = Some("this package of an RSX context attribute");
    let cases = [
        (attribute(package::FLIP_MODE, 0, 1), None),
        // The kernel has no arm for 0x107, and it has one for 0x300.
        (attribute(0x107, 0, 0), None),
        (attribute(0x300, 0, 0), package),
        (attribute(package::FLIP_STATUS, 1, 0), None),
        (attribute(package::FLIP_STATUS, 2, 0), head),
        (attribute(package::FLIP_BUFFER, 0, 0x8000_0007), buffer),
        (attribute(package::SET_DISPLAY_BUFFER, 7, 0), None),
        (attribute(package::FLIP_BUFFER, 0, 0x8000_0007), None),
        (attribute(package::FLIP_BUFFER, 1, 0x8000_0007), None),
        (
            attribute(package::FLIP_BUFFER, 2, 0x8000_0007),
            Some("a flip on a head that the console lacks"),
        ),
        (attribute(package::FLIP_BUFFER, 0, 0x8000_0008), buffer),
        (attribute(package::FLIP_BUFFER, 0, 0x1000), buffer),
        (map(0), None),
        (
            map(0xFFF0_0000),
            Some("an RSX IO mapping past the fixed region"),
        ),
    ];
    for (request, gap) in cases {
        calls.check(request, gap);
    }
}

#[test]
fn a_uart_call_is_a_stub_for_a_command_or_a_size_that_cellgov_lacks() {
    let command = Some("this command to the AV manager");
    let transfer = Some("a UART transfer larger than CellGov's limit");
    let mut calls = Calls::new();
    calls.host.set_control_flags1(0x4000_0000);
    calls.check(Lv2Request::UartInitialize, None);
    let send_in_mode = |mode, size| Lv2Request::UartSend {
        buf_ptr: AT,
        size,
        mode,
    };
    let send = |size| send_in_mode(uart::SYS_UART_MODE_NOT_BLOCKING_OP, size);
    let receive = |size| Lv2Request::UartReceive {
        buf_ptr: AT,
        size,
        mode: uart::SYS_UART_MODE_NOT_BLOCKING_BIG_OP,
    };
    const NO_SUCH_COMMAND: u32 = 0x7FFF_0000;
    for (cid, gap) in [
        (uart::PS3AV_CID_AV_FIN, None),
        (uart::PS3AV_CID_AV_UNK11, command),
        (NO_SUCH_COMMAND, command),
    ] {
        calls.put_words(AT, &[u32::from(uart::PS3AV_VERSION) << 16 | 4, cid]);
        calls.check(send(8), gap);
    }
    const TOO_LARGE: u64 = uart::SYS_UART_MAX_TRANSFER + 1;
    const RING: u64 = uart::PS3AV_TX_BUF_SIZE as u64;
    let count = Some("the byte count of a UART send larger than its ring");
    for (mode, size, gap) in [
        (uart::SYS_UART_MODE_NOT_BLOCKING_BIG_OP, RING, None),
        (uart::SYS_UART_MODE_NOT_BLOCKING_BIG_OP, RING + 1, count),
        (uart::SYS_UART_MODE_BLOCKING_BIG_OP, RING + 1, None),
    ] {
        calls.check(send_in_mode(mode, size), gap);
    }
    calls.check(send(TOO_LARGE), transfer);
    calls.check(receive(TOO_LARGE), transfer);
    calls.check(receive(8), None);
}

#[test]
fn a_process_call_is_a_stub_for_a_part_that_cellgov_drops() {
    use cellgov_ps3_abi::lv2::process::BOOT_PROCESS_PID;
    let mut calls = Calls::new();
    let record = Lv2Request::ProcessGetParamsfo { buf_ptr: OUT };
    let no_title = "the PARAM.SFO record of a program with no title ID";
    calls.check(record, Some(no_title));
    calls.host.set_title_id("TEST00001");
    calls.check(record, None);

    let exit = |arg4| Lv2Request::ProcessExit2 {
        code: 0,
        arg_ptr: AT,
        arg_size: 0,
        arg4,
    };
    calls.check(exit(0), None);
    calls.check(exit(1), Some("the fourth argument of a process exit"));

    let path = b"/test/child.self";
    calls.host.content_store_mut().register(path, vec![0xEE; 8]);
    let text = AT + 0x100;
    calls.put(text, path);
    calls.put_doublewords(AT, &[16, 0, u64::from(text), 0, 0]);
    let spawn = |unconsumed, flags, data_word| Lv2Request::ProcessSpawn {
        pid_out_ptr: OUT,
        prio: 1000,
        flags,
        block_ptr: AT,
        block_size: 0x28,
        data_word,
        unconsumed,
    };
    for (request, gap) in [
        (
            spawn([0, 1], 0, 0),
            "the trailing arguments of a process spawn",
        ),
        (spawn([0; 2], 1, 0), "the flags of a process spawn"),
        (spawn([0; 2], 0, 1), "the data word of a process spawn"),
    ] {
        calls.check(request, Some(gap));
    }
    let arguments = "the arguments and environment of a spawned process";
    let child = calls.check(spawn([0; 2], 0, 0), Some(arguments));
    let Lv2Dispatch::ProcessSpawn { pid, .. } = child else {
        panic!("no child");
    };
    let status = |pid| Lv2Request::ProcessGetStatus { pid };
    calls.check(status(BOOT_PROCESS_PID), None);
    calls.check(status(pid), None);
    calls.host.mark_process_exited(pid, 0);
    calls.check(status(pid), Some("the status of an exited process"));
}

#[test]
fn a_shared_memory_call_is_a_stub_where_cellgov_assumes_the_result() {
    use cellgov_ps3_abi::lv2::ipc::CELLSYSUTIL_SHM_IPC_KEY;
    use cellgov_ps3_abi::lv2::memory::SYS_MMAPPER_NO_SHM_KEY;
    const PAGE_64K: u64 = 0x200;
    const SIZE: u64 = 0x1_0000;
    const BASE: u64 = Lv2Host::MMAPPER_REGION_START as u64;
    const SYSTEM_KEY: u64 = CELLSYSUTIL_SHM_IPC_KEY;
    let mut calls = Calls::new();
    let rt = calls.runtime();
    crate::host::test_support::reserve_mmapper_areas(&mut calls.host, &rt);
    calls.host.register_system_seed(crate::SystemStateSeed {
        shm_ipc_key: SYSTEM_KEY,
        writes: vec![(0, vec![1])],
    });
    let allocate = |key, size| Lv2Request::Unsupported {
        number: syscall::MMAPPER_ALLOCATE_SHARED_MEMORY,
        args: [key, size, PAGE_64K, u64::from(OUT), 0, 0, 0, 0],
    };
    let made = Some("the shared memory that a system process creates");
    let own = created(&calls.check(allocate(SYS_MMAPPER_NO_SHM_KEY, 2 * SIZE), None));
    let system = created(&calls.check(allocate(SYSTEM_KEY, SIZE), made));
    let again = created(&calls.check(allocate(SYSTEM_KEY, SIZE), None));
    assert_eq!(again, system);

    let map = |at: u64, id: u32| {
        let number = syscall::MMAPPER_MAP_SHARED_MEMORY;
        raw(number, [BASE + at, u64::from(id), 0x4_0000])
    };
    let data = Some("the data that a system process writes in shared memory");
    let overlap = Some("a map of shared memory over a part of another map");
    calls.check(map(SIZE, own), None);
    // The console refuses a second map at the base of a window.
    calls.check(map(SIZE, own), None);
    calls.check(map(0, own), overlap);
    calls.check(map(2 * SIZE, system), overlap);
    calls.check(map(3 * SIZE, system), data);
    calls.check(map(4 * SIZE, system), None);
}

#[test]
fn a_hid_or_a_usb_call_is_a_stub_for_an_answer_that_no_capture_shows() {
    use cellgov_ps3_abi::lv2::process::BOOT_PROCESS_PID;
    let mut calls = Calls::new();
    let child = calls.add_child();
    let permission = Some("the HID permission of another process");
    for (pid, gap) in [(BOOT_PROCESS_PID, None), (1, None), (child, permission)] {
        calls.check(raw(syscall::HID_IS_ROOT, [u64::from(pid), 0, 0]), gap);
    }

    let initialize = Lv2Request::UsbdInitialize { handle_ptr: OUT };
    let handle = created(&calls.check(initialize, None));
    let register = |handle| Lv2Request::UsbdRegisterLdd {
        handle,
        product_ptr: AT,
        product_len: 4,
    };
    let unknown = Some("a USB driver registration on an unknown handle");
    calls.check(register(handle), None);
    calls.check(register(handle + 1), unknown);
}

#[test]
fn a_thread_a_config_or_a_file_call_is_a_stub_for_a_part_that_cellgov_drops() {
    use cellgov_ps3_abi::lv2::fs::{CELL_FS_O_CREAT, CELL_FS_O_WRONLY};
    use cellgov_ps3_abi::lv2::ppu_thread::{
        SYS_PPU_THREAD_CREATE_INTERRUPT, SYS_PPU_THREAD_CREATE_JOINABLE,
    };
    use cellgov_ps3_abi::lv2::spu::event;
    let mut calls = Calls::new();
    // A parameter block that names a function descriptor, and the descriptor.
    calls.put_words(AT, &[AT + 0x10, 0, 0, 0, 0x1_0000, 0x2_0000]);
    let thread = |id_ptr, unk, flags| Lv2Request::PpuThreadCreate {
        id_ptr,
        param_ptr: AT,
        arg: 0,
        unk,
        priority: 1000,
        stacksize: 0x4000,
        flags,
        threadname_ptr: 0,
    };
    const INTERRUPT: u64 = SYS_PPU_THREAD_CREATE_INTERRUPT;
    let fourth = Some("the fourth argument of a PPU thread create");
    for (request, gap) in [
        (thread(OUT, 0, 0), None),
        (thread(OUT, 1, 0), fourth),
        (
            thread(OUT, 0, INTERRUPT),
            Some("a PPU thread flag other than joinable"),
        ),
        // A refused create makes no thread.
        (thread(0, 1, INTERRUPT), None),
        (
            thread(OUT, 1, INTERRUPT | SYS_PPU_THREAD_CREATE_JOINABLE),
            None,
        ),
    ] {
        calls.check(request, gap);
    }

    let group = Lv2Request::SpuThreadGroupCreate {
        id_ptr: OUT,
        num_threads: 1,
        priority: 100,
        attr_ptr: 0,
    };
    let group_id = created(&calls.check(group, None));
    let queue = |attr_ptr| Lv2Request::EventQueueCreate {
        id_ptr: OUT,
        attr_ptr,
        key: 0,
        size: 4,
    };
    const PPU_QUEUE: u32 = 1;
    const SPU_QUEUE: u32 = 2;
    let attribute = Some("an event queue attribute other than FIFO and PPU");
    calls.check(queue(0), attribute);
    calls.check(queue(0x8000_0000), attribute);
    for (protocol, queue_type) in [
        (sync::SYS_SYNC_PRIORITY, PPU_QUEUE),
        (sync::SYS_SYNC_FIFO, SPU_QUEUE),
    ] {
        calls.put_words(AT, &[protocol, queue_type]);
        calls.check(queue(AT), attribute);
    }
    calls.put_words(AT, &[sync::SYS_SYNC_FIFO, PPU_QUEUE]);
    let queue_id = created(&calls.check(queue(AT), None));
    let connect = |event_type| Lv2Request::SpuThreadGroupConnectEvent {
        group_id,
        queue_id,
        event_type,
    };
    calls.check(connect(event::GROUP_RUN), None);
    calls.check(
        connect(event::GROUP_SYSTEM_MODULE),
        Some("the system-module event of an SPU thread group"),
    );

    let open = Lv2Request::ConfigOpen {
        equeue_id: queue_id,
        out_handle_ptr: OUT,
    };
    let handle = created(&calls.check(open, None));
    let listen = |size| Lv2Request::ConfigAddServiceListener {
        handle,
        service_id: 1,
        min_verbosity: 0,
        in_ptr: AT,
        size,
        listener_type: 1,
        out_listener_ptr: OUT,
    };
    calls.check(listen(0x1000), None);
    calls.check(
        listen(0x1001),
        Some("a config buffer larger than CellGov's limit"),
    );
    // The listener above is for service 1.
    let register = |service_id| Lv2Request::ConfigRegisterService {
        handle,
        service_id,
        user_id: 0,
        verbosity: 1,
        data_ptr: 0,
        size: 0,
        out_service_ptr: OUT,
    };
    let own = Some("a config listener for a service of its own process");
    for (service_id, gap) in [(2, None), (1, own)] {
        let service = created(&calls.check(register(service_id), gap));
        let unregister = Lv2Request::ConfigUnregisterService { handle, service };
        calls.check(unregister, gap);
    }
    // The listener belongs to the boot process, and the service to a child.
    let child = calls.add_child();
    calls.host.bind_unit_process(UnitId::new(1), child);
    let rt = calls.runtime();
    let answer = calls.host.answer(register(1), UnitId::new(1), &rt, None);
    assert_eq!(answer.outcome, Outcome::Handled);
    // A refused register would not reach the listener check.
    created(&answer.dispatch);

    for (path, flags, gap) in [
        (
            b"/app_home/output.txt\0".as_slice(),
            CELL_FS_O_WRONLY | CELL_FS_O_CREAT,
            Some("a write to a file that takes console text"),
        ),
        (b"/app_home/PARAM.SFO\0".as_slice(), 0, None),
    ] {
        calls.put(AT, path);
        let open = Lv2Request::FsOpen {
            path_ptr: AT,
            flags,
            fd_out_ptr: OUT,
            mode: 0o600,
        };
        let fd = created(&calls.check(open, None));
        let write = Lv2Request::FsWrite {
            fd,
            buf_ptr: AT,
            size: 4,
            nwrite_ptr: OUT,
        };
        calls.check(write, gap);
    }
}
