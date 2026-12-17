use super::*;

/// The 4.93 console capture reads back only the doubleword the kernel
/// stores from each read's first output. The README of
/// [`BOOT_RECORD_CAPTURE`] names the read sites.
///
/// A read reaches [`SecondValue::at`] only at a firmware of its node, so a
/// site at another firmware never matches.
#[test]
fn a_boot_record_node_discards_v2_only_at_sites_of_its_firmware_and_a_dump_or_lv1_node_gives_it() {
    let mut capture = 0;
    for node in NODES {
        match (node.source, node.v2) {
            (NodeSource::ConsoleCapture { .. }, SecondValue::Unobserved { discarded_by }) => {
                assert!(!discarded_by.is_empty(), "{}", node.key);
                for site in discarded_by {
                    assert!(
                        node.firmware.contains(&site.firmware),
                        "{} is not served to the firmware of {site:?}",
                        node.key
                    );
                    match site.firmware {
                        "4.93" => assert_eq!(site.sc, READ_WRAPPER_SC_4_93, "{}", node.key),
                        other => panic!("{}: no read wrapper is known at {other}", node.key),
                    }
                }
                capture += 1;
            }
            (NodeSource::PsdevwikiDump { .. }, SecondValue::Given(0))
            | (NodeSource::Lv1NodeCapture { .. }, SecondValue::Given(_)) => {}
            (source, v2) => panic!("{} has source {source:?} and v2 {v2:?}", node.key),
        }
    }
    assert_eq!(capture, 7);
}

#[test]
fn no_two_unobserved_nodes_share_a_read_site() {
    let sites: Vec<ReadSite> = NODES
        .iter()
        .filter_map(|node| match node.v2 {
            SecondValue::Unobserved { discarded_by } => Some(discarded_by),
            SecondValue::Given(_) => None,
        })
        .flatten()
        .copied()
        .collect();
    assert_eq!(sites.len(), 7);
    for (at, site) in sites.iter().enumerate() {
        assert!(!sites[at + 1..].contains(site), "{site:?} repeats");
    }
}
