//! The facts of lv1's settings table: the named values that lv1 reads
//! before it opens the GPU.
//!
//! The table has 128 rows of 40 bytes from +16 of its base. A row holds a
//! name of up to 32 bytes, then the name's value in 8 bytes. A lookup
//! that finds no row leaves the caller's default in place.
//!
//! lv1 fills the table from the first text of its loader parameter
//! block, then from a second text of the block or from lv1's own default
//! text. Each line of a text is `name = value`. When two texts give one
//! name, the lookup finds the value of the first text.
//!
//! No lv1 read and no console capture shows the loader's block. No
//! source shows the value of a name that the default text does not give,
//! or a value of the block that comes before the default text.
//!
//! Facts: `docs/reference/facts/lv1/gpu.md`, sections `The settings table`,
//! `The settings lookup`, `The settings insert`, `The settings parse`,
//! `The settings load` and `The default text`.

/// The value of `sys.lv1.rsxenable` in lv1's default text.
///
/// Facts: `docs/reference/facts/lv1/gpu.md`, section `The default text`.
pub const DEFAULT_RSX_ENABLE: u64 = 3;

/// The value of `sys.lv1.rsxdebug` in lv1's default text.
///
/// Facts: `docs/reference/facts/lv1/gpu.md`, section `The default text`.
pub const DEFAULT_RSX_DEBUG: u64 = 0;

/// The value of the GPU boot mode when the settings table holds no
/// `sys.boot.gos` row.
///
/// The `gpu_open` handler puts 0 in its word before the lookup
/// [OFW-4.93 lv1 a:0x20E948-0x20E94C], and the default text gives no
/// `sys.boot.gos` line.
pub const DEFAULT_BOOT_MODE: u64 = 0;
