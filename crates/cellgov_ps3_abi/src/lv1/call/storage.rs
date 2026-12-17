//! The numbers of the storage device hypercalls.

/// `storage_read`: six inputs and one output.
/// - r3 is the id of a device of the storage bus, or -1 for the
///   notification device.
/// - r4 is the id of a region of that device.
/// - r5 is the start sector.
/// - r6 is the sector count.
/// - r7 is the flags.
/// - r8 is the logical partition address of the buffer.
/// - The output r4 is the tag of the request.
///
/// The lv1 handler [OFW-4.93 lv1 a:0x308B88] reads the inputs in this
/// form [OFW-4.93 lv1 a:0x308B98-0x308BD4]; see
/// [`crate::lv1::storage_read`].
pub const STORAGE_READ: u64 = 245;

/// `storage_write`: six inputs and one output.
/// - r3 is the id of a device of the storage bus, or -1 for the
///   notification device.
/// - r4 is the id of a region of that device.
/// - r5 is the start sector.
/// - r6 is the sector count.
/// - r7 is the flags.
/// - r8 is the logical partition address of the data.
/// - The output r4 is the tag of the request.
///
/// The lv1 handler [OFW-4.93 lv1 a:0x308A08] reads the inputs in this
/// form [OFW-4.93 lv1 a:0x308A18-0x308A54]; see [`crate::lv1::storage`].
pub const STORAGE_WRITE: u64 = 246;

/// `storage_send_device_command`: six inputs and one output.
/// - r3 is the id of a device of the storage bus, or -1 for the
///   notification device.
/// - r4 is the command id.
/// - r5 is the logical partition address of the command buffer.
/// - r6 is the command buffer's length in bytes.
/// - r7 is the logical partition address of the data buffer.
/// - r8 is the data buffer's length in bytes.
/// - The output r4 is the tag of the request.
///
/// The lv1 handler [OFW-4.93 lv1 a:0x3094E4] reads the inputs in this
/// form [OFW-4.93 lv1 a:0x3094F4-0x309530]; see
/// [`crate::lv1::storage_command`].
pub const STORAGE_SEND_DEVICE_COMMAND: u64 = 248;

/// `storage_get_async_status`: one input and two outputs.
/// - r3 is the id of a device of the storage bus, or -1 for the
///   notification device.
/// - The output r4 is the tag of a completed request, or -1 for the
///   word of the partition's open slot.
/// - The output r5 is the status of that request, or that word.
///
/// The lv1 handler [OFW-4.93 lv1 a:0x3093AC] reads r3 at
/// [OFW-4.93 lv1 a:0x3093C0]; see [`crate::lv1::storage_status`].
pub const STORAGE_GET_ASYNC_STATUS: u64 = 249;

/// `storage_create_region`: five inputs and two outputs.
/// - r3 is the id of a device of the storage bus, or -1 for the
///   notification device.
/// - r4 is the start sector.
/// - r5 is the sector count.
/// - r6 must be 0.
/// - r7 is the `ss.laid` value that the region's first access entry
///   names.
/// - The output r4 is the id of the new region.
/// - The output r5 is the tag of the request.
///
/// The lv1 handler [OFW-4.93 lv1 a:0x3090F4] reads the inputs in this
/// form [OFW-4.93 lv1 a:0x30912C-0x3091D8]; see
/// [`crate::lv1::storage_region`].
pub const STORAGE_CREATE_REGION: u64 = 250;

/// `storage_delete_region`: two inputs and one output.
/// - r3 is the id of a device of the storage bus, or -1 for the
///   notification device.
/// - r4 is the region id. Region 0 asks for the regions after the
///   first, or after the second when the region manager's word at +16
///   is not 0.
/// - The output r4 is the tag of the region table write.
///
/// The lv1 handler [OFW-4.93 lv1 a:0x308FB4] reads the inputs in this
/// form [OFW-4.93 lv1 a:0x308FC4] [OFW-4.93 lv1 a:0x308FE0]
/// [OFW-4.93 lv1 a:0x309054-0x30906C]; see
/// [`crate::lv1::storage_region_delete`].
pub const STORAGE_DELETE_REGION: u64 = 251;

/// `storage_set_region_acl`: four inputs and one output.
/// - r3 is the id of a device of the storage bus, or -1 for the
///   notification device.
/// - r4 is the region id.
/// - r5 is the `ss.laid` value of the partition that the access entry
///   names.
/// - r6 is the entry's rights, or 0 to remove the entry.
/// - The output r4 is the tag of the region table write.
///
/// The lv1 handler [OFW-4.93 lv1 a:0x308D08] reads the inputs in this
/// form [OFW-4.93 lv1 a:0x308D18-0x308D40]; see
/// [`crate::lv1::storage_region_acl_set`].
pub const STORAGE_SET_REGION_ACL: u64 = 252;

/// `storage_get_region_acl`: three inputs and two outputs.
/// - r3 is the id of a device of the storage bus, or -1 for the
///   notification device.
/// - r4 is the region id.
/// - r5 is the index of the region's access entry.
/// - The output r4 is the `ss.laid` value that the entry names.
/// - The output r5 is the entry's rights.
///
/// The lv1 handler [OFW-4.93 lv1 a:0x308E5C] reads the inputs in this
/// form [OFW-4.93 lv1 a:0x308E6C-0x308F28]; see
/// [`crate::lv1::storage_region_acl`].
pub const STORAGE_GET_REGION_ACL: u64 = 253;
