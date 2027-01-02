//! The main storage of an MFC command at the end of the effective addresses.

use cellgov_exec::MfcPage;
use cellgov_mem::{PageSize, RegionAccess};

use super::super::spu_privilege_1::tests::{runtime_with_spe, SPU};
use super::*;

const LAST_PAGE_EA: u64 = 0xFFFF_FFFF_FFFF_F000;
const LAST_PAGE_REAL: u64 = 0x1000;

/// The real address of each page in front of the last one.
const FRONT_PAGE_REAL: u64 = 0x3000;

#[test]
fn main_storage_ends_at_the_last_effective_address_and_does_not_wrap_to_the_first_one() {
    let mut rt = runtime_with_spe(40);
    let (size, access) = (PageSize::Page4K, RegionAccess::ReadWrite);
    rt.memory
        .install_region_with_access(0, 0x4000, "main", size, access)
        .unwrap();
    rt.spu_areas.0.get_mut(&SPU).unwrap().translate = |_, _, ea, _| {
        let ea = ea & !0xFFF;
        let last = ea == LAST_PAGE_EA;
        Ok(MfcPage {
            ea,
            ra: if last {
                LAST_PAGE_REAL
            } else {
                FRONT_PAGE_REAL
            },
            len: 0x1000,
            caching_inhibited: false,
            entry_writes: Vec::new(),
        })
    };
    let past = MfcRefusal::Unmodelled("its main storage runs past the last effective address");
    let front = (FRONT_PAGE_REAL + 0xFF0, 0x10);
    let rows = [
        (
            LAST_PAGE_EA - 0x10,
            0x1010,
            Ok(vec![front, (0x1000, 0x1000)]),
        ),
        (LAST_PAGE_EA - 0x10, 0x1020, Err(past)),
        (LAST_PAGE_EA + 0xFF0, 0x10, Ok(vec![(0x1FF0, 0x10)])),
        (LAST_PAGE_EA + 0xFF0, 0x20, Err(past)),
    ];
    for (ea, len, expected) in rows {
        let main = rt
            .spu_storage_view()
            .main_storage_pages(SPU, ea, len, MfcAccess::Get)
            .map(|pages| {
                let ranges = pages.into_iter().map(|page| page.range);
                ranges.map(|r| (r.start().raw(), r.length())).collect()
            });
        assert_eq!(main, expected, "{ea:#x}+{len:#x}");
    }
}
