//! Token substitution for the text templates of the generated documents.

use std::collections::BTreeMap;

/// Substitute `{{name}}` tokens in `template` with values from
/// `subs`. Unknown tokens are left in place. Single-pass: a value
/// containing `{{key}}` is not re-substituted.
pub(crate) fn apply_subs(template: &str, subs: &[(&str, &str)]) -> String {
    let map: BTreeMap<&str, &str> = subs.iter().copied().collect();
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after_open = &rest[start + 2..];
        match after_open.find("}}") {
            Some(end) => {
                let key = &after_open[..end];
                match map.get(key) {
                    Some(v) => out.push_str(v),
                    None => {
                        out.push_str("{{");
                        out.push_str(key);
                        out.push_str("}}");
                    }
                }
                rest = &after_open[end + 2..];
            }
            None => {
                out.push_str("{{");
                out.push_str(after_open);
                return out;
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
#[path = "tests/template_tests.rs"]
mod tests;
