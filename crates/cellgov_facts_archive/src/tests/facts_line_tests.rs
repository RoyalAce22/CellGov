use super::*;

#[test]
fn a_facts_line_reads_as_its_names_or_is_refused_by_name() {
    let names = |names: &[&str]| Ok(names.iter().map(|n| n.to_string()).collect());
    let cases: Vec<(&str, Result<Vec<String>, FactsLineError>)> = vec![
        ("Facts: `hcall:net_control`.", names(&["hcall:net_control"])),
        (
            "Facts: `hcall:net_control`, `lv1.network.net_control.check_order`, `image:sys/external/liblv2.sprx`.",
            names(&[
                "hcall:net_control",
                "lv1.network.net_control.check_order",
                "image:sys/external/liblv2.sprx",
            ]),
        ),
        (
            "Facts: `docs/reference/facts/lv1/dispatch.md`, section `The sc vector`.",
            Err(FactsLineError::NotATagOrId(
                "docs/reference/facts/lv1/dispatch.md".to_string(),
            )),
        ),
        ("Facts `hcall:net_control`.", Err(FactsLineError::NoPrefix)),
        ("Facts: `hcall:net_control`", Err(FactsLineError::NoFinalPeriod)),
        (
            "Facts: hcall:net_control.",
            Err(FactsLineError::NotACodeSpan("hcall:net_control".to_string())),
        ),
        (
            "Facts: `hcall:net_control` and `unit:ppu`.",
            Err(FactsLineError::NotACodeSpan(
                "`hcall:net_control` and `unit:ppu`".to_string(),
            )),
        ),
        (
            "Facts: `net_control`.",
            Err(FactsLineError::NotATagOrId("net_control".to_string())),
        ),
        (
            "Facts: `Hcall:net_control`.",
            Err(FactsLineError::NotATagOrId("Hcall:net_control".to_string())),
        ),
    ];
    assert_eq!(cases.len(), 9);
    for (line, expected) in cases {
        assert_eq!(facts_line(line), expected, "{line}");
    }
}
