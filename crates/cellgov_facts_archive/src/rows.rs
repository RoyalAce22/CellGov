//! The typed rows of the facts tables, and the rules that tie the four
//! tables together.

use std::collections::BTreeSet;
use std::fmt;

use cellgov_archive::{check_references, parse, ArchiveError, ColumnKind, Table, FIRMWARE, NONE};

use super::facts_line::tag_mentions;
use super::spec::{Status, TagKind, FACT, FACT_CITATION, FACT_TAG, STATUSES, TAG};

/// Why [`read_tables`] or [`check_archive_tags`] refuses the tables.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FactsError {
    /// A table breaks a rule of the table loader.
    #[error("{0}")]
    Archive(#[from] ArchiveError),
    /// The ID fails the format check in [`is_fact_id`].
    #[error("fact.tsv line {line}: {id:?} is not a fact id")]
    BadFactId {
        /// The 1-based line.
        line: usize,
        /// The cell.
        id: String,
    },
    /// A tag is not `<kind>:<name>` with a kind of [`TAG_KINDS`](crate::TAG_KINDS).
    #[error("{table}.tsv line {line}: {tag:?} is not a tag")]
    BadTag {
        /// The table.
        table: &'static str,
        /// The 1-based line.
        line: usize,
        /// The cell.
        tag: String,
    },
    /// A fact's text or a tag's description names a tag absent from `tag.tsv`.
    #[error("{table}.tsv line {line}: tag {tag:?} is absent from tag.tsv")]
    UnknownTagMention {
        /// The table.
        table: &'static str,
        /// The 1-based line.
        line: usize,
        /// The tag.
        tag: String,
    },
    /// The address cell fails the format check in [`Address::parse`].
    #[error("fact.tsv line {line}: {address:?} is not a lowercase hex address, a range or none")]
    BadAddress {
        /// The 1-based line.
        line: usize,
        /// The cell.
        address: String,
    },
    /// An address needs both an image and a firmware version.
    #[error("fact {id}: an address requires fw and image")]
    AddressWithoutImageVersion {
        /// The fact.
        id: String,
    },
    /// A fact's image tag must match its image column.
    #[error("fact {id}: {tag} does not match the image column")]
    ImageTagMismatch {
        /// The fact.
        id: String,
        /// The image tag.
        tag: String,
    },
    /// A citation holds a bracket and is not one whole bracketed tag.
    #[error("fact_citation.tsv line {line}: {citation:?} is not one bracketed tag")]
    BadCitation {
        /// The 1-based line.
        line: usize,
        /// The cell.
        citation: String,
    },
    /// A `withdrawn` fact names no fact that replaces it.
    #[error("fact {id}: withdrawn, and replaced_by is none")]
    WithdrawnUnreplaced {
        /// The fact.
        id: String,
    },
    /// A `withdrawn` fact names itself as its replacement.
    #[error("fact {id}: replaced by itself")]
    SelfReplaced {
        /// The fact.
        id: String,
    },
    /// A `withdrawn` fact names a `withdrawn` fact as its replacement.
    #[error("fact {id}: replacement {replacement} is withdrawn")]
    ReplacementWithdrawn {
        /// The withdrawn fact.
        id: String,
        /// Its withdrawn replacement.
        replacement: String,
    },
    /// A fact that is not `withdrawn` names a replacement.
    #[error("fact {id}: {status}, and replaced_by names a fact")]
    ReplacedButLive {
        /// The fact.
        id: String,
        /// The fact's status label.
        status: &'static str,
    },
    /// A `current` fact has no citation row.
    #[error("fact {id}: current, and no citation row names it")]
    CurrentUncited {
        /// The fact.
        id: String,
    },
    /// A `stated` fact has a citation row.
    #[error("fact {id}: stated, and a citation row names it")]
    StatedCited {
        /// The fact.
        id: String,
    },
    /// An `hcall:` tag names no row of the LV1 archive's `hypercall.tsv`.
    #[error("tag {tag}: hypercall.tsv has no hypercall of that name")]
    UnknownHypercall {
        /// The tag.
        tag: String,
    },
    /// A `syscall:` tag names no row of the LV2 archive's `presence.tsv`.
    #[error("tag {tag}: presence.tsv has no syscall of that number")]
    UnknownSyscall {
        /// The tag.
        tag: String,
    },
}

/// Where in its image a fact lies: one `fact.address` cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Address {
    /// One address, such as `0x3083a8`.
    At(u64),
    /// The addresses from `lo` to `hi`, such as `0x30829c-0x3082b0`.
    Range {
        /// The first address.
        lo: u64,
        /// The last address, above `lo`.
        hi: u64,
    },
}

fn address_word(text: &str) -> Option<u64> {
    let digits = text.strip_prefix("0x")?;
    let canonical = (1..=16).contains(&digits.len())
        && digits
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        && (digits == "0" || !digits.starts_with('0'));
    canonical
        .then(|| u64::from_str_radix(digits, 16).ok())
        .flatten()
}

impl Address {
    /// Parses a lowercase hexadecimal address or range with an `0x` prefix per endpoint.
    /// Extra leading zeros are invalid. A range's upper endpoint must exceed its lower endpoint.
    pub fn parse(text: &str) -> Option<Self> {
        match text.split_once('-') {
            None => address_word(text).map(Address::At),
            Some((lo, hi)) => {
                let (lo, hi) = (address_word(lo)?, address_word(hi)?);
                (lo < hi).then_some(Address::Range { lo, hi })
            }
        }
    }
}

/// A tag written `<kind>:<name>`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Tag {
    /// What the tag names.
    pub kind: TagKind,
    /// The name: lowercase letters, digits and `_ . / -`.
    pub name: String,
}

impl Tag {
    /// Parses a tag with a kind from [`TAG_KINDS`](crate::TAG_KINDS) and a nonempty name.
    pub fn parse(text: &str) -> Option<Self> {
        let (kind, name) = text.split_once(':')?;
        let kind = TagKind::from_label(kind)?;
        let well_formed = !name.is_empty()
            && name
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_./-".contains(&b));
        well_formed.then(|| Tag {
            kind,
            name: name.to_string(),
        })
    }
}

impl fmt::Display for Tag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.kind.label(), self.name)
    }
}

/// Checks for at least two period-separated parts. Each part must be nonempty.
/// Each part accepts lowercase ASCII letters, decimal digits and `_`.
pub fn is_fact_id(text: &str) -> bool {
    let words: Vec<&str> = text.split('.').collect();
    words.len() >= 2
        && words.iter().all(|word| {
            !word.is_empty()
                && word
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        })
}

/// One row of `fact.tsv`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FactRow {
    /// The fact's id.
    pub id: String,
    /// The firmware version that supplies the fact. A hardware fact can leave this field empty.
    pub fw: Option<String>,
    /// The firmware image that supplies the fact.
    pub image: Option<String>,
    /// Where in the image the fact lies.
    pub address: Option<Address>,
    /// The label from [`EVIDENCE`](crate::EVIDENCE) that identifies the type of source.
    pub evidence: String,
    /// The fact's status.
    pub status: Status,
    /// The fact that replaces a withdrawn fact.
    pub replaced_by: Option<String>,
    /// The fact: one sentence in the present tense.
    pub text: String,
}

/// One row of `fact_citation.tsv`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CitationRow {
    /// The fact that the citation supports.
    pub fact_id: String,
    /// One bracketed tag, or a source with no tag form as the code names it.
    pub citation: String,
}

/// One row of `fact_tag.tsv`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FactTagRow {
    /// The fact.
    pub fact_id: String,
    /// One of the fact's tags.
    pub tag: Tag,
}

/// One row of `tag.tsv`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagRow {
    /// The tag.
    pub tag: Tag,
    /// What the tag stands for.
    pub description: String,
}

/// The texts of the four facts tables and of the shared firmware table.
#[derive(Debug, Clone, Copy)]
pub struct TableTexts<'a> {
    /// The LV2 archive's `firmware.tsv`.
    pub firmware: &'a str,
    /// `tag.tsv`.
    pub tag: &'a str,
    /// `fact.tsv`.
    pub fact: &'a str,
    /// `fact_citation.tsv`.
    pub fact_citation: &'a str,
    /// `fact_tag.tsv`.
    pub fact_tag: &'a str,
}

/// The four facts tables, read and checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FactTables {
    /// The rows of `tag.tsv`.
    pub tags: Vec<TagRow>,
    /// The rows of `fact.tsv`.
    pub facts: Vec<FactRow>,
    /// The rows of `fact_citation.tsv`.
    pub citations: Vec<CitationRow>,
    /// The rows of `fact_tag.tsv`.
    pub fact_tags: Vec<FactTagRow>,
}

/// Line 1 holds the header, so row index 0 starts on line 2.
fn line_of(index: usize) -> usize {
    index + 2
}

fn tag_cell(table: &'static str, index: usize, cell: &str) -> Result<Tag, FactsError> {
    Tag::parse(cell).ok_or_else(|| FactsError::BadTag {
        table,
        line: line_of(index),
        tag: cell.to_string(),
    })
}

/// Checks every row before it returns the iterator.
///
/// # Errors
///
/// Returns [`ArchiveError::CellCount`] if any row contains a different number of cells.
fn pairs(table: &Table) -> Result<impl Iterator<Item = (usize, &String, &String)>, FactsError> {
    let rows = table
        .rows
        .iter()
        .enumerate()
        .map(|(index, cells)| match &cells[..] {
            [first, second] => Ok((index, first, second)),
            _ => Err(ArchiveError::CellCount {
                table: table.spec.name,
                line: line_of(index),
                expected: 2,
                found: cells.len(),
            }),
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows.into_iter())
}

fn optional(cell: &str) -> Option<String> {
    (cell != NONE).then(|| cell.to_string())
}

fn fact_row(index: usize, cells: &[String]) -> Result<FactRow, FactsError> {
    let [id, fw, image, address, evidence, status, replaced_by, text] = cells else {
        return Err(ArchiveError::CellCount {
            table: FACT.name,
            line: line_of(index),
            expected: FACT.columns.len(),
            found: cells.len(),
        }
        .into());
    };
    if !is_fact_id(id) {
        return Err(FactsError::BadFactId {
            line: line_of(index),
            id: id.clone(),
        });
    }
    let address = match optional(address) {
        None => None,
        Some(cell) => Some(Address::parse(&cell).ok_or(FactsError::BadAddress {
            line: line_of(index),
            address: cell,
        })?),
    };
    if address.is_some() && (fw == NONE || image == NONE) {
        return Err(FactsError::AddressWithoutImageVersion { id: id.clone() });
    }
    let status = Status::from_label(status).ok_or_else(|| ArchiveError::BadCell {
        table: FACT.name,
        line: line_of(index),
        column: "status",
        cell: status.clone(),
        expected: ColumnKind::Enum(STATUSES).describe(),
    })?;
    Ok(FactRow {
        id: id.clone(),
        fw: optional(fw),
        image: optional(image),
        address,
        evidence: evidence.clone(),
        status,
        replaced_by: optional(replaced_by),
        text: text.clone(),
    })
}

/// Checks bracket placement without checking the citation's source.
fn is_whole_citation(citation: &str) -> bool {
    let brackets = |text: &str| text.contains(['[', ']']);
    match citation
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
    {
        Some(body) => !body.is_empty() && !brackets(body),
        None => !brackets(citation),
    }
}

/// Checks that `replacement` can replace the withdrawn fact `id`.
pub(super) fn check_replacement(
    id: &str,
    replacement: &str,
    replacement_withdrawn: bool,
) -> Result<(), FactsError> {
    if id == replacement {
        return Err(FactsError::SelfReplaced { id: id.to_string() });
    }
    if replacement_withdrawn {
        return Err(FactsError::ReplacementWithdrawn {
            id: id.to_string(),
            replacement: replacement.to_string(),
        });
    }
    Ok(())
}

fn check_statuses(facts: &[FactRow], citations: &[CitationRow]) -> Result<(), FactsError> {
    let cited: BTreeSet<&str> = citations.iter().map(|row| row.fact_id.as_str()).collect();
    let withdrawn: BTreeSet<&str> = facts
        .iter()
        .filter(|fact| fact.status == Status::Withdrawn)
        .map(|fact| fact.id.as_str())
        .collect();
    for fact in facts {
        let id = || fact.id.clone();
        match (fact.status, &fact.replaced_by) {
            (Status::Withdrawn, None) => return Err(FactsError::WithdrawnUnreplaced { id: id() }),
            (Status::Withdrawn, Some(by)) => {
                check_replacement(&fact.id, by, withdrawn.contains(by.as_str()))?;
            }
            (Status::Current | Status::Stated, Some(_)) => {
                return Err(FactsError::ReplacedButLive {
                    id: id(),
                    status: fact.status.label(),
                })
            }
            _ => {}
        }
        let has_citation = cited.contains(fact.id.as_str());
        match fact.status {
            Status::Current if !has_citation => {
                return Err(FactsError::CurrentUncited { id: id() })
            }
            Status::Stated if has_citation => return Err(FactsError::StatedCited { id: id() }),
            _ => {}
        }
    }
    Ok(())
}

fn check_tag_mentions<'a>(
    table: &'static str,
    texts: impl Iterator<Item = &'a str>,
    known: &BTreeSet<String>,
) -> Result<(), FactsError> {
    for (index, text) in texts.enumerate() {
        if let Some(tag) = tag_mentions(text).find(|tag| !known.contains(*tag)) {
            return Err(FactsError::UnknownTagMention {
                table,
                line: line_of(index),
                tag: tag.to_string(),
            });
        }
    }
    Ok(())
}

fn check_fact_tags(facts: &[FactRow], fact_tags: &[FactTagRow]) -> Result<(), FactsError> {
    for row in fact_tags
        .iter()
        .filter(|row| row.tag.kind == TagKind::Image)
    {
        // The table loader checked this reference, and the fact table is sorted by ID.
        let image = facts
            .binary_search_by(|fact| fact.id.cmp(&row.fact_id))
            .ok()
            .and_then(|index| facts[index].image.as_deref());
        if image != Some(row.tag.name.as_str()) {
            return Err(FactsError::ImageTagMismatch {
                id: row.fact_id.clone(),
                tag: row.tag.to_string(),
            });
        }
    }
    Ok(())
}

/// Checks the facts tables and resolves `fact.fw` against the shared firmware table.
/// Use [`check_archive_tags`] to check tags against the LV1 and LV2 archives.
///
/// # Errors
///
/// Returns [`FactsError::Archive`] for table loader errors and the corresponding
/// [`FactsError`] variant for row errors.
pub fn read_tables(texts: &TableTexts<'_>) -> Result<FactTables, FactsError> {
    let tables: [Table; 5] = [
        parse(&FIRMWARE, texts.firmware)?,
        parse(&TAG, texts.tag)?,
        parse(&FACT, texts.fact)?,
        parse(&FACT_CITATION, texts.fact_citation)?,
        parse(&FACT_TAG, texts.fact_tag)?,
    ];
    check_references(&tables)?;
    let [_, tag, fact, fact_citation, fact_tag] = tables;
    let tags = tag_rows(&tag)?;
    let facts = fact_rows(&fact)?;
    let citations = citation_rows(&fact_citation)?;
    let fact_tags = fact_tag_rows(&fact_tag)?;
    check_statuses(&facts, &citations)?;
    let known_tags = tags.iter().map(|row| row.tag.to_string()).collect();
    check_tag_mentions(
        FACT.name,
        facts.iter().map(|row| row.text.as_str()),
        &known_tags,
    )?;
    check_tag_mentions(
        TAG.name,
        tags.iter().map(|row| row.description.as_str()),
        &known_tags,
    )?;
    check_fact_tags(&facts, &fact_tags)?;
    Ok(FactTables {
        tags,
        facts,
        citations,
        fact_tags,
    })
}

fn tag_rows(table: &Table) -> Result<Vec<TagRow>, FactsError> {
    pairs(table)?
        .map(|(index, name, description)| {
            Ok(TagRow {
                tag: tag_cell(TAG.name, index, name)?,
                description: description.clone(),
            })
        })
        .collect()
}

fn fact_rows(table: &Table) -> Result<Vec<FactRow>, FactsError> {
    table
        .rows
        .iter()
        .enumerate()
        .map(|(index, cells)| fact_row(index, cells))
        .collect()
}

fn citation_rows(table: &Table) -> Result<Vec<CitationRow>, FactsError> {
    pairs(table)?
        .map(|(index, fact_id, citation)| {
            if !is_whole_citation(citation) {
                return Err(FactsError::BadCitation {
                    line: line_of(index),
                    citation: citation.clone(),
                });
            }
            Ok(CitationRow {
                fact_id: fact_id.clone(),
                citation: citation.clone(),
            })
        })
        .collect()
}

fn fact_tag_rows(table: &Table) -> Result<Vec<FactTagRow>, FactsError> {
    pairs(table)?
        .map(|(index, fact_id, tag)| {
            Ok(FactTagRow {
                fact_id: fact_id.clone(),
                tag: tag_cell(FACT_TAG.name, index, tag)?,
            })
        })
        .collect()
}

/// Checks that hypercall and syscall tags name entries in their reference tables.
/// Supply names from `hypercall.tsv` and syscall numbers from `presence.tsv`.
///
/// # Errors
///
/// - Returns [`FactsError::UnknownHypercall`] if the name is absent from `hypercalls`.
/// - Returns [`FactsError::UnknownSyscall`] if the number is absent from `syscalls`
///   or the name differs from its decimal representation.
pub fn check_archive_tags(
    tags: &[TagRow],
    hypercalls: &BTreeSet<String>,
    syscalls: &BTreeSet<u64>,
) -> Result<(), FactsError> {
    for row in tags {
        let tag = || row.tag.to_string();
        match row.tag.kind {
            TagKind::Hypercall if !hypercalls.contains(&row.tag.name) => {
                return Err(FactsError::UnknownHypercall { tag: tag() })
            }
            // Match the spelling in `presence.tsv` so each syscall has one tag.
            TagKind::Syscall
                if !row.tag.name.parse::<u64>().is_ok_and(|number| {
                    number.to_string() == row.tag.name && syscalls.contains(&number)
                }) =>
            {
                return Err(FactsError::UnknownSyscall { tag: tag() })
            }
            _ => {}
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "tests/rows_tests.rs"]
mod tests;
