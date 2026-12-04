use super::generate::float::{FCTIW, FP59, MFFS, NI, OVERFLOW, STFS};
use super::generate::integer::{DIV, DIVU, LSWX, MFOCRF, MTOCRF, MULH, RESERVED};
use super::generate::storage::{DCBF, STCX};
use super::generate::vmx::{LVEBX, LVEHX, LVEWX, VSL, VSR};
use super::tests::list;
use super::Verdict;
use crate::ppu_reference::PPU_REFERENCE_DOCUMENTS;
use crate::reference::valid_citation;

/// The citations `open_places` attaches to an open place.
const OPEN_PLACE_CITATIONS: [&str; 20] = [
    MULH, DIV, DIVU, MTOCRF, MFOCRF, LSWX, RESERVED, FCTIW, MFFS, FP59, OVERFLOW, STFS, NI, STCX,
    DCBF, LVEBX, LVEHX, LVEWX, VSL, VSR,
];

fn valid(citation: &str) -> bool {
    valid_citation(&PPU_REFERENCE_DOCUMENTS, citation)
}

#[test]
fn every_open_place_cites_a_page_of_a_reference_document() {
    assert_eq!(OPEN_PLACE_CITATIONS.len(), 20);
    for citation in OPEN_PLACE_CITATIONS {
        assert!(valid(citation), "{citation}");
    }
}

#[test]
fn every_component_of_the_list_cites_a_page_of_a_reference_document() {
    let components: usize = list().iter().map(|v| v.expected.len()).sum();
    assert!(components > 900, "{components}");
    for vector in list() {
        for component in &vector.expected {
            let (Verdict::Value { citation, .. } | Verdict::Undefined { citation }) =
                component.verdict;
            assert!(
                valid(citation),
                "{} {} {citation}",
                vector.id,
                component.name
            );
        }
    }
}

#[test]
fn a_power_isa_citation_takes_a_book_page() {
    let accepted = [
        "PowerISA-3.1 p:I128 s:3.3",
        "PowerISA-3.1 p:II5 s:1",
        "PowerISA-3.1 p:III5 s:1",
        "PowerISA-3.1 p:App2 s:A",
    ];
    let refused = [
        "PowerISA-3.1 p:128 s:3.3",
        "PowerISA-3.1 p:I0 s:3.3",
        "PowerISA-3.1 p:I0128 s:3.3",
        "PowerISA-3.1 p:IV1 s:3.3",
        "PowerISA-3.1 p:I128 s:",
    ];
    assert_eq!((accepted.len(), refused.len()), (4, 5));
    for citation in accepted {
        assert!(valid(citation), "{citation}");
    }
    for citation in refused {
        assert!(!valid(citation), "{citation}");
    }
}
