//! The stage records of a child process, and the error of one that does not load.

use std::rc::Rc;

use cellgov_compare::BootOutcome;
use cellgov_core::Runtime;
use cellgov_diag::Level;
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_ppu::PpuExecutionUnit;
use cellgov_ps3_abi::lv2::process::BOOT_PROCESS_PID;
use cellgov_ps3_abi::lv2::syscall::{PROCESS_EXIT, PROCESS_SPAWN};
use cellgov_time::Budget;

use super::spawn_shadow_tests::spawn_loader;
use super::{install_unit_factories, BootDebugOptions, Place, ThreadShadow};
use crate::step_loop::run_support::{run_to_end, Log};
use crate::Stream;

const CHILD_PATH: &[u8; 17] = b"/test/child.self\0";
const PID_OUT: u32 = 0x220;
/// The spawn block: its size and the table of the path and a null pointer.
const BLOCK: u32 = 0x240;
const PATH: u32 = 0x280;
/// Where the child's code is.
const TEXT: u32 = 0x1_0000;

/// `li register, value`.
fn li(register: u32, value: u32) -> u32 {
    0x3800_0000 | (register << 21) | value
}

/// `li r11, sys_process_exit` and `sc`.
fn exit() -> [u32; 2] {
    [li(11, PROCESS_EXIT as u32), 0x4400_0002]
}

/// An executable with [`exit`] and the descriptor of its entry in one segment.
/// It has no imports.
fn child() -> Vec<u8> {
    const HEADERS: usize = 64 + 2 * 56;
    let mut body: Vec<u8> = exit().iter().flat_map(|word| word.to_be_bytes()).collect();
    let entry = u64::from(TEXT) + body.len() as u64;
    body.extend([TEXT.to_be_bytes(), [0; 4]].concat());
    let length = (body.len() as u64).to_be_bytes();
    let mut elf = vec![0u8; HEADERS];
    let fields: [(usize, &[u8]); 14] = [
        (0, b"\x7fELF\x02\x02\x01"),
        (18, &21u16.to_be_bytes()),            // e_machine: EM_PPC64
        (24, &entry.to_be_bytes()),            // e_entry
        (32, &64u64.to_be_bytes()),            // e_phoff
        (54, &56u16.to_be_bytes()),            // e_phentsize
        (56, &2u16.to_be_bytes()),             // e_phnum
        (64, &1u32.to_be_bytes()),             // p_type: PT_LOAD
        (68, &7u32.to_be_bytes()),             // p_flags: PF_R | PF_W | PF_X
        (72, &(HEADERS as u64).to_be_bytes()), // p_offset
        (80, &u64::from(TEXT).to_be_bytes()),  // p_vaddr
        (96, &length),                         // p_filesz
        (104, &length),                        // p_memsz
        (112, &0x1_0000u64.to_be_bytes()),     // p_align
        (120, &0x6000_0002u32.to_be_bytes()),  // PT_PRX_PARAM with no body
    ];
    for (at, bytes) in fields {
        elf[at..at + bytes.len()].copy_from_slice(bytes);
    }
    elf.extend(body);
    elf
}

/// A runtime whose unit 0 spawns the executable `image` and exits.
fn parent(image: Vec<u8>) -> Runtime {
    let mut mem = GuestMemory::new(0x1_0000);
    let mut put = |at: u32, bytes: &[u8]| {
        let range = ByteRange::new(GuestAddr::new(at.into()), bytes.len() as u64).expect("a range");
        mem.apply_commit(range, bytes).expect("mapped");
    };
    let arguments = [PID_OUT, 1000, 0, BLOCK, 0x60];
    let mut code: Vec<u32> = (3..)
        .zip(arguments)
        .map(|(r, value)| li(r, value))
        .collect();
    // The call reads each argument register.
    code.extend([li(8, 0), li(9, 0), li(10, 0)]);
    code.extend([li(11, PROCESS_SPAWN as u32), 0x4400_0002, li(3, 0)]);
    code.extend(exit());
    let code: Vec<u8> = code.iter().flat_map(|word| word.to_be_bytes()).collect();
    put(0, &code);
    put(BLOCK, &16u64.to_be_bytes());
    put(BLOCK + 16, &u64::from(PATH).to_be_bytes());
    put(PATH, CHILD_PATH);
    let mut rt = Runtime::new(mem, Budget::new(100), 1_000);
    rt.register_unit_with(PpuExecutionUnit::new);
    let path = CHILD_PATH.strip_suffix(b"\0").expect("the end of a string");
    let content = rt.lv2_host_mut().content_store_mut();
    content.register(path, image);
    rt
}

/// The records of a run whose first process spawns `image` and exits.
fn log_of_spawn(image: Vec<u8>) -> Rc<Log> {
    let mut rt = parent(image);
    let log: Rc<Log> = Rc::default();
    let shadow = ThreadShadow::default();
    let options = BootDebugOptions {
        dump_at_pc: None,
        dump_skip: 0,
        profile_pairs: false,
        ppu_tap: None,
    };
    install_unit_factories(&mut rt, options, shadow.clone());
    let loader = spawn_loader(shadow, log.clone());
    let plans = loader.plans.clone();
    rt.set_process_spawn_loader(move |bytes, mem, space, step| {
        loader.load(bytes, mem, space, Place::at_step(step as u64))
    });
    let end = run_to_end(&mut rt, &plans, &log);
    assert_eq!(end.outcome, BootOutcome::ProcessExit, "{end:?}");
    log
}

#[test]
fn each_stage_of_a_child_process_has_one_record_in_order() {
    let log = log_of_spawn(child());
    let pid = BOOT_PROCESS_PID + 0x100;
    assert_eq!(
        log.texts("stage"),
        [
            "stage: image of a child process, space 1".to_owned(),
            format!("stage: module_start of process 0x{pid:x}"),
            format!("stage: process 0x{pid:x}"),
        ]
    );
}

#[test]
fn a_child_image_that_does_not_load_gives_an_error_with_the_reason() {
    // The warning about the spawn names the dropped arguments alone.
    let log = log_of_spawn(b"\x7fELF".to_vec());
    let records = log.records.borrow();
    let failed: Vec<_> = records
        .iter()
        .filter(|(_, record)| matches!(record.level, Level::Error | Level::Fatal))
        .map(|(stream, record)| (*stream, record.level, record.event.name))
        .collect();
    let refused = (Stream::Warnings, Level::Error, "lv2_invariant_break");
    assert_eq!(failed, [refused]);
    let texts = log.texts("lv2_invariant_break");
    let start = "lv2 host invariant break at runtime.process_spawn_image_load_failed: \
                 spawn loader rejected \"/test/child.self\": child image parse failed: ";
    assert!(
        texts.iter().any(|text| text.starts_with(start)),
        "{texts:?}"
    );
}
