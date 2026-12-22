//! The typed rows of the facts tables, and the rules that tie the four
//! tables together.

use std::collections::BTreeSet;
use std::fmt;

use cellgov_lv2_archive::{
    check_references, parse, ArchiveError, ColumnKind, Table, FIRMWARE, NONE,
};

use super::spec::{FACT, FACT_CITATION, FACT_TAG, STATUSES, TAG, TAG_KINDS};

/// Why [`read_tables`] or [`check_archive_tags`] refuses the tables.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FactsError {
    /// A table breaks a rule of the table loader.
    #[error(transparent)]
    Archive(#[from] ArchiveError),
    /// An id is not lowercase words of letters, digits and `_` joined by `.`.
    #[error("fact.tsv line {line}: {id:?} is not a fact id")]
    BadFactId {
        /// The 1-based line.
        line: usize,
        /// The cell.
        id: String,
    },
    /// A tag is not `<kind>:<name>` with a kind of [`TAG_KINDS`].
    #[error("{table}.tsv line {line}: {tag:?} is not a tag")]
    BadTag {
        /// The table.
        table: &'static str,
        /// The 1-based line.
        line: usize,
        /// The cell.
        tag: String,
    },
    /// An address is not `0x<hex>` or `0x<hex>-0x<hex>` with a rising range.
    #[error("fact.tsv line {line}: {address:?} is not an address, a range or none")]
    BadAddress {
        /// The 1-based line.
        line: usize,
        /// The cell.
        address: String,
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

/// The status of a fact: one label of `fact.status`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// The fact holds, and one or more citation rows give its source.
    Current,
    /// The fact has no source yet, and no citation row.
    Stated,
    /// A read showed the fact wrong, and another fact replaces it.
    Withdrawn,
}

impl Status {
    /// The label in `fact.status`.
    pub fn label(self) -> &'static str {
        match self {
            Status::Current => "current",
            Status::Stated => "stated",
            Status::Withdrawn => "withdrawn",
        }
    }

    fn from_label(label: &str) -> Option<Self> {
        [Status::Current, Status::Stated, Status::Withdrawn]
            .into_iter()
            .find(|status| status.label() == label)
    }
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

/// One `0x` word of an address: lowercase digits and no leading zero.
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
    /// Reads `0x<hex>` or `0x<hex>-0x<hex>`, with lowercase digits, no
    /// leading zero and a range that rises.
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

/// A tag: a kind of [`TAG_KINDS`] and a name, written `<kind>:<name>`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Tag {
    /// The kind, a label of [`TAG_KINDS`].
    pub kind: &'static str,
    /// The name: lowercase letters, digits and `_ . / -`.
    pub name: String,
}

impl Tag {
    /// Reads `<kind>:<name>`, or gives `None` when the text is not a tag.
    pub fn parse(text: &str) -> Option<Self> {
        let (kind, name) = text.split_once(':')?;
        let kind = TAG_KINDS.iter().find(|known| **known == kind)?;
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
        write!(f, "{}:{}", self.kind, self.name)
    }
}

/// Whether `text` is a fact id: two or more words of lowercase letters,
/// digits and `_`, joined by `.`, such as
/// `lv1.network.net_control.check_order`.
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
    /// The firmware version the fact was read on, or `None` for a fact
    /// of the hardware.
    pub fw: Option<String>,
    /// The image the fact was read from.
    pub image: Option<String>,
    /// Where in the image the fact lies.
    pub address: Option<Address>,
    /// The label of [`EVIDENCE`](crate::EVIDENCE) for the fact's source.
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

/// The 1-based line of the row at `index`: line 1 is the header.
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

/// Each row of a two-column table, with its index.
///
/// # Errors
///
/// [`ArchiveError::CellCount`] if a row does not hold two cells.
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

/// Whether a citation is one whole bracketed tag, or holds no bracket.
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

/// Checks the status rules of each fact against the citation rows.
fn check_statuses(facts: &[FactRow], citations: &[CitationRow]) -> Result<(), FactsError> {
    let cited: BTreeSet<&str> = citations.iter().map(|row| row.fact_id.as_str()).collect();
    for fact in facts {
        let id = || fact.id.clone();
        match (fact.status, &fact.replaced_by) {
            (Status::Withdrawn, None) => return Err(FactsError::WithdrawnUnreplaced { id: id() }),
            (Status::Withdrawn, Some(by)) if *by == fact.id => {
                return Err(FactsError::SelfReplaced { id: id() })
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

/// Reads the four facts tables and checks every rule that the tables
/// decide alone.
///
/// The firmware table is read only for the references of `fact.fw`.
///
/// # Errors
///
/// - [`FactsError::Archive`] if a table breaks a loader rule: a wrong
///   header or cell count, an unsorted or repeated row, or a cell that
///   names no row of the table it references.
/// - Each other variant of [`FactsError`] except the two that
///   [`check_archive_tags`] gives.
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
    let tags = pairs(&tag)?
        .map(|(index, name, description)| {
            Ok(TagRow {
                tag: tag_cell(TAG.name, index, name)?,
                description: description.clone(),
            })
        })
        .collect::<Result<Vec<_>, FactsError>>()?;
    let facts = fact
        .rows
        .iter()
        .enumerate()
        .map(|(index, cells)| fact_row(index, cells))
        .collect::<Result<Vec<_>, _>>()?;
    let citations = pairs(&fact_citation)?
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
        .collect::<Result<Vec<_>, _>>()?;
    let fact_tags = pairs(&fact_tag)?
        .map(|(index, fact_id, tag)| {
            Ok(FactTagRow {
                fact_id: fact_id.clone(),
                tag: tag_cell(FACT_TAG.name, index, tag)?,
            })
        })
        .collect::<Result<Vec<_>, FactsError>>()?;
    check_statuses(&facts, &citations)?;
    Ok(FactTables {
        tags,
        facts,
        citations,
        fact_tags,
    })
}

/// Checks each `hcall:` and `syscall:` tag against the archive that
/// holds its row.
///
/// `hypercalls` holds the names of the LV1 archive's `hypercall.tsv`,
/// and `syscalls` the numbers of the LV2 archive's `presence.tsv`.
///
/// # Errors
///
/// - [`FactsError::UnknownHypercall`] for an `hcall:` tag whose name
///   `hypercalls` does not hold.
/// - [`FactsError::UnknownSyscall`] for a `syscall:` tag whose name is
///   not a number that `syscalls` holds, written with no leading zero.
pub fn check_archive_tags(
    tags: &[TagRow],
    hypercalls: &BTreeSet<String>,
    syscalls: &BTreeSet<u64>,
) -> Result<(), FactsError> {
    for row in tags {
        let tag = || row.tag.to_string();
        match row.tag.kind {
            "hcall" if !hypercalls.contains(&row.tag.name) => {
                return Err(FactsError::UnknownHypercall { tag: tag() })
            }
            // The name is the number as `presence.tsv` writes it, with no
            // leading zero, so one syscall has one tag.
            "syscall"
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
