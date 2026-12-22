//! lv1's `storage_read` (hypercall 245): the statuses of the reads it
//! refuses, and its notification read of device -1.
//!
//! The notification read takes the paths of the event mask bits in the
//! order type-0, device, queued. Without a path to take, the request
//! waits.
//!
//! Facts: `docs/reference/facts/lv1/storage.md`, sections `storage_read`,
//! `The notification read` and `The device report`.

use super::status::{LV1_ILLEGAL_PARAMETER_VALUE, LV1_NO_ENTRY, LV1_WRONG_STATE};

/// The handler of hypercall 245 in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StorageReadHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `storage_read` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
///
/// The address is the entry of hypercall 245 in the live 4.93 hypercall
/// table ([`super::table::LIVE_TABLE_HANDLERS`]).
pub const STORAGE_READ_HANDLERS: &[StorageReadHandler] = &[StorageReadHandler {
    firmware: "4.93",
    handler: 0x30_8B88,
}];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn storage_read_handler(firmware: &str) -> Option<&'static StorageReadHandler> {
    STORAGE_READ_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The status of a read of a device that does not exist:
/// `LV1_NO_ENTRY` (-6).
///
/// The read core returns it at [OFW-4.93 lv1 a:0x2515C0] in these cases:
/// - the device id is above
///   [`super::storage::STORAGE_DEVICE_ID_MAX`] and is not
///   [`super::storage::STORAGE_NOTIFICATION_DEVICE_ID`];
/// - the device's object pointer is null.
pub const STORAGE_READ_NO_DEVICE_STATUS: i64 = LV1_NO_ENTRY;

/// The status of a read of a device that is not ready: `LV1_WRONG_STATE`
/// (-11).
///
/// The read core returns it at [OFW-4.93 lv1 a:0x251580] when slot 6 of
/// the device's virtual table answers false.
pub const STORAGE_READ_NOT_READY_STATUS: i64 = LV1_WRONG_STATE;

/// The start sector that the notification read method accepts.
///
/// The method compares r6, the call's r5, with 0
/// [OFW-4.93 lv1 a:0x25934C].
pub const NOTIFY_READ_START_SECTOR: u64 = 0;

/// The sector count that the notification read method accepts.
///
/// The method compares r7, the call's r6, with 1
/// [OFW-4.93 lv1 a:0x259354].
pub const NOTIFY_READ_SECTOR_COUNT: u64 = 1;

/// The flags that the notification read method accepts.
///
/// The method compares r8, the call's r7, with 0
/// [OFW-4.93 lv1 a:0x25935C].
pub const NOTIFY_READ_FLAGS: u64 = 0;

/// The status of a notification read whose start sector, sector count or
/// flags the method does not accept: `LV1_ILLEGAL_PARAMETER_VALUE` (-17)
/// [OFW-4.93 lv1 a:0x2593DC].
pub const NOTIFY_READ_BAD_REQUEST_STATUS: i64 = LV1_ILLEGAL_PARAMETER_VALUE;

/// The status of a notification read from a partition that no open
/// record holds: `LV1_NO_ENTRY` (-6) [OFW-4.93 lv1 a:0x259394].
pub const NOTIFY_READ_NO_RECORD_STATUS: i64 = LV1_NO_ENTRY;

/// The event mask bit of type-0 events [OFW-4.93 lv1 a:0x25946C].
pub const NOTIFY_READ_TYPE0_EVENT_BIT: u64 = 1;

/// The event mask bit of device reports [OFW-4.93 lv1 a:0x259524].
pub const NOTIFY_READ_DEVICE_EVENT_BIT: u64 = 2;

/// The event mask bit of queued events [OFW-4.93 lv1 a:0x2595EC].
pub const NOTIFY_READ_QUEUED_EVENT_BIT: u64 = 4;

/// The doubleword at +0 of the buffer of a device report
/// [OFW-4.93 lv1 a:0x259560] [OFW-4.93 lv1 a:0x259568].
pub const NOTIFY_READ_DEVICE_EVENT: u64 = 1;

/// The offset in the buffer of a device report's table entry, whose four
/// doublewords end at +40 [OFW-4.93 lv1 a:0x259590]
/// [OFW-4.93 lv1 a:0x2595CC].
pub const NOTIFY_READ_ENTRY_OFFSET: u64 = 8;

/// The status with which a device report completes its request
/// [OFW-4.93 lv1 a:0x259588].
pub const NOTIFY_READ_COMPLETION_STATUS: u64 = 0;

#[cfg(test)]
#[path = "tests/storage_read_tests.rs"]
mod tests;
