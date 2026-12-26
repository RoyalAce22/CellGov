use super::*;

#[test]
fn a_kernel_capture_node_discards_v2_only_at_sites_of_its_firmware_and_each_other_node_gives_it() {
    // The README for `BOOT_RECORD_CAPTURE` names the boot record's read
    // sites. The SPU counts have a read helper of their own.
    let mut capture = 0;
    let mut computed = 0;
    for node in NODES {
        let (sc, discarded_by) = match (node.source, node.v2) {
            (NodeSource::ConsoleCapture { .. }, SecondValue::Unobserved { discarded_by }) => {
                capture += 1;
                (READ_WRAPPER_SC_4_93, discarded_by)
            }
            (NodeSource::ComputedCapture { .. }, SecondValue::Unobserved { discarded_by }) => {
                computed += 1;
                (SPU_COUNT_READ_SC_4_93, discarded_by)
            }
            (NodeSource::PsdevwikiDump { .. }, SecondValue::Given(0))
            | (NodeSource::Lv1NodeCapture { .. }, SecondValue::Given(_))
            | (
                NodeSource::SyscallCapture { .. } | NodeSource::EepromBackup { .. },
                SecondValue::Given(0),
            ) => continue,
            (source, v2) => panic!("{} has source {source:?} and v2 {v2:?}", node.key),
        };
        assert!(!discarded_by.is_empty(), "{}", node.key);
        for site in discarded_by {
            assert!(
                node.firmware.contains(&site.firmware),
                "{} is not served to the firmware of {site:?}",
                node.key
            );
            assert_eq!((site.firmware, site.sc), ("4.93", sc), "{}", node.key);
        }
    }
    assert_eq!((capture, computed), (7, 2));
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
    assert_eq!(sites.len(), 9);
    for (at, site) in sites.iter().enumerate() {
        assert!(!sites[at + 1..].contains(site), "{site:?} repeats");
    }
}
