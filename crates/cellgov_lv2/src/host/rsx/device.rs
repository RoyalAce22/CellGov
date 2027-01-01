//! `sys_rsx_device_map` (675) dispatch.

use cellgov_diag::{Gap, System};
use cellgov_effects::{Effect, WritePayload};
use cellgov_event::UnitId;
use cellgov_mem::ByteRange;
use cellgov_ps3_abi::lv2::errno;
use cellgov_ps3_abi::lv2::rsx::device_map;

use crate::dispatch::Lv2Dispatch;
use crate::host::Lv2Host;
use cellgov_time::GuestTicks;

const _: () = assert!(
    device_map::ADDR + device_map::RESERVATION_SIZE <= Lv2Host::MMAPPER_REGION_START,
    "device_map::ADDR + RESERVATION_SIZE must end at or below \
     MMAPPER_REGION_START so device-map and mmapper allocations never alias"
);

impl Lv2Host {
    /// Writes [`device_map::ADDR`] to `dev_addr_ptr` as a big-endian u64 and returns `CELL_OK`.
    ///
    /// The address stays the same across calls. The syscall ignores `a2`.
    ///
    /// # Errors
    /// In precedence order:
    ///
    /// 1. `CELL_EINVAL` if `dev_id` is other than `8`.
    /// 2. `CELL_EFAULT` if `dev_addr_ptr` is null.
    ///
    /// The host records an invariant break for either error.
    pub(in crate::host) fn dispatch_sys_rsx_device_map(
        &mut self,
        dev_addr_ptr: u32,
        _a2_ptr: u32,
        dev_id: u32,
        requester: UnitId,
        tick: GuestTicks,
    ) -> Lv2Dispatch {
        if dev_id != 8 {
            self.log_invariant_break(
                "dispatch.sys_rsx_device_map_unsupported_dev_id",
                format_args!(
                    "sys_rsx_device_map dev_id={dev_id} \
                     (cellGcmInitPerfMon uses 7/9/10/11/12); returning CELL_EINVAL"
                ),
            );
            self.assume(Gap::not_modelled(
                System::Lv2,
                "an RSX device other than device 8",
            ));
            return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
        }
        if dev_addr_ptr == 0 {
            self.log_invariant_break(
                "dispatch.sys_rsx_device_map_null_dev_addr",
                format_args!(
                    "sys_rsx_device_map dev_addr OUT pointer is null; the 8-byte \
                     device address write at addr 0 would silently clobber the readable \
                     main region. Returning CELL_EFAULT."
                ),
            );
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        }
        let device_addr = u64::from(device_map::ADDR);
        let dev_addr_write = Effect::shared_write(
            ByteRange::contiguous_u32(dev_addr_ptr, 8),
            WritePayload::from_slice(&device_addr.to_be_bytes()),
            requester,
            tick,
        );
        Lv2Dispatch::Immediate {
            code: errno::CELL_OK.into(),
            effects: vec![dev_addr_write],
        }
    }
}

#[cfg(test)]
#[path = "tests/device_tests.rs"]
mod tests;
