//! A page in the mapping of a page table gets lv1's r3 for its size and PP.

use super::*;

/// [OFW-4.93 lv1 a:0x2DD6EC-0x2DD70C] tests the page size, then the read
/// only flag. [OFW-4.93 lv1 a:0x2ED5E0-0x2ED618] gives the two r3 values.
/// A page as large as the table passes the size check.
#[test]
fn a_page_in_a_table_s_mapping_gets_lv1_s_r3_unless_it_fits_and_is_read_only() {
    // The address is a multiple of 1 MB, so a 1 MB page can start at it.
    let lpar_address = region_address(TABLE_BYTES, 0x20).expect("address");
    let last = lpar_address + TABLE_BYTES - 0x1000;
    // Page size index 1 of the address space is the shift 20.
    let page_1_mb = lpar_address | 0x1000;
    let small = VALID_DOUBLEWORD0;
    let large = small | PTE_L;
    // The second field is the size exponent of the mapped table.
    let cases = [
        ("4 KB, PP 0", 18, small, last, 0xFFFF_FFFB),
        ("4 KB, PP 1", 18, small, last | 1, 0xFFFF_FFFB),
        ("4 KB, PP 2", 18, small, last | 2, 0xFFFF_FFFB),
        ("4 KB, PP 3", 18, small, last | 3, 0),
        ("64 KB, PP 2", 18, large, lpar_address | 2, 0xFFFF_FFFB),
        ("64 KB, PP 3", 18, large, lpar_address | 3, 0),
        ("1 MB, PP 2", 18, large, page_1_mb | 2, 0x8_FFFF_FFFB),
        ("1 MB, PP 3", 18, large, page_1_mb | 3, 0x8_FFFF_FFFB),
        (
            "1 MB in a 1 MB table, PP 2",
            20,
            large,
            page_1_mb | 2,
            0xFFFF_FFFB,
        ),
        ("1 MB in a 1 MB table, PP 3", 20, large, page_1_mb | 3, 0),
    ];
    for (name, htab_size_exp, doubleword0, doubleword1, r3) in cases {
        let mut spaces = AddressSpaceState::default();
        spaces.apply(AddressSpaceChange::Constructed(AddressSpace {
            htab_size_exp,
            ..space(vas_id(0))
        }));
        spaces.apply(AddressSpaceChange::Mapped {
            vas_id: vas_id(0),
            lpar_address,
            counter: 0x20,
        });
        let inputs = [vas_id(0), 8, doubleword0, doubleword1];
        let d = write(&spaces, &storage(), inputs);
        let HypercallDisposition::Answered(answer) = &d else {
            panic!("{name}: {d:?}");
        };
        assert_eq!((answer.r3, answer.outputs()), (r3, Some([0; 7])), "{name}");
        assert_eq!(answer.effects.len(), usize::from(r3 == 0), "{name}");
    }
}
