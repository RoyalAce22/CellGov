//! Defines events and buffer layouts for `sys_usbd` (syscalls 530 through 541).
//! The event codes and per-handle transfer limit lack confirmation from a console capture.

use super::errno::Lv2ErrCode;

/// Error when `sys_usbd_unregister_ldd` finds no registration for the product.
///
/// Source: `lv2_usbd_config_hid`.
pub const SYS_USBD_ERROR_PRODUCT_NOT_REGISTERED: Lv2ErrCode = Lv2ErrCode {
    code: 0x8011_1006,
    symbol: "SYS_USBD_ERROR_PRODUCT_NOT_REGISTERED",
    description: "The product string names no registered logical device driver",
};

/// `sys_usbd_receive_event` arg1: a device was attached.
pub const SYS_USBD_ATTACH: u64 = 1;

/// `sys_usbd_receive_event` arg1: a device was detached.
pub const SYS_USBD_DETACH: u64 = 2;

/// `sys_usbd_receive_event` arg1: a transfer completed.
pub const SYS_USBD_TRANSFER_COMPLETE: u64 = 3;

/// `sys_usbd_receive_event` arg1: the driver is finalizing; the
/// callback thread that receives it exits its loop.
pub const SYS_USBD_TERMINATE: u64 = 4;

/// Bytes per device record in a `sys_usbd_get_device_list` buffer.
///
/// Facts: `lv2.usbd.short_device_list`.
pub const SYS_USBD_DEVICE_RECORD_LEN: usize = 4;

/// Transfer slots the driver keeps per handle.
pub const SYS_USBD_MAX_TRANSFERS: u32 = 0x44;
