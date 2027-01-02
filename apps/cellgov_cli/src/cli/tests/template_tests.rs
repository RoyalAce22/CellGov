use super::*;

type SubsCase = (
    &'static str,
    &'static str,
    &'static [(&'static str, &'static str)],
    &'static str,
);

/// Each template, its substitutions, and the text `apply_subs` renders.
const SUBS: &[SubsCase] = &[
    (
        "named tokens are replaced",
        "Hello {{name}} -- you are {{role}}",
        &[("name", "World"), ("role", "tester")],
        "Hello World -- you are tester",
    ),
    (
        "an unknown token stays visible",
        "Stale: {{ghost}}",
        &[("ignored", "value")],
        "Stale: {{ghost}}",
    ),
    (
        "a value is not substituted again",
        "[{{a}}]",
        &[("a", "{{b}}"), ("b", "EVIL")],
        "[{{b}}]",
    ),
    (
        "an unterminated token stays as written",
        "trailing {{open",
        &[("open", "X")],
        "trailing {{open",
    ),
];

#[test]
fn apply_subs_renders_each_template() {
    assert_eq!(SUBS.len(), 4);
    for (name, template, subs, expected) in SUBS {
        assert_eq!(
            apply_subs(template, subs),
            *expected,
            "{name}: {template:?}"
        );
    }
}

#[test]
fn apply_subs_is_deterministic_regardless_of_slice_order() {
    let a = apply_subs("{{a}}/{{b}}", &[("a", "1"), ("b", "2")]);
    let b = apply_subs("{{a}}/{{b}}", &[("b", "2"), ("a", "1")]);
    assert_eq!(a, b);
}
