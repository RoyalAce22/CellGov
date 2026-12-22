use super::tag_mentions;

#[test]
fn prose_mentions_follow_code_span_delimiters() {
    let cases: [(&str, &[&str]); 9] = [
        (r"A literal \` precedes `unit:ppu`.", &["unit:ppu"]),
        (r"A literal \`unit:ppu`.", &[]),
        (r"Two backslashes \\`unit:ppu`.", &["unit:ppu"]),
        ("An unclosed `` precedes `unit:ppu`.", &["unit:ppu"]),
        ("See `  unit:ppu  `.", &[]),
        ("See ` unit:ppu `.", &["unit:ppu"]),
        ("See ``the literal `unit:ppu` here``.", &[]),
        ("See ``unit:ppu``.", &[]),
        ("See `unit:ppu` and `unit:spu`.", &["unit:ppu", "unit:spu"]),
    ];
    for (text, expected) in cases {
        assert_eq!(tag_mentions(text).collect::<Vec<_>>(), expected, "{text}");
    }
}
