//! The header and file-table layout of the decrypted image of `CORE_OS_PACKAGE.pkg`, which is
//! an SCE-wrapped package.
//!
//! Facts: `topic:core_os_file_table`.
//!
//! The reference console's NOR flash holds the same layout in both
//! banks, `ros0` at flash offset 0xC0010 and `ros1` at 0x7C0010: the
//! format word 1, the +8 word 0, and 0x30-byte entries. Each bank
//! declares an image length of 7340000 bytes, its 0x700000-byte region
//! less 0x20.
//!
//! - Before custom firmware, both banks name the package's 25 files with
//!   the package's sizes, and `lv2_kernel.self` carries the package's
//!   SHA-256.
//! - With the reference profile's custom firmware installed, `ros1`
//!   still holds that image. `ros0` names 26 files: the package's 25
//!   names in their order, 18 of them with other sizes, among them
//!   `lv2_kernel.self` (1522976 bytes, SHA-256
//!   d0b4709626b4af3ae890e70eaef9d975d9d6240325ba90e72e7e7d119eb02043),
//!   and `lv2Pkernel.self` (1591152 bytes) after it.
//!
//! Only these fields come from the flash; the image itself stays out of
//! the repository.

/// Name of the CoreOS package inside the `update_files` payload.
pub const CORE_OS_PACKAGE_NAME: &str = "CORE_OS_PACKAGE.pkg";

/// Bytes of the fixed header at image offset 0.
///
/// Four big-endian words:
///
/// - a format word, observed as 1
/// - the entry count
/// - a word observed as 0
/// - the image length in bytes
pub const CORE_OS_HEADER_SIZE: usize = 0x10;

/// Image offset of the header's format word.
pub const CORE_OS_FORMAT_OFFSET: usize = 0x00;

/// The format word every package read so far opens with.
pub const CORE_OS_FORMAT_WORD: u32 = 1;

/// Image offset of the header's entry-count word.
pub const CORE_OS_ENTRY_COUNT_OFFSET: usize = 0x04;

/// Image offset of the header's image-length word.
pub const CORE_OS_IMAGE_LENGTH_OFFSET: usize = 0x0C;

/// Bytes of one file-table entry: a `u64` offset, a `u64` size, and
/// a NUL-padded name.
pub const CORE_OS_ENTRY_SIZE: usize = 0x30;

/// Entry offset of the file's `u64` image offset.
pub const CORE_OS_ENTRY_OFFSET_FIELD: usize = 0x00;

/// Entry offset of the file's `u64` size.
pub const CORE_OS_ENTRY_SIZE_FIELD: usize = 0x08;

/// Entry offset of the NUL-padded name field.
pub const CORE_OS_ENTRY_NAME_FIELD: usize = 0x10;

/// Bytes of the name field.
pub const CORE_OS_ENTRY_NAME_SIZE: usize = 0x20;

const _: () = assert!(CORE_OS_ENTRY_NAME_FIELD + CORE_OS_ENTRY_NAME_SIZE == CORE_OS_ENTRY_SIZE);

/// File-table name of the LV2 kernel.
pub const LV2_KERNEL_SELF: &str = "lv2_kernel.self";

/// File-table name of the hypervisor.
pub const LV1_SELF: &str = "lv1.self";

/// The link address of the LV2 kernel's first PT_LOAD segment.
///
/// Facts: `format.core_os.lv2_link_base`.
pub const LV2_KERNEL_LINK_BASE: u64 = 0x8000_0000_0000_0000;
