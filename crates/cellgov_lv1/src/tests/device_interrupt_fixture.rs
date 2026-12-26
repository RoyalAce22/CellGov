//! 4.93 group states in which hypercall 120 bound an irq outlet to a
//! device interrupt, for the tests of the device interrupt's event.

use cellgov_effects::{Effect, WritePayload};
use cellgov_event::UnitId;
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory, Line};
use cellgov_ps3_abi::lv1::interrupt::IRQ_MASK_OFFSET;
use cellgov_ps3_abi::lv1::ppe::game_os_logical_ppe_id;
use cellgov_time::GuestTicks;

use super::DeviceInterrupt;
use crate::group::interrupt::bitmap::{IrqStateBitmapKey, IrqStateBitmapRegistration};
use crate::group::interrupt::event_port::EventReceivePort;
use crate::group::interrupt::io_irq_outlet::IoIrqBinding;
use crate::group::interrupt::pause::PausedThread;
use crate::group::interrupt::InterruptChange;
use crate::group::state::GroupStates;
use crate::return_path::{ExternalDelivery, ExternalRaise};

/// The 4.93 row of interrupt 16 gives outlet 30
/// (`GAME_OS_IO_IRQ_OUTLETS`).
pub(crate) const INTERRUPT: u64 = 16;

pub(crate) const OUTLET: u64 = 30;

pub(crate) const UNIT: UnitId = UnitId::new(3);

pub(crate) const TICK: GuestTicks = GuestTicks::new(77);

pub(crate) const THREAD_1_BITMAP: u64 = 0x0036_9200;

pub(crate) const PLUG: u8 = 9;

/// Plug 9 is bit 63 - 9 of status doubleword 0 (`plug_status_bit`).
pub(crate) const PLUG_BIT: u64 = 1 << 54;

/// The 4.93 kernel's MSR at its idle `pause`: SF, EE, IR, DR and RI.
pub(crate) const KERNEL_MSR: u64 = 0x8000_0000_0000_8032;

/// lv1's raise clears bits 48 to 63 of [`KERNEL_MSR`] and keeps SF
/// [OFW-4.93 lv1 a:0x18FC-0x1914], and enters 0x500
/// [OFW-4.93 lv1 a:0x2C3DB8].
pub(crate) const DELIVERY: ExternalRaise = ExternalRaise::Deliver(ExternalDelivery {
    vector: 0x500,
    msr: 0x8000_0000_0000_0000,
});

pub(crate) const UNKNOWN_LINE: &str =
    "an unknown request line of a device interrupt whose irq outlet is bound";

pub(crate) fn key() -> IrqStateBitmapKey {
    IrqStateBitmapKey {
        ppe_id: game_os_logical_ppe_id("4.93").expect("the 4.93 logical PPE id"),
        thread: 1,
    }
}

pub(crate) fn device(line: Line) -> DeviceInterrupt {
    DeviceInterrupt {
        interrupt: INTERRUPT,
        line,
        unit: UNIT,
        tick: TICK,
    }
}

/// Group states where thread 1 registered its bitmap, outlet 30 is
/// constructed and bound to interrupt 16, and the changes `more` follow.
pub(crate) fn bound(more: &[InterruptChange]) -> GroupStates {
    let mut groups = GroupStates::default();
    let base = [
        InterruptChange::BitmapRegistered(IrqStateBitmapRegistration {
            key: key(),
            lpar_address: THREAD_1_BITMAP,
        }),
        InterruptChange::OutletConstructed(EventReceivePort::new(OUTLET)),
        InterruptChange::OutletBound(IoIrqBinding {
            interrupt: INTERRUPT,
            outlet: OUTLET,
        }),
    ];
    for change in base.iter().chain(more) {
        groups.apply((*change).into());
    }
    groups
}

/// The connection of outlet 30 to plug 9 of thread 1.
pub(crate) fn connected() -> InterruptChange {
    InterruptChange::OutletPlugConnect(EventReceivePort {
        id: OUTLET,
        connection: Some(key()),
        plug: PLUG,
    })
}

/// The pause of thread 1 with no decrementer wake.
pub(crate) fn paused() -> InterruptChange {
    InterruptChange::ThreadPaused(PausedThread {
        thread: 1,
        decrementer_wakes: false,
        decrementer_expiry: None,
    })
}

/// Storage that holds `mask` in mask doubleword 0 of thread 1's bitmap.
pub(crate) fn storage(mask: u64) -> GuestMemory {
    let mut storage = GuestMemory::new(0x0037_0000);
    let address = THREAD_1_BITMAP + IRQ_MASK_OFFSET;
    let range = ByteRange::new(GuestAddr::new(address), 8).expect("the mask doubleword");
    storage
        .apply_commit(range, &mask.to_be_bytes())
        .expect("the mask write");
    storage
}

/// The write of [`PLUG_BIT`] to status doubleword 0 of thread 1's bitmap.
pub(crate) fn status_write() -> Effect {
    Effect::SharedWriteIntent {
        range: ByteRange::new(GuestAddr::new(THREAD_1_BITMAP), 8).expect("the status doubleword"),
        bytes: WritePayload::new(PLUG_BIT.to_be_bytes().to_vec()),
        source: UNIT,
        source_time: TICK,
    }
}
