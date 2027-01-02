use super::*;
use crate::lv1::capture_support::{assert_node_answers_capture, captured_node};
use crate::lv1::partition::LPAR_ID_PME;

fn hw_config() -> RepositoryKey {
    RepositoryKey {
        lpar: LPAR_ID_PME,
        n1: first_field(b"sys", 0),
        n2: field(b"hw", 0),
        n3: field(b"config", 0),
        n4: 0,
    }
}

#[test]
fn the_served_hw_config_key_is_the_words_the_4_93_kernel_reads() {
    // The kernel passes the path components to its key wrapper.
    // The fourth text is empty. Each index is 0.
    // [OFW-4.93 lv2_kernel a:0x80000000000a1f3c-0x80000000000a1f68]
    // [OFW-4.93 lv2_kernel a:0x800000000034ac40-0x800000000034ac5c].
    let served: Vec<RepositoryKey> = NODES
        .iter()
        .map(|node| node.key)
        .filter(|key| key.path() == "sys.hw.config")
        .collect();
    assert_eq!(served.len(), 1);
    let key = served[0];
    assert_eq!(
        (key.lpar, key.n1, key.n2, key.n3, key.n4),
        (
            1,
            0x0000_0000_7379_7300,
            0x6877_0000_0000_0000,
            0x636f_6e66_6967_0000,
            0
        )
    );
}

#[test]
fn the_4_93_hw_config_node_answers_the_values_of_the_lv1_capture_and_cites_it() {
    let row = captured_node(HW_CONFIG_CAPTURE);
    assert_node_answers_capture(&row, &hw_config(), HW_CONFIG_CAPTURE);
}

#[test]
fn a_hw_config_read_at_a_firmware_other_than_4_93_finds_no_node() {
    for fw in ["1.50", "1.94", "3.70"] {
        assert!(lookup(&hw_config(), fw).is_none(), "{fw}");
    }
}
