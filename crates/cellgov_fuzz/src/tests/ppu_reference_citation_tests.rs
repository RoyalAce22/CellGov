use super::tests::{fixture, parse};
use super::PpuReferenceError;

const FIXTURE_V1: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/ppu_reference_single/li_r3_7_v1.json"
));

#[test]
fn a_citation_with_page_zero_a_blank_section_or_a_longer_key_is_refused() {
    let citations = [
        "PPC-Book1 p:0 s:3.3.8",
        "PPC-Book1 p:051 s:3.3.8",
        "PPC-Book1 p:51 s:",
        "PPC-Book1 p:51 s:   ",
        "PPC-Book1 p:51 s: 3.3.8",
        "PPC-Book10 p:51 s:3.3.8",
        "PPC-Book1x p:51 s:3.3.8",
        "PPC-Book1 p:3-4 s:3.3.8",
        "AltiVec-PEM p:34 s:6.2",
        "AltiVec-PEM p:0-34 s:6.2",
        "AltiVec-PEM p:6-0 s:6.2",
        "AltiVec-PEM p:6- s:6.2",
        "AltiVec-PEM p:AA-1 s:A.1",
        "AltiVec-PEM p:a-1 s:A.1",
    ];
    assert_eq!(citations.len(), 14);
    for citation in citations {
        let mut json = fixture();
        json["provenance"]["citation"] = citation.into();
        assert!(
            matches!(
                parse(&json),
                Err(PpuReferenceError::Citation { citation: found }) if found == citation
            ),
            "{citation}"
        );
    }
}

#[test]
fn an_altivec_citation_takes_a_chapter_page() {
    for citation in [
        "AltiVec-PEM p:6-34 s:6.2",
        "AltiVec-PEM p:A-1 s:A.1",
        "AltiVec-PEM p:Index-2 s:Index",
        "AltiVec-PEM p:Glossary-3 s:Glossary",
    ] {
        let mut json = fixture();
        json["provenance"]["citation"] = citation.into();
        parse(&json).unwrap_or_else(|error| panic!("{citation}: {error}"));
    }
}

#[test]
fn the_committed_version_one_fixture_still_validates() {
    let json: serde_json::Value = serde_json::from_str(FIXTURE_V1).expect("fixture is JSON");
    assert_eq!(json["provenance"]["citation"], "PPC-Book1 p:51 s:3.3.8");
    parse(&json).unwrap_or_else(|error| panic!("{error}"));
}
