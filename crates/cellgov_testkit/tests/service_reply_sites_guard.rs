//! Checks that a fact covers each 4.93 kernel call site of a service hypercall.

mod common;

use cellgov_facts_archive::{
    read_tables, Address, Status, TableTexts, FACT, FACT_CITATION, FACT_TAG, TAG,
};
use cellgov_ps3_abi::lv1::service_reply::SERVICE_REPLIES;
use common::{read, workspace_root};

const FIRMWARE: &str = "4.93";
const TOPIC: &str = "topic:lv1.dispatch.service_reply";
/// `hypercall_site.tsv` holds real addresses, and a fact holds the kernel's
/// effective address.
const KERNEL_BASE: u64 = 0x8000_0000_0000_0000;
/// Each 4.93 site of `hypercall_unresolved.tsv`, which gives no number, with
/// the number that the kernel puts in r11 before the site.
///
/// [OFW-4.93 lv2_kernel a:0x8000000000007FE4-0x8000000000007FEC]
/// [OFW-4.93 lv2_kernel a:0x800000000000FC30-0x800000000000FC54]
/// [OFW-4.93 lv2_kernel a:0x800000000000FDE4-0x800000000000FE08]
const UNRESOLVED_SITES: [(u64, u64); 3] = [(31, 0x7fec), (105, 0xfc54), (107, 0xfe08)];

fn kernel_sites() -> Vec<(u64, u64)> {
    let reference = workspace_root().join("docs/reference");
    let pups = read(&reference.join("lv2/tables/pup.tsv"));
    let sites = read(&reference.join("lv1/tables/hypercall_site.tsv"));
    let unresolved = read(&reference.join("lv1/tables/hypercall_unresolved.tsv"));
    let hashes: Vec<&str> = pups
        .lines()
        .filter_map(|line| {
            let mut cells = line.split('\t');
            let hash = cells.next()?;
            (cells.next()? == FIRMWARE).then_some(hash)
        })
        .collect();
    let mut found = Vec::new();
    for line in sites.lines().skip(1) {
        let cells: Vec<&str> = line.split('\t').collect();
        let [hash, number, addresses] = cells[..] else {
            panic!("{line:?} does not have three cells");
        };
        let number: u64 = number.parse().expect("a hypercall number");
        if hashes.contains(&hash) && SERVICE_REPLIES.iter().any(|row| row.number == number) {
            for address in addresses.split(',') {
                let real: u64 = address.parse().expect("a real address");
                found.push((number, KERNEL_BASE | real));
            }
        }
    }
    let listed: Vec<&str> = unresolved
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .filter(|(hash, _)| hashes.contains(hash))
        .flat_map(|(_, addresses)| addresses.split(','))
        .collect();
    assert_eq!(
        listed,
        UNRESOLVED_SITES.map(|(_, real)| real.to_string()),
        "read the number of each unresolved {FIRMWARE} site into UNRESOLVED_SITES"
    );
    for (number, real) in UNRESOLVED_SITES {
        if SERVICE_REPLIES.iter().any(|row| row.number == number) {
            found.push((number, KERNEL_BASE | real));
        }
    }
    found
}

fn read_ranges() -> Vec<(u64, u64)> {
    let reference = workspace_root().join("docs/reference");
    let facts = reference.join("facts");
    let tables = read_tables(&TableTexts {
        firmware: &read(&reference.join("lv2/tables/firmware.tsv")),
        tag: &read(&facts.join(TAG.file())),
        fact: &read(&facts.join(FACT.file())),
        fact_citation: &read(&facts.join(FACT_CITATION.file())),
        fact_tag: &read(&facts.join(FACT_TAG.file())),
    })
    .unwrap_or_else(|e| panic!("the facts tables do not read: {e}"));
    let tagged: Vec<&str> = tables
        .fact_tags
        .iter()
        .filter(|row| row.tag.to_string() == TOPIC)
        .map(|row| row.fact_id.as_str())
        .collect();
    tables
        .facts
        .iter()
        .filter(|row| {
            row.status == Status::Current
                && row.fw.as_deref() == Some(FIRMWARE)
                && row.image.as_deref() == Some("lv2_kernel")
                && tagged.contains(&row.id.as_str())
        })
        .filter_map(|row| match row.address {
            Some(Address::Range { lo, hi }) => Some((lo, hi)),
            _ => None,
        })
        .collect()
}

#[test]
fn a_fact_starts_at_each_kernel_call_site_of_an_answered_service() {
    let sites = kernel_sites();
    // `UNRESOLVED_SITES` alone makes `sites` non-empty, so each row of
    // `SERVICE_REPLIES` needs its own check.
    let siteless: Vec<u64> = SERVICE_REPLIES
        .iter()
        .map(|row| row.number)
        .filter(|&number| !sites.iter().any(|&(found, _)| found == number))
        .collect();
    assert!(
        siteless.is_empty(),
        "the {FIRMWARE} site tables give no kernel call site for hypercalls {siteless:?}"
    );
    let ranges = read_ranges();
    let unread: Vec<String> = sites
        .into_iter()
        .filter(|&(_, site)| !ranges.iter().any(|&(lo, _)| lo == site))
        .map(|(number, site)| format!("hypercall {number} at {site:#x}"))
        .collect();
    assert!(
        unread.is_empty(),
        "no {TOPIC} fact of the {FIRMWARE} kernel starts at {unread:?}"
    );
}
