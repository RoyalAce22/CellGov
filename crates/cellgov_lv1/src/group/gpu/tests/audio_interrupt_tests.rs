//! The end of a transfer reaches the kernel on the first outlet of the GPU
//! open.

use cellgov_event::UnitId;
use cellgov_ps3_abi::hw::audio_output::INTR_EN_0;
use cellgov_ps3_abi::lv1::call::END_OF_INTERRUPT_EXT;
use cellgov_ps3_abi::lv1::interrupt::IRQ_MASK_OFFSET;
use cellgov_time::GuestTicks;

use super::*;
use crate::group::gpu::display_event::tests::{machine, pause_on, store as store_bytes};
use crate::{
    DeviceInterrupt, HypercallRefusal, RunningThreads, SavedMsrs, GPU_AUDIO_INTERRUPT,
    GPU_LV1_AREA_BASE,
};

/// The bitmap of thread 1. No context has the block of slot 2.
const BITMAP: u64 = GPU_LV1_AREA_BASE + 0xC000 - 0x100;

/// The first outlet of the GPU open.
const OUTLET: u64 = 26;

/// The end of interrupt of plug 9 of thread 1 on the logical PPE 1.
const PLUG_9: [u64; 3] = [1, 1, 9];

/// The kernel's MSR at its idle `pause`: SF, EE, IR, DR and RI.
const KERNEL_MSR: u64 = 0x8000_0000_0000_8032;

/// A machine with a transfer of channel 1 that ended, and with the outlet on
/// plug 9 of the paused thread 1.
fn after_a_transfer(enable: u32) -> Machine {
    let mut machine = machine(&[0x200]);
    pause_on(&mut machine, BITMAP, &[(OUTLET, 9)]);
    let mask = u64::MAX.to_be_bytes();
    store_bytes(&mut machine, BITMAP + IRQ_MASK_OFFSET, &mask);
    machine
        .hv
        .route_device_line(GPU_AUDIO_LINE_BASE, GPU_AUDIO_INTERRUPT);
    assert!(store(&mut machine.mem, INTR_EN_0, enable));
    program(&mut machine.mem, 1, 0x3001_8000);
    assert!(store(&mut machine.mem, dmac(1, DMAC_KICK), 1));
    machine.mem.end_register_actions(RegisterTick(u64::MAX));
    machine
}

/// Gives the line of the audio device to the hypervisor, and returns the
/// number of threads that it wakes.
fn interrupt(machine: &mut Machine) -> Result<usize, HypercallRefusal> {
    let device = DeviceInterrupt {
        interrupt: GPU_AUDIO_INTERRUPT,
        line: line(&machine.mem),
        unit: UnitId::new(1),
        tick: GuestTicks::new(50_000),
    };
    let msrs = SavedMsrs([None, Some(KERNEL_MSR)]);
    let running = RunningThreads([None, None]);
    let answer = machine
        .hv
        .raise_device_interrupt(&device, &machine.mem, &msrs, &running)?;
    Ok(answer.map_or(0, |answer| answer.resumed.len()))
}

fn pending(machine: &Machine) -> bool {
    let ports = machine.hv.groups().interrupt().ports();
    ports.is_pending(OUTLET)
}

/// - [OFW-4.93 lv1 a:0x219820-0x21983C] ends the mask of the audio interrupt.
#[test]
fn the_end_of_a_transfer_interrupts_until_the_handler_clears_the_status() {
    // Each row: the enable, and the threads that the end of the transfer
    // wakes. Channel 1 has bit 2.
    for (enable, woken) in [(1 << 2, 1), (1 << 4, 0)] {
        let mut machine = after_a_transfer(enable);
        assert_eq!(interrupt(&mut machine), Ok(woken), "{enable:#x}");
        assert_eq!(pending(&machine), woken == 1, "{enable:#x}");
    }
    let mut machine = after_a_transfer(1 << 2);
    assert_eq!(interrupt(&mut machine), Ok(1));
    // A masked plug raises nothing at the return of the calls below.
    store_bytes(&mut machine, BITMAP + IRQ_MASK_OFFSET, &[0; 8]);
    assert_eq!(machine.call(END_OF_INTERRUPT_EXT, &PLUG_9), 0);
    assert!(pending(&machine), "the status is still set");
    assert!(store(&mut machine.mem, INTR_0, 1 << 2));
    assert_eq!(machine.call(END_OF_INTERRUPT_EXT, &PLUG_9), 0);
    assert!(!pending(&machine), "the handler cleared the status");
}
