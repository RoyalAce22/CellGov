use super::*;
use crate::lv1::capture_support::{assert_node_answers_capture, captured_node};
use crate::lv1::partition::LPAR_ID_PME;

fn flash(third: &[u8]) -> RepositoryKey {
    RepositoryKey {
        lpar: LPAR_ID_PME,
        n1: first_field(b"sys", 0),
        n2: field(b"flash", 0),
        n3: field(third, 0),
        n4: 0,
    }
}

/// The 4.93 kernel builds these words in r3 to r7 before its `sc`
/// [OFW-4.93 lv2_kernel a:0x8000000000050ddc-0x8000000000050e10].
#[test]
fn the_served_flash_ext_key_is_the_words_the_4_93_kernel_builds() {
    let served: Vec<RepositoryKey> = NODES
        .iter()
        .map(|node| node.key)
        .filter(|key| key.path() == "sys.flash.ext")
        .collect();
    assert_eq!(served.len(), 1);
    let key = served[0];
    assert_eq!(
        (key.lpar, key.n1, key.n2, key.n3, key.n4),
        (
            1,
            0x0000_0000_7379_7300,
            0x666c_6173_6800_0000,
            0x6578_7400_0000_0000,
            0
        )
    );
}

#[test]
fn the_4_93_flash_ext_node_answers_the_values_of_the_lv1_capture_and_cites_it() {
    let Some(row) = captured_node(FLASH_EXT_CAPTURE) else {
        return;
    };
    assert_node_answers_capture(&row, &flash(b"ext"), FLASH_EXT_CAPTURE);
}

/// The kernel's `sys.flash.ext` reader returns 1 only when bit 1 of the
/// value is clear
/// [OFW-4.93 lv2_kernel a:0x8000000000050e30-0x8000000000050e38]. Only a
/// return of 1 leads to the `sys.flash.boot` read
/// [OFW-4.93 lv2_kernel a:0x800000000004f23c-0x800000000004f24c].
#[test]
fn bit_1_of_the_4_93_flash_ext_value_is_set_and_no_flash_boot_node_is_served() {
    let ext = lookup(&flash(b"ext"), "4.93").expect("a 4.93 row for sys.flash.ext");
    assert_eq!(ext.v1 & 2, 2);
    assert!(lookup(&flash(b"boot"), "4.93").is_none());
}

#[test]
fn a_floor_read_of_the_flash_ext_node_is_refused() {
    for fw in ["1.50", "1.94", "3.70"] {
        assert!(lookup(&flash(b"ext"), fw).is_none(), "{fw}");
    }
}
