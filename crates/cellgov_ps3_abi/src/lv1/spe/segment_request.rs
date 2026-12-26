//! The request of hypercall 99, as the 4.93 kernel makes it and waits for
//! it: the parameter block, the command queue and the event values.
//!
//! The kernel asks for one program segment of a SELF at a time. It gives
//! the encrypted bytes in blocks, one command for each block, and waits
//! for one event after the call and after each command. An event carries
//! one value.
//!
//! The kernel's code gives the layout. No source gives what the SPE program
//! itself chooses, and CellGov declares those values. Each constant here
//! that holds one says so.
//!
//! Facts: `topic:lv1.spe.self_request`.

/// The bytes of the parameter block, whose address is r4 of the call.
pub const SEGMENT_PARAMETER_BYTES: usize = 128;

/// The offset in the parameter block of the address of the SELF header.
pub const SEGMENT_PARAMETER_HEADER: usize = 8;

/// The offset in the parameter block of the address of the command queue's
/// head.
pub const SEGMENT_PARAMETER_QUEUE: usize = 16;

/// The offset in the parameter block of the segment's index in the segment
/// information table of the SELF. The doubleword holds 16 bits.
pub const SEGMENT_PARAMETER_INDEX: usize = 24;

/// The offset in the parameter block of the address that the plain bytes
/// of the segment go to.
///
/// That the SPE program writes the bytes there is an inference: the kernel
/// passes the address of the program header's memory, copies no block, and
/// uses the memory after the load.
pub const SEGMENT_PARAMETER_DESTINATION: usize = 32;

/// The offset in the parameter block of the address of the control record.
pub const SEGMENT_PARAMETER_RECORD: usize = 40;

/// The bytes of the control record.
///
/// Before the call, the kernel puts 32 bytes of 0 in the record, and then
/// the 32 bytes of the capability entry of the SELF's plain header, or 0
/// for a header with no such entry. After an accepted request it copies the
/// record to the process it loads.
///
/// Facts: `lv1.spe.self_request_record`, `lv1.spe.self_request_record_check`,
/// `lv1.spe.self_request_record_fill`.
pub const SEGMENT_RECORD_BYTES: usize = 64;

/// The bytes of the first half of the control record, for the capability
/// that the encrypted metadata of the SELF holds.
pub const SEGMENT_RECORD_CAPABILITY_BYTES: usize = SEGMENT_RECORD_BYTES / 2;

/// The largest SELF header that the kernel gives.
///
/// Facts: `lv1.spe.self_request_header_checks`.
pub const SEGMENT_HEADER_BYTES_MAX: u64 = 0x2000;

/// The offset in a SELF header of the header's own size, a doubleword.
///
/// Facts: `lv1.spe.self_request_header_checks`.
pub const SELF_HEADER_SIZE_OFFSET: usize = 16;

/// The bytes of one command.
pub const SEGMENT_COMMAND_BYTES: usize = 64;

/// The offset in a command of the size of its block, a word.
pub const SEGMENT_COMMAND_SIZE: usize = 4;

/// The offset in a command of the address of its block, a doubleword.
pub const SEGMENT_COMMAND_ADDRESS: usize = 8;

/// The offset in a command of its ready halfword.
pub const SEGMENT_COMMAND_READY: usize = 16;

/// The ready halfword of a command that the kernel queued.
pub const SEGMENT_COMMAND_IS_READY: u16 = 1;

/// The offset in a command of its last-block byte.
pub const SEGMENT_COMMAND_LAST: usize = 19;

/// The last-block byte of the segment's last command.
pub const SEGMENT_COMMAND_IS_LAST: u8 = 0xFF;

/// The offset in a command of its status word.
pub const SEGMENT_COMMAND_STATUS: usize = 20;

/// The offset in a command of the address of the next command, or 0.
pub const SEGMENT_COMMAND_NEXT: usize = 56;

/// The status word of a served command.
///
/// The kernel also takes 0x1003 as served. Its callers drop the one bit
/// that tells the two apart, so CellGov declares this value for each
/// command, the last one too.
///
/// Facts: `lv1.spe.self_request_command_status`, `lv1.spe.self_request_status_use`.
pub const SEGMENT_COMMAND_SERVED: u32 = 0x1002;

/// The event value of a step that succeeded.
///
/// The kernel takes the values 6, 10 and 44 as success after the call and
/// after a block, and treats them alike. No source tells which one the
/// console's SPE program gives. CellGov declares the lowest.
///
/// Facts: `lv1.spe.self_request_start_codes`, `lv1.spe.self_request_block_wait_codes`.
pub const SEGMENT_EVENT_ACCEPTED: u16 = 6;

/// The event value of a request that the service refuses.
///
/// After the call, the kernel turns the value into 0x80010017, the status
/// of a failed authentication. After a block, it stores the value in the
/// status word of the command and gives its caller the same status. Many
/// values do this, and no source tells which one the console's SPE program
/// gives for a missing key or a damaged segment. CellGov declares the
/// lowest for each refusal.
///
/// Facts: `lv1.spe.self_request_start_codes`, `lv1.spe.self_request_refused_block`.
pub const SEGMENT_EVENT_REFUSED: u16 = 14;

/// The completion code of a type 1 SPE whose program stopped itself with a
/// stop-and-signal instruction.
///
/// lv1 gives 4 or 8, by the SPU state at the stop. The kernel treats them
/// alike: it reads the event value from the stop code of the completion
/// status. CellGov declares 4.
///
/// Facts: `lv1.spe.type_1_request_end.completion_codes`, `lv1.spe.self_request_event_class_3`.
pub const SPE_COMPLETION_STOPPED: u64 = 4;

/// The transition event of the end of a type 1 SPE's request
/// [OFW-4.93 lv1 a:0x316AF0-0x316AF8].
pub const SPE_END_EVENT: u64 = 1;

/// The status doubleword of the shadow page of a type 1 SPE whose request
/// ended [OFW-4.93 lv1 a:0x2FACB4-0x2FAD5C].
pub const SPE_ENDED_STATUS: u64 = 0;
