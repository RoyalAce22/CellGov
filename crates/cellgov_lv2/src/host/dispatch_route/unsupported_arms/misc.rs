//! Unsupported arms whose whole behaviour is a single answer.

use cellgov_diag::{Gap, System};
use cellgov_event::UnitId;
use cellgov_ps3_abi::lv2::errno;

use crate::dispatch::Lv2Dispatch;
use crate::host::Lv2Host;

impl Lv2Host {
    /// `sys_tty_read` (402): returns EIO (matches retail LV2 outside
    /// debug-console mode).
    pub(in crate::host::dispatch_route) fn dispatch_tty_read(&self) -> Lv2Dispatch {
        Lv2Dispatch::immediate(errno::CELL_EIO.into())
    }

    /// DEX-only slot (462): retail liblv2 takes its fallback path on
    /// ENOSYS.
    pub(in crate::host::dispatch_route) fn dispatch_uns_func_462(&self) -> Lv2Dispatch {
        Lv2Dispatch::immediate(errno::CELL_ENOSYS.into())
    }

    /// `sys_hid_manager_is_process_permission_root` (512): 1 when
    /// `pid` (the low word of the first argument) is the caller's own,
    /// else 0.
    ///
    /// The `lv2_usbd_config_hid` capture shows 1 for a game process's
    /// own pid and 0 for pid 1. The answer for another live process is
    /// not captured.
    pub(in crate::host::dispatch_route) fn dispatch_hid_is_root(
        &mut self,
        pid: u64,
        requester: UnitId,
    ) -> Lv2Dispatch {
        let pid = pid as u32;
        let own = pid == self.state.processes.process_of_unit(requester);
        let other = self.state.processes.get(pid).filter(|_| !own);
        if other.is_some_and(|entry| entry.exit_status.is_none()) {
            self.assume(Gap::not_modelled(
                System::Lv2,
                "the HID permission of another process",
            ));
        }
        Lv2Dispatch::immediate(u64::from(own))
    }

    /// Returns `CELL_OK` for the unmodelled YCON operation.
    ///
    /// CellGov records an invariant break for each call. The kernel's response to firmware calls is unestablished.
    pub(in crate::host::dispatch_route) fn dispatch_gamepad_ycon_if(&mut self) -> Lv2Dispatch {
        self.log_invariant_break(
            "dispatch.gamepad_ycon_if_stub",
            format_args!(
                "sys_gamepad_ycon_if: unmodelled, returning CELL_OK without \
                 touching the YCON interface"
            ),
        );
        Lv2Dispatch::immediate(0)
    }

    /// Returns `CELL_OK` and leaves RSX state unchanged.
    /// CellGov records an invariant break for each call.
    /// The console capture reports `CELL_EINVAL` for package IDs 0 and `0xDEAD`.
    /// The kernel's answer for the packages that firmware sends is unprobed.
    ///
    /// Facts: `lv2.rsx.attribute_unknown_package`.
    pub(in crate::host::dispatch_route) fn dispatch_rsx_attribute(&mut self) -> Lv2Dispatch {
        self.log_invariant_break(
            "dispatch.rsx_attribute_stub",
            format_args!("sys_rsx_attribute: stub returning CELL_OK with no state change"),
        );
        Lv2Dispatch::immediate(0)
    }
}
