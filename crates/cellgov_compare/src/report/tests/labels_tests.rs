//! Totality and distinctness of mode and classification label strings.

use super::*;
use strum::VariantArray;

/// Asserts that `label` gives each of `variants` a string no other
/// variant gets. The callers pass `VARIANTS`, so a new variant needs no
/// test edit.
fn assert_total_and_distinct<T: Copy + std::fmt::Debug>(
    name: &str,
    variants: &[T],
    label: fn(T) -> &'static str,
) {
    let mut seen: std::collections::BTreeSet<&'static str> = std::collections::BTreeSet::new();
    assert!(!variants.is_empty(), "{name}: no variants to label");
    for v in variants {
        let s = label(*v);
        assert!(seen.insert(s), "{name}({v:?}) returned duplicate {s:?}");
    }
    assert_eq!(seen.len(), variants.len(), "{name}: distinct label count");
}

#[test]
fn mode_str_is_total_and_distinct() {
    assert_total_and_distinct("mode_str", CompareMode::VARIANTS, mode_str);
}

#[test]
fn classification_label_is_total_and_distinct() {
    assert_total_and_distinct(
        "classification_label",
        Classification::VARIANTS,
        classification_label,
    );
}

#[test]
fn classification_slug_is_total_and_distinct() {
    assert_total_and_distinct(
        "classification_slug",
        Classification::VARIANTS,
        classification_slug,
    );
}
