//! The `Facts:` line that ends the doc comment of an item: the tags and
//! fact ids that the item rests on.
//!
//! The row form is ``Facts: `<tag or fact id>`, `<tag or fact id>`.``,
//! such as ``Facts: `hcall:net_control`.``. The page form names a fact
//! page under `docs/reference/facts/` and its sections. It stays valid
//! only while its page exists.

use super::rows::{is_fact_id, Tag};

/// The text that opens a `Facts:` line.
pub const FACTS_PREFIX: &str = "Facts:";

/// The directory of the fact pages that the page form names.
pub const PAGE_DIR: &str = "docs/reference/facts/";

/// What a `Facts:` line names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FactsLine {
    /// The row form: each name is a tag or a fact id.
    Rows(Vec<String>),
    /// The page form: each path is a fact page under [`PAGE_DIR`].
    Pages(Vec<String>),
}

/// Why [`facts_line`] refuses a line.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FactsLineError {
    /// The text does not open with [`FACTS_PREFIX`] and a space.
    #[error("the line does not open with `Facts: `")]
    NoPrefix,
    /// The row form does not end in a period.
    #[error("the line does not end in a period")]
    NoFinalPeriod,
    /// An item of the row form is not one code span.
    #[error("{0:?} is not one code span")]
    NotACodeSpan(String),
    /// A code span of the row form holds neither a tag nor a fact id.
    #[error("{0:?} is neither a tag nor a fact id")]
    NotATagOrId(String),
    /// A page form path does not name a markdown page.
    #[error("{0:?} is not a markdown page")]
    NotAPage(String),
    /// A path under [`PAGE_DIR`] is not one code span of the page form.
    #[error("a path under `docs/reference/facts/` is not one code span in {0:?}")]
    PageNotACodeSpan(String),
    /// A code span of the page form reads as a tag or a fact id, which
    /// only the row form names.
    #[error("{0:?} is a tag or a fact id on a line in the page form")]
    NameInPageForm(String),
}

/// The code spans of `text`, in order.
fn code_spans(text: &str) -> impl Iterator<Item = &str> {
    text.split('`').skip(1).step_by(2)
}

/// Reads one `Facts:` line, its continuation lines joined to it by one
/// space.
///
/// A line that names a path under [`PAGE_DIR`] is in the page form, and
/// each such path is a page. Every other line is in the row form.
///
/// The page form is refused when it would leave a name unread: each
/// path is one code span, and no other span is a tag or a fact id.
///
/// # Errors
///
/// Each [`FactsLineError`] variant names the rule that the line breaks.
pub fn facts_line(text: &str) -> Result<FactsLine, FactsLineError> {
    let body = text
        .strip_prefix(FACTS_PREFIX)
        .and_then(|rest| rest.strip_prefix(' '))
        .ok_or(FactsLineError::NoPrefix)?;
    let page_opener = format!("`{PAGE_DIR}");
    if body.contains(&page_opener) {
        let mut pages = Vec::new();
        for span in code_spans(body) {
            if span.starts_with(PAGE_DIR) {
                if !span.ends_with(".md") {
                    return Err(FactsLineError::NotAPage(span.to_string()));
                }
                pages.push(span.to_string());
            } else if is_fact_id(span) || Tag::parse(span).is_some() {
                // Every name of a `Facts:` line is checked against the
                // tables, and the page form gives its caller no names.
                return Err(FactsLineError::NameInPageForm(span.to_string()));
            }
        }
        // A path that is not a span of its own, such as one in doubled
        // backticks, would pass with no check that its page exists.
        if pages.len() != body.matches(&page_opener).count() {
            return Err(FactsLineError::PageNotACodeSpan(body.to_string()));
        }
        return Ok(FactsLine::Pages(pages));
    }
    let items = body
        .strip_suffix('.')
        .ok_or(FactsLineError::NoFinalPeriod)?;
    let names = items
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
        .collect::<Result<_, _>>()?;
    Ok(FactsLine::Rows(names))
}

#[cfg(test)]
#[path = "tests/facts_line_tests.rs"]
mod tests;
