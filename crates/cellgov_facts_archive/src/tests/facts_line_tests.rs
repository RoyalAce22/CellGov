use super::*;

#[test]
fn a_facts_line_reads_as_its_form_or_is_refused_by_name() {
    let rows = |names: &[&str]| {
        Ok(FactsLine::Rows(
            names.iter().map(|n| n.to_string()).collect(),
        ))
    };
    let cases: Vec<(&str, Result<FactsLine, FactsLineError>)> = vec![
        ("Facts: `hcall:net_control`.", rows(&["hcall:net_control"])),
        (
            "Facts: `hcall:net_control`, `lv1.network.net_control.check_order`, `image:sys/external/liblv2.sprx`.",
            rows(&[
                "hcall:net_control",
                "lv1.network.net_control.check_order",
                "image:sys/external/liblv2.sprx",
            ]),
        ),
        (
            "Facts: `docs/reference/facts/lv1/dispatch.md`, sections `The sc vector` and `The hrfid return`; `docs/reference/facts/lv1/device_bus.md`, section `allocate_io_segment`.",
            Ok(FactsLine::Pages(vec![
                "docs/reference/facts/lv1/dispatch.md".to_string(),
                "docs/reference/facts/lv1/device_bus.md".to_string(),
            ])),
        ),
        (
            "Facts: ``docs/reference/facts/lv1/dispatch.md``, section `The sc vector`.",
            Err(FactsLineError::PageNotACodeSpan(
                "``docs/reference/facts/lv1/dispatch.md``, section `The sc vector`.".to_string(),
            )),
        ),
        (
            "Facts: `docs/reference/facts/lv1/dispatch.md`, section ``a ` b``, and `docs/reference/facts/lv1/device_bus.md`.",
            Err(FactsLineError::PageNotACodeSpan(
                "`docs/reference/facts/lv1/dispatch.md`, section ``a ` b``, and `docs/reference/facts/lv1/device_bus.md`.".to_string(),
            )),
        ),
        (
            "Facts: `hcall:net_contrl`, and `docs/reference/facts/lv1/dispatch.md`, section `The sc vector`.",
            Err(FactsLineError::NameInPageForm("hcall:net_contrl".to_string())),
        ),
        (
            "Facts: `docs/reference/facts/lv1/dispatch.md`, section `The sc vector`, and `lv1.dispatch.sc_vector`.",
            Err(FactsLineError::NameInPageForm(
                "lv1.dispatch.sc_vector".to_string(),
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
        (
            "Facts: `docs/reference/facts/lv1/`, section `x`.",
            Err(FactsLineError::NotAPage("docs/reference/facts/lv1/".to_string())),
        ),
    ];
    assert_eq!(cases.len(), 14);
    for (line, expected) in cases {
        assert_eq!(facts_line(line), expected, "{line}");
    }
}
