//! The paths of handled system calls that drop a part of the call, or pick a value.

use super::*;
use crate::ppu_thread::PpuThreadAttrs;
use cellgov_ps3_abi::lv2::process::BOOT_PROCESS_PID;

const THREAD: PpuThreadAttrs = PpuThreadAttrs {
    entry: 0,
    arg: 0,
    stack_base: 0,
    stack_size: 0,
    priority: 0,
    tls_base: 0,
};
const ROOT: u32 = 0x4000_0000;

impl Calls {
    /// Sends `request` from a new thread of the boot process.
    fn send_in_new_thread(&mut self, unit: UnitId, request: Lv2Request) -> Lv2Answer {
        let threads = self.host.ppu_threads_mut();
        threads.create(unit, THREAD).expect("a new thread");
        let rt = self.runtime();
        self.host.answer(request, unit, &rt, None)
    }
}

fn queue(attr_ptr: u32, size: u32) -> Lv2Request {
    Lv2Request::EventQueueCreate {
        id_ptr: OUT,
        attr_ptr,
        key: 0,
        size,
    }
}

#[test]
fn a_create_is_a_stub_for_a_wake_order_that_cellgov_lacks() {
    let mut calls = Calls::new();
    let alone = sync::SYS_SYNC_NOT_PROCESS_SHARED;
    let semaphore = Lv2Request::SemaphoreCreate {
        id_ptr: OUT,
        attr_ptr: AT,
        initial: 0,
        max: 1,
    };
    for (protocol, gap) in [
        (sync::SYS_SYNC_FIFO, None),
        (
            sync::SYS_SYNC_PRIORITY,
            Some("a semaphore that wakes by priority"),
        ),
    ] {
        calls.put_words(AT, &[protocol, alone, 0, 0, 0, 0, 0, 0]);
        calls.check(semaphore, gap);
    }

    let priority = Some("a mutex that wakes by priority");
    let mutex = Lv2Request::MutexCreate {
        id_ptr: OUT,
        attr_ptr: AT,
    };
    for (protocol, gap) in [
        (sync::SYS_SYNC_FIFO, None),
        (sync::SYS_SYNC_PRIORITY, priority),
        (sync::SYS_SYNC_PRIORITY_INHERIT, priority),
    ] {
        let mut attribute = crate::host::test_support::valid_mutex_attr_bytes();
        let at = sync::mutex_attribute::PROTOCOL_OFFSET;
        attribute[at..at + 4].copy_from_slice(&protocol.to_be_bytes());
        calls.put(AT, &attribute);
        calls.check(mutex, gap);
    }

    let other = Some("a lightweight mutex protocol other than FIFO");
    for (protocol, gap) in [
        (sync::SYS_SYNC_FIFO, None),
        (sync::SYS_SYNC_PRIORITY, other),
    ] {
        let lwmutex = Lv2Request::LwMutexCreate {
            id_ptr: OUT,
            attr_ptr: protocol,
        };
        calls.check(lwmutex, gap);
    }
}

#[test]
fn a_wait_is_a_stub_when_it_drops_the_lock_count_of_the_mutex() {
    let gap = Some("the lock count of a recursive mutex after a wait");
    for (locks, gap) in [(1, None), (2, gap)] {
        let mut calls = Calls::new();
        let mut attribute = crate::host::test_support::valid_mutex_attr_bytes();
        let at = sync::mutex_attribute::RECURSIVE_OFFSET;
        attribute[at..at + 4].copy_from_slice(&sync::SYS_SYNC_RECURSIVE.to_be_bytes());
        calls.put(AT, &attribute);
        let mutex_id = created(&calls.check(
            Lv2Request::MutexCreate {
                id_ptr: OUT,
                attr_ptr: AT,
            },
            None,
        ));
        calls.put_words(AT, &[sync::SYS_SYNC_NOT_PROCESS_SHARED, 1, 0, 0, 0, 0]);
        let id = created(&calls.check(
            Lv2Request::CondCreate {
                id_ptr: OUT,
                mutex_id,
                attr_ptr: AT,
            },
            None,
        ));
        for _ in 0..locks {
            let lock = Lv2Request::MutexLock {
                mutex_id,
                timeout: 0,
            };
            calls.check(lock, None);
        }
        calls.check(Lv2Request::CondWait { id, timeout: 0 }, gap);
    }
}

#[test]
fn a_lightweight_call_is_a_stub_for_a_code_or_an_owner_that_cellgov_chose() {
    let mut calls = Calls::new();
    let lwmutex_id = created(&calls.check(
        Lv2Request::LwMutexCreate {
            id_ptr: OUT,
            attr_ptr: sync::SYS_SYNC_FIFO,
        },
        None,
    ));
    let id = created(&calls.check(
        Lv2Request::LwCondCreate {
            id_ptr: OUT,
            lwmutex_id,
            control_ptr: 0,
            name: 0,
        },
        None,
    ));
    use sync::lwcond_signal_mode::{FORCED, NOT_OWNED};
    let refused = Some("the refusal of a lightweight condition signal mode");
    for (mode, one, all) in [
        (0, refused, refused),
        (NOT_OWNED, None, None),
        // A signal of all waiters has no forced mode.
        (FORCED, None, refused),
        (FORCED + 1, refused, refused),
    ] {
        let signal = Lv2Request::LwCondSignal {
            id,
            lwmutex_id,
            ppu_thread_id: sync::LWCOND_SIGNAL_ANY_THREAD,
            mode,
        };
        calls.check(signal, one);
        let signal_all = Lv2Request::LwCondSignalAll {
            id,
            lwmutex_id,
            mode,
        };
        calls.check(signal_all, all);
    }

    let exit = Lv2Request::PpuThreadExit { exit_value: 0 };
    let handled = calls.send_in_new_thread(UnitId::new(1), exit);
    assert_eq!(handled.outcome, expected(None));
    let lock = Lv2Request::LwMutexLock {
        id: lwmutex_id,
        mutex_ptr: 0,
        timeout: 0,
    };
    let parked = calls.send_in_new_thread(UnitId::new(2), lock);
    assert!(matches!(parked.dispatch, Lv2Dispatch::Block { .. }));
    let held = Some("the lightweight mutexes of a thread that exits");
    let stub = calls.send_in_new_thread(UnitId::new(3), exit);
    assert_eq!(stub.outcome, expected(held));
}

#[test]
fn a_file_call_is_a_stub_for_a_mount_or_an_attribute_that_cellgov_lacks() {
    use cellgov_ps3_abi::lv2::fs::{CELL_FS_O_CREAT, CELL_FS_O_RDWR, CELL_FS_O_WRONLY};
    let mut calls = Calls::new();
    let flash = "/dev_flash/a";
    let blob = calls
        .host
        .fs_store_mut()
        .register_blob(flash.into(), vec![]);
    blob.expect("a new path");
    let disc = "/dev_bdvd/a";
    let blob = calls.host.fs_store_mut().register_blob(disc.into(), vec![]);
    blob.expect("a new path");
    let writes = Some("a file that a program writes");
    let text = Some("a path that is not UTF-8");
    let open = |flags| Lv2Request::FsOpen {
        path_ptr: AT,
        flags,
        fd_out_ptr: OUT,
        mode: 0o600,
    };
    for (path, flags, gap) in [
        ("/app_home/PARAM.SFO", CELL_FS_O_RDWR, writes),
        ("/app_home/none", 0, None),
        ("/app_home/none", CELL_FS_O_WRONLY, None),
        ("/app_home/none", CELL_FS_O_WRONLY | CELL_FS_O_CREAT, writes),
        // No mount has this name on the console either.
        ("/none/a", CELL_FS_O_CREAT, None),
        // The flash and the disc are read-only on the console too.
        (flash, CELL_FS_O_WRONLY, None),
        (disc, CELL_FS_O_WRONLY, None),
    ] {
        calls.put(AT, format!("{path}\0").as_bytes());
        calls.check(open(flags), gap);
    }
    let stat = Lv2Request::FsStat {
        path_ptr: AT,
        stat_out_ptr: OUT,
    };
    let opendir = Lv2Request::FsOpendir {
        path_ptr: AT,
        fd_out_ptr: OUT,
    };
    calls.put(AT, b"/\xFF\0");
    for request in [open(0), stat, opendir] {
        calls.check(request, text);
    }
    let load = raw(syscall::SYS_PRX_LOAD_MODULE, [u64::from(AT), 0, 0]);
    calls.check(load, Some("a module that the boot did not load"));

    let attributes = Some("the times, the owner and the mode of a file");
    calls.put(AT, b"/app_home/none\0");
    calls.check(stat, None);
    calls.put(AT, b"/app_home/PARAM.SFO\0");
    calls.check(stat, attributes);
    let fd = created(&calls.check(open(0), None));
    let fstat = |fd| Lv2Request::FsFstat {
        fd,
        stat_out_ptr: OUT,
    };
    calls.check(fstat(fd), attributes);
    calls.check(fstat(fd + 1), None);
}

#[test]
fn a_call_for_an_image_that_the_boot_did_not_register_is_a_stub() {
    let mut calls = Calls::new();
    let path = b"/app_home/a.self";
    let text = AT + 0x100;
    calls.put(text, path);
    calls.put_doublewords(AT, &[16, 0, u64::from(text), 0, 0]);
    let open = Lv2Request::SpuImageOpen {
        img_ptr: OUT,
        path_ptr: text,
    };
    let spawn = Lv2Request::ProcessSpawn {
        pid_out_ptr: OUT,
        prio: 1000,
        flags: 0,
        block_ptr: AT,
        block_size: 0x28,
        data_word: 0,
        unconsumed: [0; 2],
    };
    calls.check(open, Some("an SPU image that the boot did not register"));
    calls.check(spawn, Some("a program that the boot did not register"));
    calls.host.content_store_mut().register(path, vec![0xEE; 8]);
    calls.check(open, None);
}

#[test]
fn an_spu_thread_call_is_a_stub_for_a_check_or_an_option_that_cellgov_lacks() {
    use cellgov_ps3_abi::lv2::spu::{event, image, segment, LS_SIZE};
    const SEGMENTS: u32 = AT + 0x100;
    const ATTRIBUTE: u32 = AT + 0x200;
    let mut calls = Calls::new();
    let group = Lv2Request::SpuThreadGroupCreate {
        id_ptr: OUT,
        num_threads: 2,
        priority: 100,
        attr_ptr: 0,
    };
    let group_id = created(&calls.check(group, None));
    calls.put_words(AT, &[image::TYPE_USER, 0, SEGMENTS, 1]);
    // A null attribute pointer reads no option here.
    calls.put_words(8, &[2]);
    let options = Some("the options of an SPU thread");
    let past = Some("an SPU segment that ends past the local store");
    let mut thread_id = 0;
    for (thread_num, attr_ptr, option, ls, gap) in [
        (0, 0, 0, LS_SIZE - 0x10, past),
        (0, 0, 0, LS_SIZE, None),
        (0, 0, 0, 0, None),
        (1, ATTRIBUTE, 2, 0, options),
        // The slot is taken, so the call makes no thread.
        (1, ATTRIBUTE, 2, 0, None),
    ] {
        calls.put_words(SEGMENTS, &[segment::TYPE_COPY, ls, 0x20, 0, AT, 0]);
        calls.put_words(ATTRIBUTE, &[0, 0, option]);
        let initialize = Lv2Request::SpuThreadInitialize {
            thread_ptr: OUT,
            group_id,
            thread_num,
            img_ptr: AT,
            attr_ptr,
            arg_ptr: 0,
        };
        let dispatch = calls.check(initialize, gap);
        if matches!(dispatch, Lv2Dispatch::Immediate { code: 0, .. }) {
            thread_id = created(&dispatch);
        }
    }

    calls.put_words(AT, &[sync::SYS_SYNC_FIFO, 1]);
    let queue_id = created(&calls.check(queue(AT, 4), None));
    let bind = Lv2Request::SpuThreadBindQueue {
        thread_id,
        queue_id,
        queue_number: 1,
    };
    calls.check(bind, Some("the type of the queue that an SPU thread binds"));
    // The thread holds the number.
    calls.check(bind, None);
    let connect = Lv2Request::SpuThreadGroupConnectEvent {
        group_id,
        queue_id,
        event_type: event::GROUP_RUN,
    };
    let disconnect = Lv2Request::SpuThreadGroupDisconnectEvent {
        group_id,
        event_type: event::GROUP_RUN,
    };
    let no_queue = Some("the disconnect of an SPU group event with no queue");
    calls.check(disconnect, no_queue);
    calls.check(connect, None);
    calls.check(disconnect, None);
}

#[test]
fn an_event_call_is_a_stub_for_a_size_or_a_source_that_cellgov_chose() {
    let mut calls = Calls::new();
    calls.put_words(AT, &[sync::SYS_SYNC_FIFO, 1]);
    let outside = Some("an event queue size outside 1 to 127");
    for (size, gap) in [(0, outside), (1, None), (127, None), (128, outside)] {
        calls.check(queue(AT, size), gap);
    }
    let queue_id = created(&calls.check(queue(AT, 1), None));
    let rt = calls.runtime();
    let port_id =
        crate::host::test_support::connected_port(&mut calls.host, &rt, UnitId::new(0), queue_id);
    let send = Lv2Request::EventPortSend {
        port_id,
        data1: 0,
        data2: 0,
        data3: 0,
    };
    calls.check(send, Some("the source of an event from a port"));
    // The queue is full.
    calls.check(send, None);
}

#[test]
fn an_rsx_call_is_a_stub_where_cellgov_drops_an_argument_or_a_word() {
    let mut calls = Calls::new();
    let allocate = |a7| Lv2Request::SysRsxMemoryAllocate {
        mem_handle_ptr: OUT,
        mem_addr_ptr: OUT + 8,
        size: 0x10_0000,
        flags: 0,
        a5: 0,
        a6: 0,
        a7,
    };
    calls.check(allocate(0), None);
    let amounts = "the resource amounts of an RSX memory allocation";
    calls.check(allocate(8), Some(amounts));

    let context = Lv2Request::SysRsxContextAllocate {
        context_id_ptr: OUT,
        lpar_dma_control_ptr: OUT + 8,
        lpar_driver_info_ptr: OUT + 16,
        lpar_reports_ptr: OUT + 24,
        mem_ctx: 0,
        system_mode: 0,
    };
    calls.check(context, Some("some words of the RSX driver info block"));
    // The process holds the context.
    calls.check(context, None);

    let map = |flags| Lv2Request::SysRsxContextIomap {
        context_id: cellgov_ps3_abi::lv2::rsx::iomap::CONTEXT_ID,
        io: 0,
        ea: 0x10_0000,
        size: 0x10_0000,
        flags,
    };
    let mut other = Calls::new();
    other.check(map(1), Some("the flags of an RSX IO mapping"));
    calls.check(map(0), None);
    calls.check(map(0), Some("more than one RSX IO mapping"));
}

#[test]
fn a_shared_memory_call_is_a_stub_for_a_flag_or_a_key_that_cellgov_drops() {
    use cellgov_ps3_abi::lv2::memory::{ext_entry, SYS_MMAPPER_NO_SHM_KEY as NO_KEY};
    const PAGE_64K: u64 = 0x200;
    const SIZE: u64 = 0x1_0000;
    const BASE: u64 = Lv2Host::MMAPPER_REGION_START as u64;
    const READ_WRITE: u64 = 0x4_0000;
    const READ_ONLY: u64 = 0x8_0000;
    let mut calls = Calls::new();
    let rt = calls.runtime();
    crate::host::test_support::reserve_mmapper_areas(&mut calls.host, &rt);
    let request = |number, [a, b, c, d, e, f]: [u64; 6]| Lv2Request::Unsupported {
        number,
        args: [a, b, c, d, e, f, 0, 0],
    };
    let out = u64::from(OUT);
    let own = [NO_KEY, SIZE, PAGE_64K, out, 0, 0];
    let own = request(syscall::MMAPPER_ALLOCATE_SHARED_MEMORY, own);
    let id = u64::from(created(&calls.check(own, None)));
    let read_only = Some("a read-only map of shared memory");
    for (at, flags, gap) in [(0, READ_WRITE, None), (4 * SIZE, READ_ONLY, read_only)] {
        let map = [BASE + at, id, flags, 0, 0, 0];
        calls.check(request(syscall::MMAPPER_MAP_SHARED_MEMORY, map), gap);
        let search = [BASE, id, flags, out, 0, 0];
        calls.check(request(syscall::MMAPPER_SEARCH_AND_MAP, search), gap);
    }

    let container = Lv2Request::MemoryContainerCreate {
        cid_ptr: OUT,
        size: 0x10_0000,
    };
    let cid = u64::from(created(&calls.check(container, None)));
    let key = Some("the key of shared memory from a container");
    for (ipc_key, gap) in [(NO_KEY, None), (7, key)] {
        let args = [ipc_key, SIZE, cid, PAGE_64K, out, 0];
        let number = syscall::MMAPPER_ALLOCATE_SHARED_MEMORY_FROM_CONTAINER;
        calls.check(request(number, args), gap);
    }

    calls.host.set_control_flags1(ROOT);
    let zero = Some("shared memory with the key 0");
    let privileged = Some("shared memory with a privileged entry");
    let type_at = AT + ext_entry::TYPE_OFFSET;
    for (ipc_key, entry, gap) in [
        (NO_KEY, ext_entry::PLAIN_TYPES[0], None),
        (0, ext_entry::PLAIN_TYPES[0], zero),
        (NO_KEY, ext_entry::PRIVILEGED_TYPE, privileged),
    ] {
        calls.put_doublewords(type_at, &[entry]);
        let args = [ipc_key, SIZE, PAGE_64K, u64::from(AT), 1, out];
        let number = syscall::MMAPPER_ALLOCATE_SHARED_MEMORY_EXT;
        calls.check(request(number, args), gap);
    }
}

#[test]
fn a_container_destroy_is_a_stub_when_only_an_spu_group_holds_the_memory() {
    use cellgov_ps3_abi::lv2::memory::page_size;
    use cellgov_ps3_abi::lv2::spu::group_type;
    let group = Some("the destroy of a container that an SPU thread group uses");
    for (by_group, gap) in [(false, None), (true, group)] {
        let mut calls = Calls::new();
        let container = Lv2Request::MemoryContainerCreate {
            cid_ptr: OUT,
            size: 0x20_0000,
        };
        let cid = created(&calls.check(container, None));
        let user = if by_group {
            calls.put_words(AT, &[0, 0, group_type::MEMORY_FROM_CONTAINER, cid]);
            Lv2Request::SpuThreadGroupCreate {
                id_ptr: OUT,
                num_threads: 1,
                priority: 100,
                attr_ptr: AT,
            }
        } else {
            Lv2Request::MemoryAllocateFromContainer {
                size: 0x10_0000,
                cid,
                flags: page_size::FLAG_1M,
                alloc_addr_ptr: OUT,
            }
        };
        let _ = created(&calls.check(user, None));
        let destroy = raw(syscall::MEMORY_CONTAINER_DESTROY, [u64::from(cid), 0, 0]);
        calls.check(destroy, gap);
    }
}

#[test]
fn a_call_is_a_stub_in_a_state_that_no_capture_shows() {
    let mut calls = Calls::new();
    let stopping = Some("the unload of a module that is stopping");
    for (stops, gap) in [(false, None), (true, stopping)] {
        let name = format!("libprobe{stops}");
        let registry = calls.host.prx_registry_mut();
        let id = registry.register(name.clone(), name, 0x0100_0000, 0x0108_0000, 0, None, None);
        let id = u64::from(id);
        let mut steps = vec![
            (syscall::SYS_PRX_START_MODULE, [1, 0]),
            (syscall::SYS_PRX_START_MODULE, [2, 0]),
        ];
        if stops {
            steps.push((syscall::SYS_PRX_STOP_MODULE, [1, 0]));
        }
        for (number, [command, result]) in steps {
            calls.put_doublewords(AT, &[0x28, command, 0, result, 0]);
            let _ = calls.outcome(raw(number, [id, 0, u64::from(AT)]));
        }
        calls.check(raw(syscall::SYS_PRX_UNLOAD_MODULE, [id, 0, 0]), gap);
    }

    let parameters = Lv2Request::UartGetParams { params_ptr: OUT };
    calls.check(parameters, None);
    calls.host.set_control_flags1(ROOT);
    let before = Some("the UART parameters before the start of the UART");
    calls.check(parameters, before);
    calls.check(Lv2Request::UartInitialize, None);
    calls.check(parameters, None);

    let version = |pid| Lv2Request::ProcessGetSdkVersion {
        pid,
        version_out_ptr: OUT,
    };
    calls.check(version(BOOT_PROCESS_PID), None);
    let other = Some("the SDK version of another process");
    calls.check(version(BOOT_PROCESS_PID + 1), other);
}

#[test]
fn a_usb_finalize_is_a_stub_when_it_orders_the_wakes_of_two_readers() {
    let order = Some("the wake order of the readers of USB events");
    for (readers, gap) in [(1, None), (2, order)] {
        let mut calls = Calls::new();
        let initialize = Lv2Request::UsbdInitialize { handle_ptr: OUT };
        let handle = created(&calls.check(initialize, None));
        for reader in 1..=readers {
            let receive = Lv2Request::UsbdReceiveEvent {
                handle,
                arg1_ptr: AT,
                arg2_ptr: AT + 8,
                arg3_ptr: AT + 16,
            };
            let parked = calls.send_in_new_thread(UnitId::new(reader), receive);
            assert!(matches!(parked.dispatch, Lv2Dispatch::Block { .. }));
        }
        calls.check(Lv2Request::UsbdFinalize { handle }, gap);
    }
}

#[test]
fn a_config_call_is_a_stub_for_an_event_that_no_capture_shows() {
    use cellgov_ps3_abi::lv2::config::SYS_CONFIG_SERVICE_PADMANAGER2;
    let mut calls = Calls::new();
    calls.put_words(AT, &[sync::SYS_SYNC_FIFO, 1]);
    let equeue_id = created(&calls.check(queue(AT, 4), None));
    let open = Lv2Request::ConfigOpen {
        equeue_id,
        out_handle_ptr: OUT,
    };
    let handle = created(&calls.check(open, None));
    let listen = |service_id, size| Lv2Request::ConfigAddServiceListener {
        handle,
        service_id,
        min_verbosity: 0,
        in_ptr: AT,
        size,
        listener_type: 1,
        out_listener_ptr: OUT,
    };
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
    calls.check(register(1), None);
    calls.check(listen(1, 0), own);
    calls.check(listen(2, 0), None);

    let buffer = Some("a listener buffer of the second pad manager");
    let length = cellgov_ps3_abi::lv2::config::SYS_CONFIG_PADMANAGER_LISTENER_DATA_LEN;
    for (first, gap) in [(1, None), (2, buffer)] {
        calls.put(AT, &[first]);
        calls.check(listen(SYS_CONFIG_SERVICE_PADMANAGER2, length as u64), gap);
    }

    // The listener for service 2 belongs to the boot process, and the service to a child.
    let child = calls.add_child();
    calls.host.bind_unit_process(UnitId::new(1), child);
    let service = created(
        &calls
            .send_in_new_thread(UnitId::new(1), register(2))
            .dispatch,
    );
    let rt = calls.runtime();
    let unregister = Lv2Request::ConfigUnregisterService { handle, service };
    let answer = calls.host.answer(unregister, UnitId::new(1), &rt, None);
    let ends = Some("the event for a config service that ends");
    assert_eq!(answer.outcome, expected(ends));
}
