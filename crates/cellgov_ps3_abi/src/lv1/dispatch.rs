//! What lv1's own `sc` (LEV=1) interrupt vector returns:
//! - the r3 for a number past the end of the hypercall table;
//! - the r3 for a problem-state call that the table entry does not
//!   allow;
//! - the r0 of every return;
//! - the CR7 and the LR of the return through `hrfid`, by firmware.
//!
//! The facts come from each firmware's `lv1.self`, decrypted offline and
//! read with `cellgov dev disasm`. The repository holds no byte of lv1,
//! only these facts.
//!
//! The vector is at the system-call interrupt address 0x0c00. At 3.15
//! and later, each firmware's dispatch block loads its own TOC address
//! into r2. This block loads the TOC 0x35A038
//! [OFW-4.93 lv1 a:0x0fa4-0x0fac].
//!
//! The vector returns each of its own statuses zero-extended: r3 holds
//! the status in its low word and 0 in its high word.
//!
//! Facts: `docs/reference/facts/lv1/dispatch.md`, section
//! `The vector by firmware`.

/// The r3 that lv1 returns for a hypercall number past the end of its
/// hypercall table: `LV1_NOT_IMPLEMENTED` (-20), zero-extended
/// [OFW-4.93 lv1 a:0x0c44].
///
/// The range check runs before the problem-state check, and a number
/// past the end gets this value from either processor state. This path
/// changes no register from r4 to r10.
///
/// Facts: `docs/reference/facts/lv1/dispatch.md`, sections
/// `The past-the-table status` and `The rfid return`.
pub const UNKNOWN_HYPERCALL_R3: u64 = 0x0000_0000_FFFF_FFEC;

/// The r3 that lv1 returns for a problem-state `sc 1` to a number in the
/// table whose entry is not problem-state callable: `LV1_NO_PRIVILEGE`
/// (-3), zero-extended [OFW-4.93 lv1 a:0x1088].
///
/// lv1 checks `SRR1[PR]` on entry. The caller continues with this r3.
///
/// Facts: `docs/reference/facts/lv1/dispatch.md`, section
/// `The problem-state refusal`.
pub const PROBLEM_STATE_DENIED_R3: u64 = 0x0000_0000_FFFF_FFFD;

/// The r0 that lv1 returns from every hypercall: the caller's TSRL.
///
/// The `lv1_sc_return_registers` capture shows this value after each of
/// its ten calls. Each return of the vector loads the saved TSRL into r0.
///
/// The value holds TP = 0b10 (medium) and FWDP = 0x4000. CellGov does not
/// model TSRL, so it gives every caller this value.
///
/// [CBE-Handbook p:307 s:10.4.5] TSRL bits 11:12 hold TP, the thread priority, with 0b10 for medium, and bits 44:63 hold FWDP, the forward-progress timer.
///
/// Facts: `docs/reference/facts/lv1/dispatch.md`, section `The caller's TSRL`.
pub const CALLER_TSRL: u64 = 0x0010_0000_0000_4000;

/// The firmware versions whose vector, on the return through `hrfid`,
/// calls a function that leaves `GT` in CR7.
///
/// Facts: `docs/reference/facts/lv1/dispatch.md`, section
/// `The CR7 of the hrfid return`.
pub const HRFID_CR7_FIRMWARE: &[&str] = &["3.15", "3.41", "3.70", "4.93"];

/// The firmware versions whose return through `hrfid` does not call
/// the function of [`HRFID_CR7_FIRMWARE`], and so leaves CR7 as the
/// handler left it.
///
/// Facts: `docs/reference/facts/lv1/dispatch.md`, section
/// `The CR7 of the hrfid return`.
pub const HRFID_KEEPS_CR7_FIRMWARE: &[&str] = &["1.50", "1.94"];

/// The LR that the return through `hrfid` leaves at a firmware of
/// [`HRFID_CR7_FIRMWARE`]: the address after the return's last `bnel`.
///
/// The `bnel` is at [OFW-4.93 lv1 a:0x1050].
///
/// [PPC-Book1 p:24 s:2.4] A branch with LK = 1 sets LR to CIA + 4.
///
/// Facts: `docs/reference/facts/lv1/dispatch.md`, section
/// `The LR of the hrfid return`.
pub const HRFID_LR: u64 = 0x1054;

/// The LR that the return through `hrfid` leaves at a firmware of
/// [`HRFID_EARLY_LR_FIRMWARE`]: the address after the return's last
/// `bnel`, at [OFW-1.50 lv1 a:0x0A98] and [OFW-1.94 lv1 a:0x0A98].
///
/// [PPC-Book1 p:24 s:2.4] A branch with LK = 1 sets LR to CIA + 4.
pub const HRFID_EARLY_LR: u64 = 0x0A9C;

/// The firmware versions whose return through `hrfid` makes its last
/// `bnel` at 0x0A98, and so leaves [`HRFID_EARLY_LR`] in LR.
///
/// From 2.20 on, the return leaves [`HRFID_LR`].
///
/// Facts: `docs/reference/facts/lv1/dispatch.md`, section
/// `The LR of the hrfid return`.
pub const HRFID_EARLY_LR_FIRMWARE: &[&str] = &[
    "1.02", "1.10", "1.11", "1.30", "1.31", "1.32", "1.50", "1.51", "1.54", "1.60", "1.70", "1.80",
    "1.81", "1.82", "1.90", "1.92", "1.93", "1.94", "2.00", "2.01", "2.10", "2.17",
];

#[cfg(test)]
#[path = "tests/dispatch_tests.rs"]
mod tests;
