//! PowerPC encoders for the syscall stubs CellGov writes into guest memory.
//!
//! Facts: `topic:ppu_syscall_stub`.

/// Opcode field of `sc` (bits 0..6 from MSB).
///
/// [PPC-Book1 p:26 s:2.4.2 System Call Instruction] sc primary opcode = 17, SC-form.
const SC_OPCODE: u32 = 17 << 26;

/// User-mode LEV field value. Only bit 26 of the instruction is active.
///
/// [PPC-Book1 p:26 s:2.4.2 System Call Instruction] bits 20:25 reserved; LEV occupies bit 26 (in app programs LEV=0).
const SC_LEV_USER: u32 = 0 << 5;

/// Mandatory `1` at bit 30 from MSB (bit 1 from LSB).
///
/// [PPC-Book1 p:26 s:2.4.2 System Call Instruction] SC-form layout pins a 1 at bit 30.
const SC_BIT_30_MANDATORY: u32 = 1 << 1;

/// First `lis` immediate whose sign bit extends into the upper half of the GPR.
///
/// [PPC-Book1 p:51 s:3.3 Add Immediate Shifted] addis result is EXTS(SI||0x0000); SI bit 0 set sign-extends through the upper 32 bits in 64-bit mode.
const LIS_SIGN_SAFE_LIMIT: u32 = 0x8000_0000;

/// Encodes `lis r11, hi; ori r11, r11, lo; sc 0` as 12 big-endian bytes.
///
/// # Panics
///
/// In debug builds, panics if `syscall_num >= 0x8000_0000`: `lis`
/// sign-extends bit 31 into the upper 32 bits of r11.
#[inline]
pub const fn encode_lis_ori_sc(syscall_num: u32) -> [u8; 12] {
    debug_assert!(
        syscall_num < LIS_SIGN_SAFE_LIMIT,
        "syscall_num bit 31 set would sign-extend through the upper 32 bits of r11; \
         use a zero-extension materialization sequence instead",
    );
    let hi = (syscall_num >> 16) & 0xFFFF;
    let lo = syscall_num & 0xFFFF;
    // [PPC-Book1 p:51 s:3.3 Add Immediate Shifted] addis primary opcode = 15, D-form, EXTS(SI||0x0000); lis is `addis Rx,0,value`.
    let lis: u32 = (15 << 26) | (11 << 21) | hi;
    // [PPC-Book1 p:66 s:3.3 OR Immediate] ori primary opcode = 24, D-form, zero-extends UI (no sign-extend).
    let ori: u32 = (24 << 26) | (11 << 21) | (11 << 16) | lo;
    let sc: u32 = SC_OPCODE | SC_LEV_USER | SC_BIT_30_MANDATORY;
    let lis_b = lis.to_be_bytes();
    let ori_b = ori.to_be_bytes();
    let sc_b = sc.to_be_bytes();
    [
        lis_b[0], lis_b[1], lis_b[2], lis_b[3], ori_b[0], ori_b[1], ori_b[2], ori_b[3], sc_b[0],
        sc_b[1], sc_b[2], sc_b[3],
    ]
}

/// Encodes `li r11, syscall_num; sc 0` as 8 big-endian bytes.
///
/// # Panics
///
/// In debug builds, panics if `syscall_num >= 0x8000`: `li`
/// sign-extends bit 15 of its immediate into r11.
#[inline]
pub const fn encode_li_sc(syscall_num: u16) -> [u8; 8] {
    debug_assert!(
        syscall_num < 0x8000,
        "syscall_num bit 15 set would sign-extend through r11; use encode_lis_ori_sc",
    );
    // [PPC-Book1 p:51 s:3.3 Add Immediate] addi primary opcode = 14, D-form; li is `addi Rx,0,value`, and RA=0 reads as the value 0.
    let li: u32 = (14 << 26) | (11 << 21) | (syscall_num as u32);
    let sc: u32 = SC_OPCODE | SC_LEV_USER | SC_BIT_30_MANDATORY;
    let li_b = li.to_be_bytes();
    let sc_b = sc.to_be_bytes();
    [
        li_b[0], li_b[1], li_b[2], li_b[3], sc_b[0], sc_b[1], sc_b[2], sc_b[3],
    ]
}

/// PPC `blr` (branch to LR) as 4 bytes big-endian.
#[inline]
pub const fn encode_blr() -> [u8; 4] {
    // [PPC-Book1 p:25 s:2.4 Branch Conditional to Link Register] bclr XL-form: primary opcode 19, extended opcode 16, BO=20 (branch always: BO[0]=BO[2]=1 skips CTR-decrement and CR test).
    // [PPC-Book1 p:24 s:2.4 Branch Instructions] LK bit (instruction bit 31) = 0 selects blr (no LR update); LK=1 would be blrl.
    let raw: u32 = (19 << 26) | (20 << 21) | (16 << 1);
    raw.to_be_bytes()
}

const _: () = assert!(
    u32::from_be_bytes(encode_blr()) == 0x4E80_0020,
    "blr canonical encoding drifted",
);

#[cfg(test)]
#[path = "tests/trampoline_tests.rs"]
mod tests;
