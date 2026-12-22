//! Open flags, `CellFsStat` layout and path limits for `sys_fs`.

/// First file descriptor in the shared range for files and directories.
///
/// A title can store a descriptor in one byte. See [`LV2_FS_OBJECT_ID_LAST`] for the upper limit.
///
/// Facts: `lv2.fs.descriptor_reuse`, `lv2.fs.descriptor_sequence`.
pub const LV2_FS_OBJECT_ID_BASE: u32 = 3;

/// Last file descriptor in the shared range for files and directories.
/// If every descriptor in the range is in use, another open returns `CELL_EMFILE`.
///
/// Source: `lv2_error_codes_fs_more`.
pub const LV2_FS_OBJECT_ID_LAST: u32 = 255;

/// Fallback mount roots for `sys_fs_open` and `sys_fs_opendir`.
///
/// If no mount matches:
///
/// - A missing path under a listed root returns `CELL_ENOENT`.
/// - A path under another device root returns `CELL_ENOTMOUNTED`.
///
/// No capture reads under `/dev_flash2` or `/dev_flash3`; they follow the firmware flash layout.
/// `/dev_usb000` is not listed, because CellGov models no USB device.
///
/// Facts: `lv2.fs.unmounted_absolute_path`, `lv2.fs.no_disc`.
pub const GAME_PROCESS_MOUNTED_ROOTS: [&str; 6] = [
    "/dev_flash",
    "/dev_flash2",
    "/dev_flash3",
    "/dev_hdd0",
    "/app_home",
    "/host_root",
];

// Source for the open flags: `lv2_fs_constants`.

/// `CELL_FS_O_RDONLY`: open for reading.
pub const CELL_FS_O_RDONLY: u32 = 0o0;
/// `CELL_FS_O_WRONLY`: open for writing.
pub const CELL_FS_O_WRONLY: u32 = 0o1;
/// `CELL_FS_O_RDWR`: open for reading and writing.
pub const CELL_FS_O_RDWR: u32 = 0o2;
/// Mask for the access-mode subfield (`RDONLY | WRONLY | RDWR`). The
/// value itself opens.
pub const CELL_FS_O_ACCMODE: u32 = 0o3;
/// `CELL_FS_O_CREAT`: create file if it does not exist.
pub const CELL_FS_O_CREAT: u32 = 0o100;
/// `CELL_FS_O_EXCL`: combined with O_CREAT, fail with `CELL_EEXIST` if
/// the file exists.
pub const CELL_FS_O_EXCL: u32 = 0o200;
/// `CELL_FS_O_TRUNC`: truncate file on open.
pub const CELL_FS_O_TRUNC: u32 = 0o1000;
/// `CELL_FS_O_APPEND`: append on every write.
pub const CELL_FS_O_APPEND: u32 = 0o2000;
/// `CELL_FS_O_MSELF`: open the file as an MSELF archive. A file that is
/// not one is `CELL_ENOTMSELF`.
pub const CELL_FS_O_MSELF: u32 = 0o10000;

// -- Path length cap --

/// The longest a path may run below its first component, the device
/// it names (`/dev_hdd0`, `/dev_flash`), not counting the NUL. One byte
/// more is `CELL_ENAMETOOLONG`.
// The console capture of tests/micro/lv2/lv2_fs_path_limit_mount takes a
// path of 1033 bytes under /dev_hdd0 and 1034 under /dev_flash and
// refuses one byte more under each.
pub const CELL_FS_MAX_PATH_LENGTH: usize = 1024;

// -- CellFsStat wire format --

/// Wire size of the `CellFsStat` record `sys_fs_stat` and
/// `sys_fs_fstat` write: `{ s32 mode; s32 uid; s32 gid; s64 atime;
/// s64 mtime; s64 ctime; u64 size; u64 blksize }`, packed with no
/// padding. The `lv2_fs_answers` capture reads the size at offset 36
/// and the block size at offset 44, and the kernel leaves bytes 52 on
/// untouched; in the `lv2_fs_constants` capture `sys_fs_stat` and
/// `sys_fs_fstat` each write exactly 52 bytes over a filled buffer.
pub const CELL_FS_STAT_SIZE: u64 = 52;

/// Offset of `CellFsStat::size` in the packed record.
pub const CELL_FS_STAT_SIZE_OFFSET: usize = 36;

/// Offset of `CellFsStat::blksize` in the packed record.
pub const CELL_FS_STAT_BLKSIZE_OFFSET: usize = 44;

/// `CellFsStat::blksize` for a file or directory, as the
/// `lv2_fs_answers` capture reads it under `/dev_hdd0` and the
/// `lv2_fs_blksize` capture under `/dev_hdd0/game`, `/dev_flash` and
/// `/dev_usb000`. `/app_home` is unprobed.
pub const CELL_FS_BLOCK_SIZE: u64 = 512;

/// `CellFsStat::blksize` for a file or directory on the game disc
/// (`/dev_bdvd`), as the `lv2_fs_blksize` capture reads it.
pub const CELL_FS_DISC_BLOCK_SIZE: u64 = 2048;

/// The mount point of the game disc.
pub const CELL_FS_DISC_ROOT: &str = "/dev_bdvd";

// -- mode bits (subset that CellGov currently emits) --
//
// The console captures read 0x8180 for a file made with mode 0o600
// (lv2_fs_answers, lv2_fs_constants), 0x41C0 for a directory made with
// 0o700, and 0x81A4 for a file under /dev_flash: S_IFREG, S_IFDIR and
// the owner, group and other read bits, and owner-execute. No capture
// shows group- or other-execute.

/// `S_IFREG`: regular-file mode bit.
pub const CELL_FS_S_IFREG: u32 = 0x8000;
/// `S_IFDIR`: directory mode bit. The `lv2_fs_answers` capture reads
/// `0x41C0` for a directory made with mode `0o700`.
pub const CELL_FS_S_IFDIR: u32 = 0x4000;
/// `S_IRUSR`: owner-read.
pub const CELL_FS_S_IRUSR: u32 = 0x100;
/// `S_IRGRP`: group-read.
pub const CELL_FS_S_IRGRP: u32 = 0x020;
/// `S_IROTH`: other-read.
pub const CELL_FS_S_IROTH: u32 = 0x004;
/// `S_IXUSR`: owner-execute (search, on a directory).
pub const CELL_FS_S_IXUSR: u32 = 0x040;
/// `S_IXGRP`: group-execute.
pub const CELL_FS_S_IXGRP: u32 = 0x008;
/// `S_IXOTH`: other-execute.
pub const CELL_FS_S_IXOTH: u32 = 0x001;

// -- CellFsDirent wire format --

/// Wire size of `CellFsDirent`. The struct is
/// `{ u8 d_type; u8 d_namlen; char d_name[256] }` with the name
/// stored as a fixed 256-byte buffer (NUL-padded).
// The console capture of tests/micro/lv2/lv2_fs_constants: each readdir
// writes 258 bytes over a filled buffer and reports nread 258, and the
// call at the end of the directory writes 258 bytes too and reports 0.
pub const CELL_FS_DIRENT_SIZE: u64 = 258;

/// The longest name a path may carry, excluding the trailing NUL, and
/// so the longest `CellFsDirent::d_name` holds. A path naming a longer
/// one is `CELL_ENAMETOOLONG`.
// The console capture of tests/micro/lv2/lv2_fs_constants: sys_fs_stat of
// a 255-byte name answers ENOENT, of a 256-byte one ENAMETOOLONG.
pub const CELL_FS_MAX_FS_FILE_NAME_LENGTH: u8 = 255;

/// `d_type` for an unknown filesystem entry. No capture reads it.
pub const CELL_FS_TYPE_UNKNOWN: u8 = 0;
/// `d_type` for a directory, as the `lv2_fs_answers` and
/// `lv2_fs_constants` captures read it for `.` and `..`.
pub const CELL_FS_TYPE_DIRECTORY: u8 = 1;
/// `d_type` for a regular file, as the same captures read it.
pub const CELL_FS_TYPE_REGULAR: u8 = 2;
/// `d_type` for a symlink. No capture reads it: no probe has a symlink
/// to list.
pub const CELL_FS_TYPE_SYMLINK: u8 = 3;
