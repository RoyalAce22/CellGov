//! The addresses that the MFC of an enabled SPE translates through the SLB
//! entries and the page table that a supervisor program writes.

use cellgov_core::StepError;

use super::*;

impl Program {
    /// The runtime where the program from [`Self::start`] stops at its
    /// [`STOP_CALL`].
    pub(super) fn stopped_runtime(&self) -> Runtime {
        let (mut rt, _) = self.start();
        // The bound is the step cap of `start`.
        for _ in 0..=10_000 {
            match rt.step() {
                Ok(mut step) => {
                    assert_eq!(rt.refused_spu_area_access(&step), None);
                    assert_eq!(step.result.fault, None);
                    rt.commit_step(&mut step).unwrap();
                }
                Err(error) => {
                    assert_eq!(error, StepError::HypercallRefused);
                    let refusal = rt.hypervisor().refusal();
                    assert!(
                        matches!(refusal, Some(HypercallRefusal::Unmodelled { number, .. })
                            if number == STOP_CALL),
                        "{refusal:x?}"
                    );
                    return rt;
                }
            }
        }
        panic!("the program did not stop");
    }

    /// Writes an entry of the SPU's SLB in the order of the kernel, with
    /// the ESID word `esid` and the flags `flags` of the VSID word, and
    /// sends the ESID word that the entry held.
    /// [OFW-4.93 lv2_kernel a:0x8000000000035EFC-0x8000000000035F30]
    pub(super) fn write_slb_entry(&mut self, index: u32, esid: u32, flags: u32) {
        self.push([li(10, index), std(10, SLB, SLB_INDEX)]);
        self.send_load(None, ld(8, SLB, SLB_ESID));
        self.push([
            lis(10, VSID >> 4),
            ori(10, 10, ((VSID & 0xF) << 12) | flags),
            std(10, SLB, SLB_VSID),
            li(10, 0),
            oris(10, 10, esid),
            std(10, SLB, SLB_ESID),
        ]);
    }
}

/// The offset of `SLB_VSID` in the page of [`SLB`].
const SLB_VSID: u32 = 0x118;

/// Kp, the flag that the kernel sets for a segment of small pages.
/// [OFW-4.93 lv2_kernel a:0x80000000000770F8-0x80000000000770FC]
pub(super) const SMALL_PAGE_FLAGS: u32 = 0x400;

/// Kp with L, and with L and LP, the flags that the kernel sets for its two
/// large page sizes.
/// [OFW-4.93 lv2_kernel a:0x8000000000077154-0x8000000000077164]
const PAGE_64K_FLAGS: u32 = 0x500;
const PAGE_1M_FLAGS: u32 = 0x510;

/// The pages that only the MFC reaches, by index in their segments. Each
/// index gives a page table entry group that no other page of the program
/// takes.
pub(super) const KEYED_PAGE: u32 = 0x18;
const PAGE_64K: u32 = 0x30;
const PAGE_1M: u32 = 0;

/// L of a page table entry's first doubleword.
const LARGE: u32 = 0x4;

/// The low bit of LP in the second doubleword, which selects the second
/// large page size.
const LP: u32 = 0x1000;

/// The M bit with the PP value 0, and with the PP value 2.
pub(super) const KEYED: u32 = 0x10;
pub(super) const READ_WRITE: u32 = 0x12;

#[test]
fn the_mfc_translates_through_the_slb_entries_and_the_page_table_of_the_kernel() {
    use cellgov_exec::MfcAccess::{Get, Put};
    use cellgov_exec::MfcTranslationError::{NotFound, Protection, Segment, Unmodelled};
    let mut program = Program::new();
    // lv1's enable leaves index 7 and entries of 0.
    // Facts: `hw.spu.area_reset.slb`.
    program.send_load(None, ld(8, SLB, SLB_ESID));
    program.write_slb_entry(0, 0x5000 | SLB_V, SMALL_PAGE_FLAGS);
    program.write_slb_entry(1, ESID_EA | SLB_V, SMALL_PAGE_FLAGS);
    program.send_load(None, ld(8, SLB, SLB_VSID));
    // Two valid entries for one segment.
    program.write_slb_entry(2, 0x6000 | SLB_V, SMALL_PAGE_FLAGS);
    program.write_slb_entry(3, 0x6000 | SLB_V, SMALL_PAGE_FLAGS);
    program.write_slb_entry(4, 0x7000 | SLB_V, PAGE_64K_FLAGS);
    program.write_slb_entry(5, 0x8000 | SLB_V, PAGE_1M_FLAGS);
    for (n, large, d1) in [
        (KEYED_PAGE, 0, 0x3_0000 | KEYED),
        (PAGE_64K, LARGE, 0x2_0000 | READ_WRITE),
        (PAGE_1M, LARGE, 0x10_0000 | LP | READ_WRITE),
    ] {
        program.push([
            lis(5, VSID >> 4),
            ori(5, 5, ((VSID & 0xF) << 12) | large | 1),
            lis(6, d1 >> 16),
            ori(6, 6, d1 & 0xFFFF),
        ]);
        program.write_entry(n);
    }
    // An invalidate of the segment of entry 0.
    program.push([
        li(10, 0),
        oris(10, 10, 0x5000),
        std(10, SLB, SLB_INVALIDATE_ENTRY),
        li(10, 0),
        std(10, SLB, SLB_INDEX),
    ]);
    program.send_load(None, ld(8, SLB, SLB_ESID));
    program.push(hypercall(STOP_CALL));

    let rt = program.stopped_runtime();
    let words: Vec<u64> = rt
        .hypervisor()
        .console_text()
        .as_chunks::<8>()
        .0
        .iter()
        .map(|word| u64::from_be_bytes(*word))
        .collect();
    let vsid = u64::from((VSID << 12) | SMALL_PAGE_FLAGS);
    let expected = [0, 0, 0, vsid, 0, 0, 0, 0, 0x5000_0000];
    assert_eq!(words, expected, "{words:x?}");

    let spu = u64::from(SPU);
    let shadow = {
        let spes = rt.hypervisor().groups().spe().spes().spes();
        let [spe] = spes.values().collect::<Vec<_>>()[..] else {
            panic!("{spes:?}");
        };
        spe.shadow_real
    };
    let segment = u64::from(ESID_EA) << 16;
    let page = segment + u64::from(SHADOW_PAGE << 12);
    let hole = page + 0x1000;
    let keyed = segment + u64::from(KEYED_PAGE << 12);
    let page_64k = 0x7000_0000 + u64::from(PAGE_64K << 16);
    let page_1m = 0x8000_0000 + u64::from(PAGE_1M << 20);
    let invalidated = 0x5000_0000;
    let doubled = 0x6000_0000;
    let two_entries = Unmodelled {
        ea: doubled,
        what: "two valid SLB entries hold the segment",
    };
    let rows = [
        (page + 0xF80, Get, Ok((page, shadow))),
        (page, Put, Err(Protection { ea: page })),
        (hole, Get, Err(NotFound { ea: hole })),
        // lv1 gives the MFC an MFC_SR1 with PR 0, so the key is Ks, which is
        // 0 here, and not Kp, which is 1.
        // [CBEA p:216 s:15.1] With PR 0, the MFC has privileged-state access to pages.
        // Facts: `hw.spu.area_enable.state_register_word`.
        (keyed, Put, Ok((keyed, 0x3_0000))),
        // The page sizes of the address space, in the order of its construct.
        // Facts: `hw.spu.area_enable.page_sizes`.
        (page_64k + 0xF000, Get, Ok((page_64k, 0x2_0000))),
        (page_1m + 0xF_F000, Get, Ok((page_1m, 0x10_0000))),
        (invalidated, Get, Err(Segment { ea: invalidated })),
        (doubled, Get, Err(two_entries)),
    ];
    for (ea, access, expected) in rows {
        let given = rt.translate_spu_mfc_address(spu, ea, access);
        let given = given.map(|page| (page.ea, page.ra));
        assert_eq!(given, expected, "{ea:#x} {access:?}");
    }
}
