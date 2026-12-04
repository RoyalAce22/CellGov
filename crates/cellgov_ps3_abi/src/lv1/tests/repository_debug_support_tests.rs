use super::*;
use crate::lv1::capture_support::{assert_node_answers_capture, captured_node};
use crate::lv1::partition::LPAR_ID_PME;

fn debug_support() -> RepositoryKey {
    RepositoryKey {
        lpar: LPAR_ID_PME,
        n1: first_field(b"ss", 0),
        n2: field(b"param", 0),
        n3: field(b"debug", 0),
        n4: field(b"support", 0),
    }
}

/// The 4.93 kernel builds these words in r4 to r7 before its `sc`
/// [OFW-4.93 lv2_kernel a:0x8000000000050a08-0x8000000000050a48].
#[test]
fn the_served_debug_support_key_is_the_words_the_4_93_kernel_builds() {
    let served: Vec<RepositoryKey> = NODES
        .iter()
        .map(|node| node.key)
        .filter(|key| key.path() == "ss.param.debug.support")
        .collect();
    assert_eq!(served.len(), 1);
    let key = served[0];
    assert_eq!(
        (key.lpar, key.n1, key.n2, key.n3, key.n4),
        (
            1,
            0x0000_0000_7373_0000,
            0x7061_7261_6d00_0000,
            0x6465_6275_6700_0000,
            0x7375_7070_6f72_7400,
        )
    );
}

/// lpar 1's update manager sets both values to all-ones on a unit whose
/// target id is not 0x81 or 0x82 [OFW-4.93 lv1 a:0x4F4874-0x4F48E4], and
/// the reference console is a retail unit.
#[test]
fn the_4_93_debug_support_node_answers_all_ones_in_both_values_cited_to_the_lv1_capture() {
    let Some(row) = captured_node(DEBUG_SUPPORT_CAPTURE) else {
        return;
    };
    let node = assert_node_answers_capture(&row, &debug_support(), DEBUG_SUPPORT_CAPTURE);
    assert_eq!(node.v1, 0xffff_ffff_ffff_ffff);
    assert_eq!(node.v2, SecondValue::Given(0xffff_ffff_ffff_ffff));
}

#[test]
fn a_floor_read_of_the_debug_support_node_is_refused() {
    for fw in ["1.50", "1.94", "3.70"] {
        assert!(lookup(&debug_support(), fw).is_none(), "{fw}");
    }
}
