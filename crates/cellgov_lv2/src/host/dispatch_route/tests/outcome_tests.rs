//! What CellGov did with a system call, for the log.

use super::*;
use crate::request::fidelity::{unsupported_arm_fidelity, ArmFidelity, ROUTED_UNSUPPORTED_ARMS};
use cellgov_diag::{Gap, Outcome, System};
use cellgov_ps3_abi::lv2::syscall;

/// The outcome of `request`, which a new host answers over zeroed memory.
fn outcome(request: Lv2Request) -> Outcome {
    let rt = FakeRuntime::new(0x1000);
    let mut host = Lv2Host::new();
    host.answer(request, UnitId::new(0), &rt, None).outcome
}

fn unsupported(number: u64) -> Lv2Request {
    let args = [0; 8];
    Lv2Request::Unsupported { number, args }
}

const fn lv2(thing: &'static str) -> Gap {
    Gap::not_modelled(System::Lv2, thing)
}

#[test]
fn a_call_with_the_unsupported_label_has_the_outcome_of_its_arm() {
    for &(number, arm, fidelity) in ROUTED_UNSUPPORTED_ARMS {
        let outcome = outcome(unsupported(number));
        match fidelity {
            ArmFidelity::Modeled | ArmFidelity::PartialState => {
                assert_eq!(outcome, Outcome::Handled, "{arm}");
            }
            ArmFidelity::AbiOnly => {
                let thing = match number {
                    syscall::GAMEPAD_YCON_IF => "the YCON interface",
                    syscall::RSX_ATTRIBUTE => "the RSX attributes",
                    _ => panic!("{arm} has no expected gap"),
                };
                assert_eq!(outcome, Outcome::Stubbed(lv2(thing)), "{arm}");
            }
            ArmFidelity::NullBackend => panic!("{arm} has no arm"),
        }
    }
    const UNKNOWN: u64 = 900;
    assert_eq!(unsupported_arm_fidelity(UNKNOWN), ArmFidelity::NullBackend);
    let gap = lv2("a system call with no name");
    assert_eq!(outcome(unsupported(UNKNOWN)), Outcome::Missing(gap));
}

#[test]
fn a_typed_call_is_handled_stubbed_or_missing() {
    use cellgov_ps3_abi::lv2::{kernel_id::SHARED_MEMORY_CLASS, process::SYS_MUTEX_OBJECT};
    let count = |class_id, count_out_ptr| Lv2Request::ProcessGetNumberOfObject {
        class_id,
        count_out_ptr,
    };
    let lock_line = |addr| Lv2Request::ProcessIsSpuLockLineReservationAddress { addr, flags: 2 };
    let exit = |arg_ptr| Lv2Request::ProcessExit2 {
        code: 0,
        arg_ptr,
        arg_size: 0,
        arg4: 0,
    };
    let spawn = |unconsumed| Lv2Request::ProcessSpawn {
        pid_out_ptr: 0x100,
        prio: 1000,
        flags: 0,
        block_ptr: 0x200,
        block_size: 0,
        data_word: 0,
        unconsumed,
    };
    let timer = |id_ptr| Lv2Request::TimerCreate { id_ptr };
    let timezone = |timezone_ptr| Lv2Request::TimeGetTimezone {
        timezone_ptr,
        summer_time_ptr: 0,
    };
    let user_memory = |mem_info_ptr| Lv2Request::MemoryGetUserMemorySize { mem_info_ptr };
    // Sorted by the name of the request.
    let cases = [
        (
            Lv2Request::Hypercall {
                lev: std::num::NonZeroU8::MIN,
                r11: 91,
                args: [0; 8],
            },
            Outcome::Missing(lv2("a system call with a reserved LEV")),
        ),
        (
            Lv2Request::Malformed {
                number: 22,
                reason: "a wide argument",
                args: [0; 8],
            },
            Outcome::Stubbed(lv2("an argument outside the range of its field")),
        ),
        (user_memory(0), Outcome::Handled),
        (
            user_memory(0x100),
            Outcome::Stubbed(lv2("the user memory that the image and the stacks take")),
        ),
        (
            Lv2Request::NoSuchSyscall {
                number: syscall::SYSCALL_TABLE_SLOTS,
                args: [0; 8],
            },
            Outcome::Handled,
        ),
        (exit(0x200), Outcome::Handled),
        (
            exit(0x8000_0000),
            Outcome::Stubbed(
                lv2("the parameters of a process exit").when("their block is not readable"),
            ),
        ),
        (count(SYS_MUTEX_OBJECT, 0x100), Outcome::Handled),
        // The refusal of a null pointer does not depend on the count.
        (count(SHARED_MEMORY_CLASS, 0), Outcome::Handled),
        (
            count(SHARED_MEMORY_CLASS, 0x100),
            Outcome::Stubbed(lv2("the count of this class of objects")),
        ),
        (Lv2Request::ProcessGetPid, Outcome::Handled),
        (
            Lv2Request::ProcessGetPpuGuid,
            Outcome::Stubbed(lv2("the GUID of a program")),
        ),
        (lock_line(0x1000_0000), Outcome::Handled),
        (
            lock_line(0x5000_0000),
            Outcome::Stubbed(lv2("the SPU access rights of a mapped area")),
        ),
        // The empty block makes no child, so the spawn drops nothing.
        (spawn([0, 0]), Outcome::Handled),
        (spawn([0, 1]), Outcome::Handled),
        (
            Lv2Request::RwlockCreate {
                id_ptr: 0x100,
                attr_ptr: 0,
            },
            Outcome::Stubbed(lv2("a read-write lock object")),
        ),
        (timezone(0), Outcome::Handled),
        // The refusal of the second pointer follows the write of the timezone.
        (
            timezone(0x100),
            Outcome::Stubbed(lv2("the timezone setting")),
        ),
        // The call refuses a null pointer, as the kernel does.
        (timer(0), Outcome::Handled),
        (timer(0x100), Outcome::Stubbed(lv2("a timer object"))),
        (
            Lv2Request::UnresolvedImport { nid: 0 },
            Outcome::Missing(lv2("an import with no name").when("no loaded module exports it")),
        ),
        (
            Lv2Request::Unsupported {
                number: syscall::SYS_PRX_UNLOAD_MODULE,
                args: [0x1_0000_2000, 0, 0, 0, 0, 0, 0, 0],
            },
            Outcome::Stubbed(lv2("an argument outside the range of its field")),
        ),
    ];
    for (request, expected) in cases {
        assert_eq!(outcome(request), expected, "{request:?}");
    }
}

#[test]
fn a_handled_call_is_a_stub_on_a_path_with_an_assumed_result() {
    let write = |buf_ptr| Lv2Request::TtyWrite {
        fd: 0,
        buf_ptr,
        len: 4,
        nwritten_ptr: 0x100,
    };
    let text = lv2("the text of a TTY write").when("its buffer is not readable");
    let mut host = Lv2Host::new();
    let rt = FakeRuntime::new(0x1000);
    let mut outcome = |request| host.answer(request, UnitId::new(0), &rt, None).outcome;
    assert_eq!(outcome(write(0x200)), Outcome::Handled);
    assert_eq!(outcome(write(0x8000_0000)), Outcome::Stubbed(text));
    // The stub ends with its call.
    assert_eq!(outcome(write(0x200)), Outcome::Handled);
}

#[test]
fn a_load_of_a_missing_firmware_module_is_a_stub_that_names_no_model() {
    let mut memory = cellgov_mem::GuestMemory::new(0x1000);
    let path = b"/dev_flash/sys/external/libsysmodule.sprx\0";
    let at = ByteRange::new(cellgov_mem::GuestAddr::new(0x200), path.len() as u64);
    memory.apply_commit(at.unwrap(), path).unwrap();
    let load = Lv2Request::Unsupported {
        number: syscall::SYS_PRX_LOAD_MODULE,
        args: [0x200, 0, 0, 0, 0, 0, 0, 0],
    };
    let gap = Gap::not_provided(System::Lv2, "a module of the firmware");
    let rt = FakeRuntime::with_memory(memory);
    let mut host = Lv2Host::new();
    // The second load makes an instance of the stub that the first one made.
    for load_number in 1..=2 {
        let outcome = host.answer(load, UnitId::new(0), &rt, None).outcome;
        assert_eq!(outcome, Outcome::Stubbed(gap), "load {load_number}");
    }
}

/// Memory that holds `words` at each address.
fn memory_of(blocks: &[(u64, &[u32])]) -> cellgov_mem::GuestMemory {
    let mut memory = cellgov_mem::GuestMemory::new(0x10000);
    for &(at, words) in blocks {
        let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_be_bytes()).collect();
        let range = ByteRange::new(cellgov_mem::GuestAddr::new(at), bytes.len() as u64);
        memory.apply_commit(range.unwrap(), &bytes).unwrap();
    }
    memory
}

#[test]
fn a_module_load_is_a_stub_where_cellgov_drops_a_part_of_the_request() {
    const LOAD: u64 = syscall::SYS_PRX_LOAD_MODULE;
    const LOAD_IN_CONTAINER: u64 = syscall::SYS_PRX_LOAD_MODULE_ON_MEMCONTAINER;
    const LOADED: &str = "/dev_flash/sys/external/libaudio.sprx";
    const OF_THE_TITLE: &str = "/app_home/plugin.sprx";
    let file = Some("a module that the boot did not load");
    let container = Some("the memory container of a module load");
    let cases = [
        (LOAD, LOADED, None),
        (LOAD, OF_THE_TITLE, file),
        // No firmware has this module.
        (LOAD, "/dev_flash/sys/external/libnotfound.sprx", None),
        (LOAD_IN_CONTAINER, LOADED, container),
        (LOAD_IN_CONTAINER, OF_THE_TITLE, file),
    ];
    for (number, path, gap) in cases {
        let mut memory = cellgov_mem::GuestMemory::new(0x1000);
        let text = format!("{path}\0");
        let at = ByteRange::new(cellgov_mem::GuestAddr::new(0x200), text.len() as u64);
        memory.apply_commit(at.unwrap(), text.as_bytes()).unwrap();
        let rt = FakeRuntime::with_memory(memory);
        let mut host = Lv2Host::new();
        let name = String::from("libaudio");
        let registry = host.prx_registry_mut();
        registry.register(name.clone(), name, 0x0100_0000, 0x0108_0000, 0, None, None);
        let args = [0x200, 0, 0, 0, 0, 0, 0, 0];
        let load = Lv2Request::Unsupported { number, args };
        let outcome = host.answer(load, UnitId::new(0), &rt, None).outcome;
        let expected = gap.map_or(Outcome::Handled, |thing| Outcome::Stubbed(lv2(thing)));
        assert_eq!(outcome, expected, "{number} {path}");
    }
}

#[test]
fn an_access_control_call_is_a_stub_for_a_privileged_or_a_spawned_process() {
    const ROOT: u32 = 0x4000_0000;
    let (boot, child) = (UnitId::new(0), UnitId::new(4));
    let privileged = Some("the access control packages of a privileged process");
    let spawned = Some("the authority ID of a spawned process");
    let cases = [
        (0, boot, 1, None),
        (0, boot, 2, None),
        (0, boot, 3, None),
        (0, child, 2, spawned),
        (ROOT, boot, 1, privileged),
        (ROOT, boot, 2, None),
        (ROOT, boot, 3, privileged),
    ];
    let rt = FakeRuntime::new(0x1000);
    for (flags, unit, pkg_id, gap) in cases {
        let mut host = Lv2Host::new();
        let entry = host.state.processes.boot().clone();
        let pid = host.state.processes.next_child_pid();
        assert!(host.state.processes.insert_child(pid, entry));
        host.bind_unit_process(child, pid);
        host.set_control_flags1(flags);
        let a2 = 0x100;
        let request = Lv2Request::SsAccessControlEngine { pkg_id, a2, a3: 0 };
        let outcome = host.answer(request, unit, &rt, None).outcome;
        let expected = gap.map_or(Outcome::Handled, |thing| Outcome::Stubbed(lv2(thing)));
        assert_eq!(
            outcome, expected,
            "package {pkg_id}, flags {flags:#x}, {unit:?}"
        );
    }
}

#[test]
fn a_create_of_a_shared_mutex_is_a_stub_only_if_it_makes_a_mutex() {
    use crate::dispatch::Lv2Answer;
    use cellgov_ps3_abi::lv2::{kernel_id::MAX_LIVE_IDS, process::SYS_MUTEX_OBJECT, sync};
    const KEY: u32 = 9;
    let attributes = [
        sync::SYS_SYNC_FIFO,
        sync::SYS_SYNC_NOT_RECURSIVE,
        sync::SYS_SYNC_PROCESS_SHARED,
        sync::SYS_SYNC_NOT_ADAPTIVE,
        0,
        KEY,
        1,
    ];
    let rt = FakeRuntime::with_memory(memory_of(&[(0x800, &attributes)]));
    let create = Lv2Request::MutexCreate {
        id_ptr: 0x200,
        attr_ptr: 0x800,
    };
    let unit = UnitId::new(0);
    let mut host = Lv2Host::new();
    let shared = Outcome::Stubbed(lv2("a mutex that processes share"));
    assert_eq!(host.answer(create, unit, &rt, None).outcome, shared);
    for _ in 0..MAX_LIVE_IDS {
        if host.alloc_id(unit, SYS_MUTEX_OBJECT).is_none() {
            break;
        }
    }
    let refused = Lv2Dispatch::immediate(errno::CELL_EAGAIN.into());
    let answer = host.answer(create, unit, &rt, None);
    assert_eq!(answer, Lv2Answer::handled(refused));
}

#[test]
fn a_wait_is_a_stub_where_no_system_process_runs_to_signal_it() {
    use crate::host::test_support::{
        create_shared_mutex_host, extract_write_u32, seed_primary_ppu,
    };
    use cellgov_ps3_abi::lv2::{ipc, sync::SYS_SYNC_PROCESS_SHARED};
    const RING: u32 = 0x2000;
    let key = ipc::CELLSYSUTIL_COND1_IPC_KEY_BASE;
    let attributes = [SYS_SYNC_PROCESS_SHARED, 1, (key >> 32) as u32, key as u32];
    let limit_at = u64::from(RING + ipc::CELLSYSUTIL_SLOT_LIMIT_OFFSET);
    let signal = lv2("the system process that signals this condition variable");
    // The cursor of the ring is 0, so a limit of 0 leaves nothing to read.
    for (limit, expected) in [(0, Outcome::Handled), (256, Outcome::Stubbed(signal))] {
        let memory = memory_of(&[(0x800, &attributes), (limit_at, &[limit])]);
        let rt = FakeRuntime::with_memory(memory);
        let unit = UnitId::new(0);
        let mut host = Lv2Host::new();
        seed_primary_ppu(&mut host, unit);
        let mutex_id = create_shared_mutex_host(&mut host, unit, &rt);
        let lock = Lv2Request::MutexLock {
            mutex_id,
            timeout: 0,
        };
        assert_eq!(host.dispatch(lock, unit, &rt), Lv2Dispatch::immediate(0));
        let create = Lv2Request::CondCreate {
            id_ptr: 0x200,
            mutex_id,
            attr_ptr: 0x800,
        };
        let created = host.dispatch(create, unit, &rt);
        let Lv2Dispatch::Immediate { code: 0, effects } = &created else {
            panic!("not created: {created:?}");
        };
        let id = extract_write_u32(&effects[0]);
        let bases = &mut host.derived.system_seed_bases;
        bases.insert(ipc::CELLSYSUTIL_SHM_IPC_KEY, RING);
        let wait = Lv2Request::CondWait { id, timeout: 0 };
        let outcome = host.answer(wait, unit, &rt, None).outcome;
        assert_eq!(outcome, expected, "limit {limit}");
    }
}
