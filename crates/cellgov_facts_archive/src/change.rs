//! Applies one change to the texts of the facts tables.
//!
//! A change starts from tables that keep every row rule and returns tables that keep them.
//! A row that the change does not touch keeps its bytes.
//! The caller opens and writes the files.

use cellgov_archive::{parse, render_sorted, TableSpec, NONE};

use super::check::{check_tables, ArchiveNames};
use super::rows::{check_replacement, FactsError, TableTexts};
use super::spec::{Status, FACT, FACT_CITATION, FACT_TAG, TAG};

/// The cells of a new fact. A cell that takes no value holds [`NONE`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewFact {
    /// `fact.id`.
    pub id: String,
    /// `fact.fw`.
    pub fw: String,
    /// `fact.image`.
    pub image: String,
    /// `fact.address`.
    pub address: String,
    /// `fact.evidence`.
    pub evidence: String,
    /// `fact.text`.
    pub text: String,
    /// The fact's citations. A fact without one is `stated`, and any other is `current`.
    pub citations: Vec<String>,
    /// The fact's tags.
    pub tags: Vec<String>,
}

/// The cells and rows of a fact that an edit changes. A column at `None` keeps its cell.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FactEdit {
    /// `fact.fw`.
    pub fw: Option<String>,
    /// `fact.image`.
    pub image: Option<String>,
    /// `fact.address`.
    pub address: Option<String>,
    /// `fact.evidence`.
    pub evidence: Option<String>,
    /// `fact.replaced_by`.
    pub replaced_by: Option<String>,
    /// `fact.text`.
    pub text: Option<String>,
    /// Citations that the edit removes.
    pub remove_citations: Vec<String>,
    /// Citations that the edit adds. A `stated` fact becomes `current`.
    pub add_citations: Vec<String>,
    /// Tags that the edit removes.
    pub remove_tags: Vec<String>,
    /// Tags that the edit adds.
    pub add_tags: Vec<String>,
}

/// One change to the facts tables.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// Adds a fact with its citations and tags.
    Add(NewFact),
    /// Changes a fact, its citations or its tags.
    Edit {
        /// The fact.
        id: String,
        /// What changes.
        edit: FactEdit,
    },
    /// Marks a fact `withdrawn`.
    /// Each earlier row that names the fact as its replacement then names `replaced_by`.
    Withdraw {
        /// The wrong fact.
        id: String,
        /// The live fact that replaces it.
        replaced_by: String,
    },
    /// Adds a tag to `tag.tsv`.
    AddTag {
        /// The tag.
        tag: String,
        /// What the tag stands for.
        description: String,
    },
}

impl Change {
    /// The fact or the tag that the change names.
    pub fn subject(&self) -> &str {
        match self {
            Self::Add(fact) => &fact.id,
            Self::Edit { id, .. } | Self::Withdraw { id, .. } => id,
            Self::AddTag { tag, .. } => tag,
        }
    }
}

/// Why [`change_tables`] refuses a change.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ChangeError {
    /// The tables break a row rule before the change.
    #[error("the tables break a rule before the change: {0}")]
    Tables(#[source] FactsError),
    /// The tables would break a row rule after the change.
    /// A line number in `rule` counts the rows of the changed table.
    #[error("{subject}: the change breaks a rule: {rule}")]
    Refused {
        /// The fact or the tag that the change names.
        subject: String,
        /// The rule and the row.
        #[source]
        rule: FactsError,
    },
    /// `fact.tsv` already holds the ID of the new fact.
    #[error("fact {id}: fact.tsv already holds this id")]
    FactExists {
        /// The fact.
        id: String,
    },
    /// `fact.tsv` holds no row for an ID that the change names.
    #[error("fact {id}: fact.tsv holds no row with this id")]
    UnknownFact {
        /// The fact.
        id: String,
    },
    /// `tag.tsv` already holds the new tag.
    #[error("tag {tag}: tag.tsv already holds this tag")]
    TagExists {
        /// The tag.
        tag: String,
    },
    /// The fact to withdraw is already `withdrawn`.
    #[error("fact {id}: already withdrawn, with the replacement {replaced_by}")]
    AlreadyWithdrawn {
        /// The fact.
        id: String,
        /// Its replacement.
        replaced_by: String,
    },
    /// The edit would leave a `withdrawn` fact without the citations it had.
    #[error("fact {id}: withdrawn, and its last citation row must stay")]
    WithdrawnUncited {
        /// The fact.
        id: String,
    },
    /// The fact has no such citation to remove.
    #[error("fact {id}: no citation row holds {citation:?}")]
    CitationAbsent {
        /// The fact.
        id: String,
        /// The citation.
        citation: String,
    },
    /// The fact has no such tag to remove.
    #[error("fact {id}: no tag row holds {tag:?}")]
    TagAbsent {
        /// The fact.
        id: String,
        /// The tag.
        tag: String,
    },
}

/// The texts of the four facts tables after a change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangedTables {
    tag: String,
    fact: String,
    fact_citation: String,
    fact_tag: String,
}

impl ChangedTables {
    /// Lists each table whose text differs from `before`, in the order to write them.
    ///
    /// `fact.tsv` comes last. If an add stops before that write, its citation and tag rows
    /// name no fact, and [`check_tables`] refuses them.
    pub fn differences<'t>(&'t self, before: &TableTexts<'t>) -> Vec<TableChange<'t>> {
        [
            (&TAG, before.tag, self.tag.as_str()),
            (&FACT_CITATION, before.fact_citation, &self.fact_citation),
            (&FACT_TAG, before.fact_tag, &self.fact_tag),
            (&FACT, before.fact, &self.fact),
        ]
        .into_iter()
        .filter(|(_, old, new)| old != new)
        .map(|(table, old, new)| TableChange { table, old, new })
        .collect()
    }
}

/// One table that a change rewrites.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TableChange<'t> {
    /// The table.
    pub table: &'static TableSpec,
    /// Its text before the change.
    pub old: &'t str,
    /// Its text after the change.
    pub new: &'t str,
}

const fn same(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

/// The index of a column of `fact.tsv`. An unknown name stops the build.
const fn fact_column(name: &str) -> usize {
    let mut i = 0;
    while i < FACT.columns.len() {
        if same(FACT.columns[i].name, name) {
            return i;
        }
        i += 1;
    }
    panic!("fact.tsv has no column of that name")
}

const ID: usize = fact_column("id");
const FW: usize = fact_column("fw");
const IMAGE: usize = fact_column("image");
const ADDRESS: usize = fact_column("address");
const EVIDENCE: usize = fact_column("evidence");
const STATUS: usize = fact_column("status");
const REPLACED_BY: usize = fact_column("replaced_by");
const TEXT: usize = fact_column("text");

type Rows = Vec<Vec<String>>;

struct TableRows {
    tag: Rows,
    fact: Rows,
    fact_citation: Rows,
    fact_tag: Rows,
}

impl TableRows {
    fn read(texts: &TableTexts<'_>) -> Result<Self, FactsError> {
        Ok(Self {
            tag: parse(&TAG, texts.tag)?.rows,
            fact: parse(&FACT, texts.fact)?.rows,
            fact_citation: parse(&FACT_CITATION, texts.fact_citation)?.rows,
            fact_tag: parse(&FACT_TAG, texts.fact_tag)?.rows,
        })
    }

    fn render(self) -> Result<ChangedTables, FactsError> {
        Ok(ChangedTables {
            tag: render_sorted(&TAG, self.tag)?,
            fact: render_sorted(&FACT, self.fact)?,
            fact_citation: render_sorted(&FACT_CITATION, self.fact_citation)?,
            fact_tag: render_sorted(&FACT_TAG, self.fact_tag)?,
        })
    }

    fn fact_index(&self, id: &str) -> Result<usize, ChangeError> {
        self.fact
            .iter()
            .position(|row| row[ID] == id)
            .ok_or_else(|| ChangeError::UnknownFact { id: id.to_string() })
    }

    fn is_withdrawn(&self, index: usize) -> bool {
        self.fact[index][STATUS] == Status::Withdrawn.label()
    }

    fn add(&mut self, new: &NewFact) -> Result<(), ChangeError> {
        if self.fact_index(&new.id).is_ok() {
            return Err(ChangeError::FactExists { id: new.id.clone() });
        }
        let status = if new.citations.is_empty() {
            Status::Stated
        } else {
            Status::Current
        };
        let mut row = vec![NONE.to_string(); FACT.columns.len()];
        for (column, cell) in [
            (ID, new.id.as_str()),
            (FW, &new.fw),
            (IMAGE, &new.image),
            (ADDRESS, &new.address),
            (EVIDENCE, &new.evidence),
            (STATUS, status.label()),
            (TEXT, &new.text),
        ] {
            row[column] = cell.to_string();
        }
        self.fact.push(row);
        add_pairs(&mut self.fact_citation, &new.id, &new.citations);
        add_pairs(&mut self.fact_tag, &new.id, &new.tags);
        Ok(())
    }

    fn edit(&mut self, id: &str, edit: &FactEdit) -> Result<(), ChangeError> {
        let index = self.fact_index(id)?;
        for (column, cell) in [
            (FW, &edit.fw),
            (IMAGE, &edit.image),
            (ADDRESS, &edit.address),
            (EVIDENCE, &edit.evidence),
            (REPLACED_BY, &edit.replaced_by),
            (TEXT, &edit.text),
        ] {
            if let Some(cell) = cell {
                self.fact[index][column].clone_from(cell);
            }
        }
        if !edit.add_citations.is_empty() && !self.is_withdrawn(index) {
            self.fact[index][STATUS] = Status::Current.label().to_string();
        }
        let cited = |rows: &Rows| rows.iter().any(|row| row[0] == id);
        let was_cited = cited(&self.fact_citation);
        remove_pairs(&mut self.fact_citation, id, &edit.remove_citations).map_err(|citation| {
            ChangeError::CitationAbsent {
                id: id.to_string(),
                citation,
            }
        })?;
        remove_pairs(&mut self.fact_tag, id, &edit.remove_tags).map_err(|tag| {
            ChangeError::TagAbsent {
                id: id.to_string(),
                tag,
            }
        })?;
        add_pairs(&mut self.fact_citation, id, &edit.add_citations);
        add_pairs(&mut self.fact_tag, id, &edit.add_tags);
        // A withdrawn row keeps its source. The table rules cannot see that it had one.
        if self.is_withdrawn(index) && was_cited && !cited(&self.fact_citation) {
            return Err(ChangeError::WithdrawnUncited { id: id.to_string() });
        }
        Ok(())
    }

    fn withdraw(&mut self, id: &str, replaced_by: &str) -> Result<(), ChangeError> {
        let index = self.fact_index(id)?;
        if self.is_withdrawn(index) {
            return Err(ChangeError::AlreadyWithdrawn {
                id: id.to_string(),
                replaced_by: self.fact[index][REPLACED_BY].clone(),
            });
        }
        let replacement = self.fact_index(replaced_by)?;
        // The check comes before the earlier rows move to the replacement.
        // One of those rows can be the replacement itself, and the refusal would then name it.
        check_replacement(id, replaced_by, self.is_withdrawn(replacement)).map_err(|rule| {
            ChangeError::Refused {
                subject: id.to_string(),
                rule,
            }
        })?;
        for row in self.fact.iter_mut().filter(|row| row[REPLACED_BY] == id) {
            row[REPLACED_BY] = replaced_by.to_string();
        }
        self.fact[index][STATUS] = Status::Withdrawn.label().to_string();
        self.fact[index][REPLACED_BY] = replaced_by.to_string();
        Ok(())
    }

    fn add_tag(&mut self, tag: &str, description: &str) -> Result<(), ChangeError> {
        if self.tag.iter().any(|row| row[0] == tag) {
            return Err(ChangeError::TagExists {
                tag: tag.to_string(),
            });
        }
        self.tag
            .push(vec![tag.to_string(), description.to_string()]);
        Ok(())
    }

    fn apply(&mut self, change: &Change) -> Result<(), ChangeError> {
        match change {
            Change::Add(new) => self.add(new),
            Change::Edit { id, edit } => self.edit(id, edit),
            Change::Withdraw { id, replaced_by } => self.withdraw(id, replaced_by),
            Change::AddTag { tag, description } => self.add_tag(tag, description),
        }
    }
}

fn add_pairs(rows: &mut Rows, id: &str, cells: &[String]) {
    rows.extend(cells.iter().map(|cell| vec![id.to_string(), cell.clone()]));
}

/// Removes the row that pairs `id` with each cell, or returns the first cell that has no row.
fn remove_pairs(rows: &mut Rows, id: &str, cells: &[String]) -> Result<(), String> {
    for cell in cells {
        let index = rows
            .iter()
            .position(|row| row[0] == id && row[1] == *cell)
            .ok_or_else(|| cell.clone())?;
        rows.remove(index);
    }
    Ok(())
}

/// Applies `change` to `texts` and checks the result against every row rule.
///
/// # Errors
///
/// Each [`ChangeError`] variant names the rule and the fact or tag that breaks it.
pub fn change_tables(
    texts: &TableTexts<'_>,
    names: &ArchiveNames,
    change: &Change,
) -> Result<ChangedTables, ChangeError> {
    check_tables(texts, names).map_err(ChangeError::Tables)?;
    let mut rows = TableRows::read(texts).map_err(ChangeError::Tables)?;
    rows.apply(change)?;
    let refused = |rule| ChangeError::Refused {
        subject: change.subject().to_string(),
        rule,
    };
    let changed = rows.render().map_err(refused)?;
    check_tables(
        &TableTexts {
            firmware: texts.firmware,
            tag: &changed.tag,
            fact: &changed.fact,
            fact_citation: &changed.fact_citation,
            fact_tag: &changed.fact_tag,
        },
        names,
    )
    .map_err(refused)?;
    Ok(changed)
}

#[cfg(test)]
#[path = "tests/change_tests.rs"]
mod tests;
