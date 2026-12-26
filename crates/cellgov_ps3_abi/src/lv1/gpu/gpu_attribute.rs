//! The call that runs one operation on the GPU, with no context.
//!
//! r3 selects the operation.
//!
//! Facts: `hcall:gpu_attribute`, `topic:lv1.gpu.display_object`.

use crate::lv1::status::{zero_extended, LV1_ILLEGAL_PARAMETER_VALUE, LV1_NOT_IMPLEMENTED};

/// The handler of hypercall 228 in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpuAttributeHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `gpu_attribute` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
pub const GPU_ATTRIBUTE_HANDLERS: &[GpuAttributeHandler] = &[GpuAttributeHandler {
    firmware: "4.93",
    handler: 0x21_027C,
}];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn gpu_attribute_handler(firmware: &str) -> Option<&'static GpuAttributeHandler> {
    GPU_ATTRIBUTE_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// Sets the output of a display head: r4 is the head and r5 the output, 0
/// or 1 [OFW-4.93 lv1 a:0x223B54-0x223B84].
pub const GPU_DISPLAY_OUTPUT: u64 = 0x1;

/// Sets whether a flip of a display head in flip mode 1 or 3 first reads GPU
/// register 0x600808 of the head's output: r4 is the head, and r5 is 0 for
/// no read [OFW-4.93 lv1 a:0x222EEC-0x222F24]
/// [OFW-4.93 lv1 a:0x224948-0x2249BC].
pub const GPU_DISPLAY_FLIP_CHECK: u64 = 0x2;

/// Couples the flips of the two display heads: r4 is 0 to uncouple them
/// [OFW-4.93 lv1 a:0x210A00-0x210A10] [OFW-4.93 lv1 a:0x223750-0x2237B0].
/// While they are coupled, a flip of one head flips both
/// [OFW-4.93 lv1 a:0x22491C-0x224924]
/// [OFW-4.93 lv1 a:0x224B80-0x224BA4].
pub const GPU_DISPLAY_COUPLED: u64 = 0x3;

/// Writes the low word of r5 in one of the GPU registers from 0x88280: r4
/// is the index of the register [OFW-4.93 lv1 a:0x2191DC-0x219264].
pub const GPU_REGISTER_88280: u64 = 0x100;

/// Gives 0 when the GPU is idle and an error when it is busy
/// [OFW-4.93 lv1 a:0x21079C-0x2107B8].
pub const GPU_IDLE_CHECK: u64 = 0x105;

/// Gives one value of a display head in r3: r4 is the head and r5 the
/// value [OFW-4.93 lv1 a:0x223454-0x22350C].
pub const GPU_DISPLAY_QUERY: u64 = 0x202;

/// Clears bits of two GPU registers, one for each output
/// [OFW-4.93 lv1 a:0x22388C-0x2238C0].
pub const GPU_DISPLAY_STOP: u64 = 0x203;

/// Clears a bit of a GPU register of the output of the display head in r4.
/// A head above 1 has no effect, and gets 0 too
/// [OFW-4.93 lv1 a:0x2233E8-0x223450] [OFW-4.93 lv1 a:0x2109C4-0x2109D0].
pub const GPU_DISPLAY_HEAD_STOP: u64 = 0x204;

/// The query of [`GPU_DISPLAY_QUERY`] for the byte at +74 plus 4 times the
/// head of lv1's display object [OFW-4.93 lv1 a:0x2234C0-0x2234CC].
pub const GPU_QUERY_BYTE_74: u32 = 1;

/// The query of [`GPU_DISPLAY_QUERY`] for the byte at +73 plus 4 times the
/// head of lv1's display object [OFW-4.93 lv1 a:0x2234D0-0x2234DC].
pub const GPU_QUERY_BYTE_73: u32 = 2;

/// The query of [`GPU_DISPLAY_QUERY`] for the flip mode of the head
/// [OFW-4.93 lv1 a:0x223500-0x22350C].
pub const GPU_QUERY_FLIP_MODE: u32 = 0x10;

/// The query of [`GPU_DISPLAY_QUERY`] for the output of the head
/// [OFW-4.93 lv1 a:0x2234F0-0x2234FC] [OFW-4.93 lv1 a:0x2231BC-0x2231F8].
pub const GPU_QUERY_OUTPUT: u32 = 0x11;

/// The value that the queries [`GPU_QUERY_BYTE_74`] and
/// [`GPU_QUERY_BYTE_73`] give for each head
/// [OFW-4.93 lv1 a:0x223FEC-0x223FF8].
pub const GPU_QUERY_BYTES: u64 = 2;

/// The r3 of [`GPU_DISPLAY_QUERY`] for a head above 1
/// [OFW-4.93 lv1 a:0x223454-0x22346C].
pub const GPU_QUERY_NO_HEAD: u64 = 0xFF;

/// The count of outputs, whose numbers are 0 and 1
/// [OFW-4.93 lv1 a:0x223B68-0x223B74].
pub const GPU_DISPLAY_OUTPUTS: u32 = 2;

/// The output of each display head after a GPU open
/// [OFW-4.93 lv1 a:0x223DCC-0x223DFC].
pub const GPU_DISPLAY_OUTPUTS_AT_OPEN: [u32; super::GPU_HEADS] = [0, 1];

/// Whether lv1 lets [`GPU_REGISTER_88280`] write the register `index`
/// [OFW-4.93 lv1 a:0x219220-0x21923C].
pub const fn gpu_register_88280_is_writable(index: u64) -> bool {
    matches!(index, 0 | 6 | 7 | 8 | 30 | 31)
}

/// The operations of lv1 that the 4.93 kernel does not send, ascending.
///
/// The operations 0x400 and 0x402 write a GPU register, and 0x401 and 0x403
/// read one. The operation 0x600 sets lv1's GPU state word
/// [OFW-4.93 lv1 a:0x210644-0x210664] [OFW-4.93 lv1 a:0x21091C-0x210960]
/// [OFW-4.93 lv1 a:0x210848-0x21086C] [OFW-4.93 lv1 a:0x210A18-0x210A3C]
/// [OFW-4.93 lv1 a:0x21074C-0x210760].
pub const GPU_ATTRIBUTE_UNSENT_OPERATIONS: [u64; 5] = [0x400, 0x401, 0x402, 0x403, 0x600];

/// The r3 of `gpu_attribute` when the partition holds no GPU open, and for
/// a refused head or output: `LV1_ILLEGAL_PARAMETER_VALUE` (-17),
/// zero-extended [OFW-4.93 lv1 a:0x21056C-0x210574]
/// [OFW-4.93 lv1 a:0x223B54-0x223B60] [OFW-4.93 lv1 a:0x222EF4-0x222F08].
pub const GPU_ATTRIBUTE_R3: u64 = zero_extended(LV1_ILLEGAL_PARAMETER_VALUE);

/// The r3 of `gpu_attribute` for an r3 that names no operation and for a
/// register that [`gpu_register_88280_is_writable`] refuses:
/// `LV1_NOT_IMPLEMENTED` (-20), zero-extended
/// [OFW-4.93 lv1 a:0x21066C-0x21068C] [OFW-4.93 lv1 a:0x2191EC-0x2191FC].
///
/// lv1 also returns it for the operations 0x104, 0x200 and 0x201
/// [OFW-4.93 lv1 a:0x210510-0x210770]. It returns it for 0x500 to 0x502
/// [OFW-4.93 lv1 a:0x2107BC-0x210A4C] unless the high byte of `sys.ac.misc2`
/// in its settings table is 1, 2 or 4 [OFW-4.93 lv1 a:0x20C758-0x20C818].
pub const GPU_ATTRIBUTE_UNKNOWN_R3: u64 = zero_extended(LV1_NOT_IMPLEMENTED);
