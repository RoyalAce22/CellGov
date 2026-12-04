//! Shared field coverage for independent execution references: the
//! field status, the source of a reference, and the one comparison rule
//! the PPU and SPU references apply per field.

use serde::{Deserialize, Serialize};

/// A represented value or an explicit reason that comparison is invalid.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum ReferenceField<T> {
    /// The source represents this field.
    Value {
        /// Expected value.
        value: T,
    },
    /// The architecture leaves this field undefined.
    ///
    /// [Jiang2022 p:7 s:4.2] Most device and emulator inconsistencies trace to behaviour the manual leaves undefined, so the comparison skips such a field.
    Undefined {
        /// Source-specific reason.
        reason: String,
    },
    /// The source cannot represent this field.
    Unsupported {
        /// Source-specific reason.
        reason: String,
    },
}

impl<T> ReferenceField<T> {
    /// The represented value, or `None` for an omitted field.
    pub(crate) fn as_value(&self) -> Option<&T> {
        match self {
            Self::Value { value } => Some(value),
            Self::Undefined { .. } | Self::Unsupported { .. } => None,
        }
    }

    /// The omission of a field whose reason is blank.
    pub(crate) fn blank_reason(&self) -> Option<ReferenceOmission> {
        match self {
            Self::Value { .. } => None,
            Self::Undefined { reason } => reason
                .trim()
                .is_empty()
                .then_some(ReferenceOmission::Undefined),
            Self::Unsupported { reason } => reason
                .trim()
                .is_empty()
                .then_some(ReferenceOmission::Unsupported),
        }
    }
}

/// Why a reference field takes no part in a comparison.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReferenceOmission {
    /// The architecture leaves the field undefined.
    Undefined,
    /// The source cannot represent the field.
    Unsupported,
}

impl ReferenceOmission {
    /// The status as an artifact writes it.
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Undefined => "undefined",
            Self::Unsupported => "unsupported",
        }
    }
}

/// Independent source of a reference observation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ReferenceProvenance {
    /// A vector derived from a cited public architecture rule.
    DocumentedVector {
        /// Official source key, printed page, and section.
        citation: String,
        /// Stable identifier for the chosen source inputs.
        vector_id: String,
    },
    /// An operator-supplied observation from physical hardware.
    HardwareCapture {
        /// Stable operator capture identifier.
        capture_id: String,
        /// Hardware model supplied by the operator.
        device: String,
        /// Firmware and acquisition context supplied by the operator.
        environment: String,
        /// SHA-256 of the original capture artifact.
        source_sha256: String,
    },
}

/// The first provenance field that fails its check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProvenanceFault<'a> {
    /// A required text field is blank.
    Blank(&'static str),
    /// The citation fails the architecture's citation rule.
    Citation(&'a str),
    /// The capture digest is not 64 lowercase hexadecimal digits.
    Digest,
}

impl ReferenceProvenance {
    /// Checks the fields in declaration order; `citation_ok` is the
    /// architecture's citation rule.
    pub(crate) fn check(
        &self,
        citation_ok: impl FnOnce(&str) -> bool,
    ) -> Result<(), ProvenanceFault<'_>> {
        match self {
            Self::DocumentedVector {
                citation,
                vector_id,
            } => {
                require_text("vector_id", vector_id)?;
                if !citation_ok(citation) {
                    return Err(ProvenanceFault::Citation(citation));
                }
            }
            Self::HardwareCapture {
                capture_id,
                device,
                environment,
                source_sha256,
            } => {
                require_text("capture_id", capture_id)?;
                require_text("device", device)?;
                require_text("environment", environment)?;
                if !is_lower_hex(source_sha256, 64) {
                    return Err(ProvenanceFault::Digest);
                }
            }
        }
        Ok(())
    }
}

/// How a cited document prints its page numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PageForm {
    /// A page number, such as `51`.
    Number,
    /// `<chapter>-<page>`, such as `6-34`. The chapter is a number, an
    /// appendix letter, `Glossary` or `Index`.
    ChapterPage,
    /// `<book><page>`, such as `I128`. The book is `I`, `II`, `III` or
    /// `App`, and the page count runs across all the books.
    BookPage,
}

/// Whether `citation` is `<key> p:PAGE s:SECTION` for one of `keys`.
///
/// The page uses the key's [`PageForm`]. The section is not blank and
/// has no outer whitespace.
pub(crate) fn valid_citation(keys: &[(&str, PageForm)], citation: &str) -> bool {
    keys.iter().any(|(key, form)| {
        citation
            .strip_prefix(key)
            .and_then(|rest| rest.strip_prefix(' '))
            .is_some_and(|rest| valid_page_and_section(*form, rest))
    })
}

/// Whether `rest` is `p:PAGE s:SECTION`, with a page in `form` and a
/// trimmed, nonblank section.
fn valid_page_and_section(form: PageForm, rest: &str) -> bool {
    let Some((page, section)) = rest
        .strip_prefix("p:")
        .and_then(|remainder| remainder.split_once(" s:"))
    else {
        return false;
    };
    let page_ok = match form {
        PageForm::Number => is_page_number(page),
        PageForm::ChapterPage => page.split_once('-').is_some_and(|(chapter, number)| {
            let chapter_ok = is_page_number(chapter)
                || (chapter.len() == 1 && chapter.bytes().all(|b| b.is_ascii_uppercase()))
                || chapter == "Glossary"
                || chapter == "Index";
            chapter_ok && is_page_number(number)
        }),
        PageForm::BookPage => ["III", "II", "I", "App"]
            .iter()
            .find_map(|book| page.strip_prefix(book))
            .is_some_and(is_page_number),
    };
    page_ok && !section.trim().is_empty() && section.trim() == section
}

/// Whether `page` is a nonzero number with no leading zero.
fn is_page_number(page: &str) -> bool {
    page.parse::<u16>()
        .is_ok_and(|number| number > 0 && number.to_string() == page)
}

fn require_text(field: &'static str, value: &str) -> Result<(), ProvenanceFault<'static>> {
    if value.trim().is_empty() {
        return Err(ProvenanceFault::Blank(field));
    }
    Ok(())
}

/// Whether `value` is exactly `digits` lowercase hexadecimal digits.
pub(crate) fn is_lower_hex(value: &str, digits: usize) -> bool {
    value.len() == digits
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// A comparison that records each field's verdict under a component.
pub(crate) trait ReferenceComparison {
    /// The component a field is recorded under.
    type Component: Copy;
    /// What a disagreement records.
    type Difference;
    /// Records a field with a represented value.
    fn compared(&mut self, component: Self::Component);
    /// Records a represented field that disagreed.
    fn differs(&mut self, component: Self::Component, difference: Self::Difference);
    /// Records a field the source omits.
    fn omitted(&mut self, component: Self::Component, omission: ReferenceOmission, reason: &str);
}

/// Records one field: compared, and checked with `difference`, when the
/// source represents it; omitted with its reason otherwise.
///
/// [Jiang2022 p:7 s:4.2] Most device and emulator inconsistencies trace to behaviour the manual leaves undefined, so a component the documentation marks undefined is excluded rather than counted as a difference.
/// [McKeeman1998 p:101 s:Differential Testing] Two results can differ and both be correct where the standard leaves a construct undefined, so a field the documentation marks undefined is excluded from the comparison.
pub(crate) fn compare_field<C: ReferenceComparison, T>(
    comparison: &mut C,
    component: C::Component,
    field: &ReferenceField<T>,
    difference: impl FnOnce(&T) -> Option<C::Difference>,
) {
    match field {
        ReferenceField::Value { value } => {
            comparison.compared(component);
            if let Some(difference) = difference(value) {
                comparison.differs(component, difference);
            }
        }
        ReferenceField::Undefined { reason } => {
            comparison.omitted(component, ReferenceOmission::Undefined, reason);
        }
        ReferenceField::Unsupported { reason } => {
            comparison.omitted(component, ReferenceOmission::Unsupported, reason);
        }
    }
}

#[cfg(test)]
#[path = "tests/reference_tests.rs"]
mod tests;
