//! lv1's `storage_get_async_status` (hypercall 249): how lv1 gives the
//! partition a completed request of the storage bus's notification
//! device.
//!
//! For the notification device, a call returns the first completed
//! request of the partition, and then the word of its open slot. The
//! 4.93 kernel sends the call again until r3 is not 0.
//!
//! Facts: `docs/reference/facts/lv1/storage.md`, sections
//! `storage_get_async_status`, `The status method of the storage bus` and
//! `The 4.93 kernel's call of storage_get_async_status`.

use super::status::{LV1_NO_ENTRY, LV1_WRONG_STATE};

/// The handler of hypercall 249 in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StorageStatusHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `storage_get_async_status` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
///
/// The address is the entry of hypercall 249 in the live 4.93 hypercall
/// table ([`super::table::LIVE_TABLE_HANDLERS`]).
pub const STORAGE_STATUS_HANDLERS: &[StorageStatusHandler] = &[StorageStatusHandler {
    firmware: "4.93",
    handler: 0x30_93AC,
}];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn storage_status_handler(firmware: &str) -> Option<&'static StorageStatusHandler> {
    STORAGE_STATUS_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The status of a call for a device that does not exist:
/// `LV1_NO_ENTRY` (-6) [OFW-4.93 lv1 a:0x251F58].
pub const ASYNC_STATUS_NO_DEVICE_STATUS: i64 = LV1_NO_ENTRY;

/// The status of a call for a device that is not ready for the partition:
/// `LV1_WRONG_STATE` (-11) [OFW-4.93 lv1 a:0x251F28].
pub const ASYNC_STATUS_NOT_READY_STATUS: i64 = LV1_WRONG_STATE;

/// The status of a call to the notification device when the partition
/// has no completed request and no slot word: `LV1_NO_ENTRY` (-6)
/// [OFW-4.93 lv1 a:0x25600C].
pub const ASYNC_STATUS_NONE_STATUS: i64 = LV1_NO_ENTRY;

/// The request kind that the core asks the status method for
/// [OFW-4.93 lv1 a:0x251F20].
pub const ASYNC_STATUS_KIND: u8 = 0;

/// The bit of the open's r5 with which the status method reads the slot
/// word: the sign bit, which the method tests with a signed compare
/// [OFW-4.93 lv1 a:0x256060-0x256068] [OFW-4.93 lv1 a:0x2560AC-0x2560B4].
pub const ASYNC_STATUS_SLOT_WORD_FLAG: u64 = 1 << 63;

#[cfg(test)]
#[path = "tests/storage_status_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/storage_status_console_tests.rs"]
mod console_tests;
