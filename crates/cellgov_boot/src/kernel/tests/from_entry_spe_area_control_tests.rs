//! A supervisor program that loads and stores `SPU_PrivCntl`, `SPU_LSLR` and
//! `MFC_MSSync`.

use super::run::{spu_il, spu_stqa, SPU_STOP};
use super::*;

/// The page of the segment that a program maps after [`SHADOW_PAGE`], and
/// the register that holds its effective address.
pub(super) const EXTRA_PAGE: u32 = SHADOW_PAGE + 1;
pub(super) const EXTRA: u32 = 17;

impl Program {
    /// Maps the page at `offset` of the area at [`EXTRA_PAGE`]. r25 holds the
    /// address of the area.
    pub(super) fn map_extra(&mut self, offset: u32) {
        self.push([
            // addis r6, r25, high
            0x3C00_0000 | (6 << 21) | (25 << 16) | (offset >> 16),
            ori(6, 6, offset & 0xFFFF),
            ori(6, 6, INHIBITED_READ_WRITE),
            lis(5, VSID >> 4),
            ori(5, 5, ((VSID & 0xF) << 12) | 1),
        ]);
        self.write_entry(EXTRA_PAGE);
        self.push([
            lis(EXTRA, ESID_EA),
            ori(EXTRA, EXTRA, EXTRA_PAGE << 12),
            // clrldi r17, r17, 32
            0x7800_0020 | (EXTRA << 21) | (EXTRA << 16),
        ]);
    }
}

#[test]
fn the_control_registers_hold_each_store_and_the_spu_wraps_at_its_limit() {
    let mut program = Program::new();
    program.map_extra(0x4_0000);
    let limit = ld(8, CONTROL, STORAGE_LIMIT);
    let privileged = ld(8, CONTROL, PRIV_CNTL);
    program.send_load(None, limit);
    program.send_load(None, privileged);
    // Prxy_QueryMask and Prxy_TagStatus.
    program.send_load(None, lwz(8, PROXY, 0x21C));
    program.send_load(None, lwz(8, PROXY, 0x22C));
    // Le, and then the store of the kernel.
    // [OFW-4.93 lv2_kernel a:0x8000000000043A9C-0x8000000000043AA4]
    for value in [4, 0] {
        program.push([li(10, value), std(10, CONTROL, PRIV_CNTL)]);
        program.send_load(None, privileged);
    }
    // The kernel's request and its wait for the word 0.
    // [OFW-4.93 lv2_kernel a:0x8000000000043AC4-0x8000000000043AD8]
    program.push([li(10, 1), stw(10, EXTRA, 0)]);
    program.send_load(None, lwz(8, EXTRA, 0));
    // [SPU-ISA p:31 s:3] a store past the limit wraps: 0x3F0 is 0x1F0, the last quadword.
    program.push([li(10, 0x1FF), std(10, CONTROL, STORAGE_LIMIT)]);
    program.send_load(None, limit);
    program.start_spu(&[spu_il(3, 0x1234), spu_stqa(3, 0x3F0), SPU_STOP]);
    program.wait_for_stop();
    program.send_load(None, ld(8, LS, 0x1F8));
    let (words, _) = program.words();
    // lv1's reset stores 0x3FFFF to SPU_LSLR, and 0 to SPU_PrivCntl and
    // Prxy_QueryMask [OFW-4.93 lv1 a:0x3AF9D0-0x3AFA08].
    let expected = [0x3_FFFF, 0, 0, 0, 4, 0, 0, 0x1FF, 0x1234_0000_1234];
    assert_eq!(words, expected, "{words:x?}");
}
