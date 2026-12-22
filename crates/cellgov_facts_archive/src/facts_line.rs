//! Parses the tags and fact IDs in a `Facts:` line, and finds the tags that table text mentions.
//! For example, ``Facts: `hcall:net_control`.`` names one tag.

use super::rows::{is_fact_id, Tag};

/// The text that opens a `Facts:` line.
pub const FACTS_PREFIX: &str = "Facts:";

fn backtick_count(text: &str) -> usize {
    text.len() - text.trim_start_matches('`').len()
}

fn closing_backticks(mut text: &str, width: usize) -> Option<&str> {
    while let Some(open) = text.find('`') {
        let ticks = &text[open..];
        let count = backtick_count(ticks);
        if count == width {
            return Some(ticks);
        }
        text = &ticks[count..];
    }
    None
}

/// Finds tag-shaped names in single-backtick code spans.
pub fn tag_mentions(mut text: &str) -> impl Iterator<Item = &str> {
    std::iter::from_fn(move || {
        while let Some(open) = text.find('`') {
            let (prefix, ticks) = text.split_at(open);
            let escapes = prefix.bytes().rev().take_while(|&b| b == b'\\').count();
            if escapes % 2 != 0 {
                text = &ticks[1..];
                continue;
            }

            let width = backtick_count(ticks);
            text = &ticks[width..];
            let Some(close) = closing_backticks(text, width) else {
                continue;
            };
            let body = &text[..text.len() - close.len()];
            text = &close[width..];
            if width != 1 {
                continue;
            }
            let name = body
                .strip_prefix(' ')
                .and_then(|body| body.strip_suffix(' '))
                .unwrap_or(body);
            if Tag::parse(name).is_some() {
                return Some(name);
            }
        }
        None
    })
}

/// Why [`facts_line`] refuses a line.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FactsLineError {
    /// The text does not open with [`FACTS_PREFIX`] and a space.
    #[error("the line does not open with `Facts: `")]
    NoPrefix,
    /// The line does not end in a period.
    #[error("the line does not end in a period")]
    NoFinalPeriod,
    /// An item of the line is not one code span.
    #[error("{0:?} is not one code span")]
    NotACodeSpan(String),
    /// A code span holds neither a tag nor a fact id.
    #[error("{0:?} is neither a tag nor a fact id")]
    NotATagOrId(String),
}

/// Returns the names in the order that the `Facts:` line lists them.
/// The caller joins continuation lines with one space before the call.
///
/// # Errors
///
/// Each [`FactsLineError`] variant names the rule that the line breaks.
pub fn facts_line(text: &str) -> Result<Vec<String>, FactsLineError> {
    let body = text
        .strip_prefix(FACTS_PREFIX)
        .and_then(|rest| rest.strip_prefix(' '))
        .ok_or(FactsLineError::NoPrefix)?;
    let items = body
        .strip_suffix('.')
        .ok_or(FactsLineError::NoFinalPeriod)?;
    items
        .split(", ")
        .map(|item| {
            let name = item
                .strip_prefix('`')
                .and_then(|rest| rest.strip_suffix('`'))
                .filter(|name| !name.is_empty() && !name.contains('`'))
                .ok_or_else(|| FactsLineError::NotACodeSpan(item.to_string()))?;
            if is_fact_id(name) || Tag::parse(name).is_some() {
                Ok(name.to_string())
            } else {
                Err(FactsLineError::NotATagOrId(name.to_string()))
            }
        })
        .collect()
}

#[cfg(test)]
#[path = "tests/facts_line_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/tag_mention_tests.rs"]
mod tag_mention_tests;
