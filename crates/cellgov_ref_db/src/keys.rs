//! The key columns of each source table, and the `ref_key` rows that a
//! source row gives.

use cellgov_facts_archive::{Address, Tag};
use cellgov_lv2_archive::{TableSpec, NONE};

use crate::error::RefDbError;

/// The top bit of an LV2 kernel effective address.
///
/// A `ref_key` address clears it, so a kernel address compares with the
/// real address that the hypercall census writes.
pub use cellgov_ps3_abi::format::core_os::LV2_KERNEL_LINK_BASE as KERNEL_BASE;

/// What a `ref_key` row names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum KeyKind {
    /// An address or an address range in a firmware image.
    Address,
    /// An LV1 hypercall number.
    Hypercall,
    /// An LV2 syscall number.
    Syscall,
    /// A firmware version.
    Fw,
    /// A fact tag, such as `hcall:allocate_memory`.
    Tag,
}

impl KeyKind {
    /// Every kind, in the order of the `kind` check.
    pub const ALL: &[KeyKind] = &[
        KeyKind::Address,
        KeyKind::Hypercall,
        KeyKind::Syscall,
        KeyKind::Fw,
        KeyKind::Tag,
    ];

    /// The `kind` cell of the row.
    pub fn label(self) -> &'static str {
        match self {
            KeyKind::Address => "address",
            KeyKind::Hypercall => "hcall",
            KeyKind::Syscall => "syscall",
            KeyKind::Fw => "fw",
            KeyKind::Tag => "tag",
        }
    }
}

/// How a key cell reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Form {
    /// One decimal number.
    Number,
    /// Decimal numbers joined by `,`.
    Numbers,
    /// One `0x` address.
    Address,
    /// Repository evidence can give a section name instead of a console address.
    Section,
    /// Decimal addresses joined by `,`.
    Addresses,
    /// A fact address: one `0x` address or a `0x<lo>-0x<hi>` range.
    FactAddress,
    /// One word, kept as text.
    Word,
    /// Words joined by `,`, kept as text.
    Words,
    /// The cell after a tag prefix, such as `hcall:`.
    Tag(&'static str),
}

/// One key column of a source table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct KeyColumn {
    /// The table.
    pub table: &'static str,
    /// The column.
    pub column: &'static str,
    /// What the key names.
    pub kind: KeyKind,
    /// How the cell reads.
    pub form: Form,
}

const fn key(table: &'static str, column: &'static str, kind: KeyKind, form: Form) -> KeyColumn {
    KeyColumn {
        table,
        column,
        kind,
        form,
    }
}

/// Every key column, sorted by table and column.
///
/// The `fact_tag` table is not here: [`fact_tag_keys`] gives its keys to
/// the fact that each row tags.
pub(crate) const KEY_COLUMNS: &[KeyColumn] = &[
    key("arm", "ordinals", KeyKind::Syscall, Form::Numbers),
    key("behavior", "ordinal", KeyKind::Syscall, Form::Number),
    key("behavior", "same_as", KeyKind::Syscall, Form::Number),
    key("caller", "ordinal", KeyKind::Syscall, Form::Number),
    key("caller", "sites", KeyKind::Address, Form::Addresses),
    key(
        "caller_unresolved",
        "sites",
        KeyKind::Address,
        Form::Addresses,
    ),
    key("census", "fw", KeyKind::Fw, Form::Word),
    key("census", "ordinal", KeyKind::Syscall, Form::Number),
    key("census", "target", KeyKind::Address, Form::Address),
    key("conflicts", "ordinal", KeyKind::Syscall, Form::Number),
    key("fact", "address", KeyKind::Address, Form::FactAddress),
    key("fact", "fw", KeyKind::Fw, Form::Word),
    key("firmware", "fw", KeyKind::Fw, Form::Word),
    key("gate", "ordinal", KeyKind::Syscall, Form::Number),
    key("hypercall", "fw", KeyKind::Fw, Form::Words),
    key("hypercall", "name", KeyKind::Tag, Form::Tag("hcall:")),
    key("hypercall", "number", KeyKind::Hypercall, Form::Number),
    key("hypercall_site", "number", KeyKind::Hypercall, Form::Number),
    key("hypercall_site", "sites", KeyKind::Address, Form::Addresses),
    key(
        "hypercall_unresolved",
        "sites",
        KeyKind::Address,
        Form::Addresses,
    ),
    key("kernel", "table_base", KeyKind::Address, Form::Address),
    key("name", "fw_from", KeyKind::Fw, Form::Word),
    key("name", "fw_to", KeyKind::Fw, Form::Word),
    key("name", "ordinal", KeyKind::Syscall, Form::Number),
    key("presence", "absent_versions", KeyKind::Fw, Form::Words),
    key("presence", "implemented_versions", KeyKind::Fw, Form::Words),
    key("presence", "ordinal", KeyKind::Syscall, Form::Number),
    key("presence", "ordinal", KeyKind::Tag, Form::Tag("syscall:")),
    key("presence", "stub_versions", KeyKind::Fw, Form::Words),
    key("priority", "ordinal", KeyKind::Syscall, Form::Number),
    key("pup", "fw", KeyKind::Fw, Form::Word),
    key("reach", "ordinal", KeyKind::Syscall, Form::Number),
    key("repository", "fw", KeyKind::Fw, Form::Words),
    key("repository", "section", KeyKind::Address, Form::Section),
    key("repository_read", "lr", KeyKind::Address, Form::Address),
    key("repository_read", "pc", KeyKind::Address, Form::Address),
    key("route", "ordinal", KeyKind::Syscall, Form::Number),
    key("stub", "descriptor", KeyKind::Address, Form::Address),
    key("stub", "target", KeyKind::Address, Form::Address),
    key("subentry", "ordinal", KeyKind::Syscall, Form::Number),
    key("subentry", "target", KeyKind::Address, Form::Address),
    key(
        "subentry_attribution",
        "ordinal",
        KeyKind::Syscall,
        Form::Number,
    ),
    key("tag", "tag", KeyKind::Tag, Form::Word),
    key("transitions", "from_fw", KeyKind::Fw, Form::Word),
    key("transitions", "ordinal", KeyKind::Syscall, Form::Number),
    key("transitions", "to_fw", KeyKind::Fw, Form::Word),
];

/// One `ref_key` row, less its source and table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Key {
    /// The row's key cells, joined by `|`.
    pub row_key: String,
    /// What the key names.
    pub kind: KeyKind,
    /// The key as the source writes it.
    pub value: String,
    /// The number, or the first address; `None` for a word.
    pub lo: Option<i64>,
    /// The number, or the last address; `None` for a word.
    pub hi: Option<i64>,
}

/// The key cells of `row`, joined by `|`.
pub(crate) fn row_key(spec: &TableSpec, row: &[String]) -> String {
    let cells: Vec<&str> = spec
        .key_indexes()
        .into_iter()
        .map(|i| row[i].as_str())
        .collect();
    cells.join("|")
}

/// The `ref_key` number of an address: the top bit cleared.
fn address_key(address: u64) -> i64 {
    // The cleared top bit makes the value fit an i64.
    (address & !KERNEL_BASE) as i64
}

fn hex_address(cell: &str) -> Option<u64> {
    u64::from_str_radix(cell.strip_prefix("0x")?, 16).ok()
}

/// The `ref_key` rows of one row of `spec`, in [`KEY_COLUMNS`] order.
///
/// # Errors
///
/// [`RefDbError::BadKey`] if a key cell does not read as its form.
pub(crate) fn row_keys(spec: &'static TableSpec, row: &[String]) -> Result<Vec<Key>, RefDbError> {
    let mut keys = Vec::new();
    let mut row_key_text: Option<String> = None;
    for column in KEY_COLUMNS.iter().filter(|c| c.table == spec.name) {
        let Some(index) = spec.columns.iter().position(|c| c.name == column.column) else {
            continue;
        };
        let cell = row[index].as_str();
        if cell == NONE && spec.columns[index].nullable {
            continue;
        }
        let row_key = row_key_text
            .get_or_insert_with(|| self::row_key(spec, row))
            .clone();
        let bad = |expected| RefDbError::BadKey {
            table: spec.name,
            row_key: row_key.clone(),
            column: column.column,
            value: cell.to_string(),
            expected,
        };
        let one = |value: &str, lo: Option<i64>, hi: Option<i64>| Key {
            row_key: row_key.clone(),
            kind: column.kind,
            value: value.to_string(),
            lo,
            hi,
        };
        match column.form {
            Form::Number => {
                let n: i64 = cell.parse().map_err(|_| bad("a decimal number"))?;
                keys.push(one(cell, Some(n), Some(n)));
            }
            Form::Numbers => {
                for part in cell.split(',') {
                    let n: i64 = part.parse().map_err(|_| bad("decimal numbers"))?;
                    keys.push(one(part, Some(n), Some(n)));
                }
            }
            Form::Section if !cell.starts_with("0x") => continue,
            Form::Section | Form::Address => {
                let a = address_key(hex_address(cell).ok_or_else(|| bad("a 0x address"))?);
                keys.push(one(cell, Some(a), Some(a)));
            }
            Form::Addresses => {
                for part in cell.split(',') {
                    let a: u64 = part.parse().map_err(|_| bad("decimal addresses"))?;
                    let a = address_key(a);
                    keys.push(one(part, Some(a), Some(a)));
                }
            }
            Form::FactAddress => {
                let (lo, hi) = match Address::parse(cell) {
                    Some(Address::At(a)) => (a, a),
                    Some(Address::Range { lo, hi }) => (lo, hi),
                    None => return Err(bad("a 0x address or 0x range")),
                };
                // Clearing the kernel bit must preserve the entire interval.
                if (lo ^ hi) & KERNEL_BASE != 0 {
                    return Err(bad("a range with the same top bit at both ends"));
                }
                keys.push(one(cell, Some(address_key(lo)), Some(address_key(hi))));
            }
            Form::Word => keys.push(one(cell, None, None)),
            Form::Words => {
                for part in cell.split(',') {
                    keys.push(one(part, None, None));
                }
            }
            Form::Tag(prefix) => keys.push(one(&format!("{prefix}{cell}"), None, None)),
        }
    }
    Ok(keys)
}

/// Checks a tag and looks up the number of the call it names, if any.
///
/// # Errors
///
/// - [`RefDbError::UnknownHypercall`] if a fact names an unknown hypercall.
/// - [`RefDbError::BadKey`] for any other invalid tag.
pub(crate) fn resolve_tag(
    fact_id: Option<&str>,
    tag_text: &str,
    tag_number: impl Fn(&str) -> Option<i64>,
) -> Result<Option<(KeyKind, i64)>, RefDbError> {
    let bad = |expected| RefDbError::BadKey {
        table: if fact_id.is_some() { "fact_tag" } else { "tag" },
        row_key: fact_id.map_or_else(|| tag_text.to_string(), |id| format!("{id}|{tag_text}")),
        column: "tag",
        value: tag_text.to_string(),
        expected,
    };
    let tag = Tag::parse(tag_text).ok_or_else(|| bad("a tag"))?;
    let kind = match tag.kind {
        "hcall" => KeyKind::Hypercall,
        "syscall" => KeyKind::Syscall,
        _ => return Ok(None),
    };
    let number = tag_number(tag_text).ok_or_else(|| match (kind, fact_id) {
        (KeyKind::Hypercall, Some(id)) => RefDbError::UnknownHypercall {
            fact_id: id.to_string(),
            tag: tag_text.to_string(),
        },
        (KeyKind::Hypercall, None) => bad("a hypercall name from hypercall.tsv"),
        _ => bad("a syscall ordinal as written in presence.tsv"),
    })?;
    Ok(Some((kind, number)))
}

/// The tag key of a fact and the number key of any call the tag names.
///
/// # Errors
///
/// Returns the tag error from [`resolve_tag`].
pub(crate) fn fact_tag_keys(
    fact_id: &str,
    tag_text: &str,
    tag_number: impl Fn(&str) -> Option<i64>,
) -> Result<Vec<Key>, RefDbError> {
    let key = |kind, value: String, number: Option<i64>| Key {
        row_key: fact_id.to_string(),
        kind,
        value,
        lo: number,
        hi: number,
    };
    let mut keys = vec![key(KeyKind::Tag, tag_text.to_string(), None)];
    if let Some((kind, number)) = resolve_tag(Some(fact_id), tag_text, tag_number)? {
        keys.push(key(kind, number.to_string(), Some(number)));
    }
    Ok(keys)
}

#[cfg(test)]
#[path = "tests/keys_tests.rs"]
mod tests;
