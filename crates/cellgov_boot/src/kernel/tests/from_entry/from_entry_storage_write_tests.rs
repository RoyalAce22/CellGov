//! A kernel that writes a sector of the flash device and reads it back.

use std::sync::Arc;

use cellgov_lv1::{DeviceBusChange, DmaMapping, SectorBytes, SectorPlace, StorageDeviceOpen};
use cellgov_mem::{ByteRange, GuestAddr};
use cellgov_ps3_abi::lv1::call::{PAUSE, STORAGE_GET_ASYNC_STATUS, STORAGE_READ, STORAGE_WRITE};

use super::super::from_entry::{run_started_kernel, start_kernel};
use super::page_table::{li, lis, ori, send_r8};
use super::*;

// The real addresses of the two buffers, one for each transfer.
const WRITTEN: u64 = 0x9_0000;
const READ_BACK: u64 = 0x9_0200;

/// `std r30, 8(r31)`.
const STD_R30_8_R31: u32 = 0xFBDF_0008;
/// `mtdec r4`.
const MTDEC_R4: u32 = 0x7C96_03A6;
/// `cmpldi cr0, r3, 0`.
const CMPLDI_R3_0: u32 = 0x2823_0000;
/// `bne` to the instruction four words before it.
const BNE_BACK_4: u32 = 0x4082_FFF0;

/// A pause that ends when `ticks` time-base ticks pass.
fn pause_for(ticks: u32) -> [u32; 5] {
    [li(4, ticks), MTDEC_R4, li(3, 0), li(11, PAUSE as u32), SC_1]
}

/// The code for a transfer of sector 1 of region 2 of the flash device, with
/// its buffer at `buffer`.
///
/// After the request, the code pauses for more than the 100 us of the
/// transfer. Then it polls until the disk completes the transfer.
fn transfer(number: u64, flags: u32, buffer: u64) -> Vec<u32> {
    let mut code = vec![li(3, 4), li(4, 2), li(5, 1), li(6, 1), li(7, flags)];
    code.extend([
        lis(8, (buffer >> 16) as u32),
        ori(8, 8, buffer as u32 & 0xFFFF),
    ]);
    code.extend([li(11, number as u32), SC_1]);
    code.extend(pause_for(0x2000));
    code.extend([li(3, 4), li(11, STORAGE_GET_ASYNC_STATUS as u32), SC_1]);
    code.extend([CMPLDI_R3_0, BNE_BACK_4]);
    code
}

/// What a run leaves behind.
#[derive(Debug, PartialEq, Eq)]
struct Left {
    /// The bytes that the kernel read back.
    read_back: Vec<u8>,
    memory: u64,
    sync: u64,
}

/// The run of a kernel that writes a sector with `word` at +8, reads the
/// sector back and spins.
fn write_and_read_back(word: u32) -> Left {
    let mut code = vec![lis(31, 9), li(30, word), STD_R30_8_R31];
    code.extend(transfer(STORAGE_WRITE, 0xC, WRITTEN));
    code.extend(transfer(STORAGE_READ, 4, READ_BACK));
    code.push(B_SELF);
    // Thread 1 starts at the first word. It pauses for longer than the run,
    // so each pause of thread 0 advances the guest time.
    let mut words = vec![B_SELF | (4 * (code.len() as u32 + 1))];
    words.extend(&code);
    words.extend(pause_for(0x7FFF));
    words.push(B_SELF);
    let elf = elf_image(BASE, 0, &words, 0x104);
    let (mut rt, threads) = start_kernel(&elf, "4.93", 200).unwrap();
    rt.set_sector_source(4, 2, Arc::new(SectorBytes(vec![0x5A; 1024])));
    let opened = DeviceBusChange::StorageDeviceOpened(StorageDeviceOpen { device: 4, r5: 0 });
    let mapped = DeviceBusChange::DmaRegionMapped(DmaMapping {
        bus: 4,
        device: 4,
        bus_address: 0xC000_0000,
        lpar_address: WRITTEN,
        length: 0x1000,
    });
    for change in [opened, mapped] {
        rt.apply_hypervisor_change_unchecked(change.into());
    }
    let run = run_started_kernel(&mut rt, "4.93", threads);
    assert_eq!(run.stop, KernelRunStop::StepCap);
    let end = ENTRY + 4 * (code.len() as u64 - 1);
    assert_eq!(run.thread0.map(|thread| thread.pc), Some(end));

    let requests: Vec<_> = run
        .storage_requests
        .iter()
        .map(|r| (r.write, r.device, r.region, r.sector, r.count))
        .collect();
    assert_eq!(requests, [(true, 4, 2, 1, 1), (false, 4, 2, 1, 1)]);
    let steps: Vec<_> = run.storage_requests.iter().map(|r| r.step).collect();
    assert!(
        steps[0] > 0 && steps[0] < steps[1] && steps[1] < run.steps,
        "{steps:?}"
    );

    let mut expected = [0; 512];
    expected[8..16].copy_from_slice(&u64::from(word).to_be_bytes());
    let place = SectorPlace {
        device: 4,
        region: 2,
        sector: 1,
    };
    let written: Vec<_> = rt
        .hypervisor()
        .groups()
        .storage()
        .written_sectors()
        .collect();
    assert_eq!(written, [(place, &expected[..])]);
    let range = ByteRange::new(GuestAddr::new(READ_BACK), 512).expect("the buffer");
    let read_back = rt.memory().read(range).expect("the buffer's bytes");
    assert_eq!(read_back.as_ref(), expected);
    Left {
        read_back: read_back.into_owned(),
        memory: rt.memory().content_hash(),
        sync: rt.sync_state_hash(),
    }
}

#[test]
fn a_kernel_reads_back_the_sector_that_it_wrote_and_the_state_hash_holds_its_bytes() {
    let first = write_and_read_back(0x1234);
    assert_eq!(first, write_and_read_back(0x1234));
    let other = write_and_read_back(0x1235);
    assert_ne!(first.read_back, other.read_back);
    assert_ne!(first.memory, other.memory);
    // The two runs differ in no other part of the sync state.
    assert_ne!(first.sync, other.sync);
}

#[test]
fn a_run_gives_the_registers_of_each_storage_call_of_both_threads_in_step_order() {
    // No storage device has the id 9 or 10, so lv1 answers each call with a
    // status and the run goes on.
    let call = |number: u64, [device, region, sector, count]: [u32; 4]| {
        let mut code = vec![li(3, device), li(4, region), li(5, sector), li(6, count)];
        code.extend([li(11, number as u32), SC_1]);
        code
    };
    // Thread 0 makes three console hypercalls before its storage call, so the
    // call of thread 1 comes first.
    let mut code: Vec<u32> = std::iter::repeat_with(send_r8).take(3).flatten().collect();
    code.extend(call(STORAGE_WRITE, [10, 3, 5, 6]));
    code.push(B_SELF);
    let mut words = vec![B_SELF | (4 * (code.len() as u32 + 1))];
    words.extend(&code);
    words.extend(call(STORAGE_READ, [9, 2, 7, 8]));
    words.push(B_SELF);
    let elf = elf_image(BASE, 0, &words, 0x104);
    let run = run_kernel_from_entry(&elf, "4.93", 100).unwrap();
    assert_eq!(run.stop, KernelRunStop::StepCap);
    let requests: Vec<_> = run
        .storage_requests
        .iter()
        .map(|r| (r.write, r.device, r.region, r.sector, r.count))
        .collect();
    assert_eq!(requests, [(false, 9, 2, 7, 8), (true, 10, 3, 5, 6)]);
}
