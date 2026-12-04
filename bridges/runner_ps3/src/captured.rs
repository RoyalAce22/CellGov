//! The lv1 pages that the committed peek captures name.
//!
//! While no committed capture records the end of lv1 RAM, the runner
//! admits an lv1 peek only of a page in [`CapturedLv1Pages`]
//! ([`crate::ledger::admit_lv1`]). A committed capture read each such
//! page, and the console went on answering.
//!
//! A capture of lv1 is a peek capture whose ID starts `lv1_`, in any
//! subsystem directory of the suite, such as `tests/micro/lv1/`. A TSV file
//! under `peek/<profile>/` can hold `peek.lv2` reads, so
//! [`LV1_PEEK_SPACES`] gives the memory of each file. Each file that the
//! record declares `lv1` names the pages of these cells:
//! - a cell in a column whose header is `address`;
//! - a cell in a row whose `reads` cell is a number of 1 or more.
//!
//! A column such as `node_address` names no page. A cell that is not
//! `0x` hex names no page. A cell at or above the end of the 42-bit real
//! address space names no page. A file with no `reads` column or no
//! `address` column names no page.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use cellgov_observation::micro_suite::{EntryKind, MicroSuite, SuiteError};
use cellgov_ps3_abi::hw::ppu_mmu::PPE_REAL_ADDRESS_BITS;

use crate::ledger::LedgerError;
use crate::peek::{Space, PAGE};

/// The name prefix of a capture directory that reads lv1.
const LV1_CAPTURE_PREFIX: &str = "lv1_";

/// The record of the memory each lv1 capture TSV read, under the
/// workspace root.
pub const LV1_PEEK_SPACES: &str = "tests/micro/lv1_peek_spaces.tsv";

/// The first line of [`LV1_PEEK_SPACES`]. A row holds a capture TSV's
/// key, `<capture ID>/peek/<profile>/<file>`, and `lv1` or `lv2`.
pub const LV1_PEEK_SPACES_HEADER: &str = "file\tspace";

/// The first address of each lv1 page that a committed capture names.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CapturedLv1Pages {
    pages: BTreeSet<u64>,
}

impl CapturedLv1Pages {
    /// Read every lv1 capture TSV under `workspace_root` that
    /// [`LV1_PEEK_SPACES`] declares `lv1`. A missing suite directory, or a
    /// capture with no `peek` directory, names no page.
    ///
    /// # Errors
    ///
    /// - [`LedgerError::Io`] for a directory or a file that exists and
    ///   does not read;
    /// - [`LedgerError::Suite`] for a suite whose layout the walk refuses;
    /// - [`LedgerError::Malformed`] for a line of [`LV1_PEEK_SPACES`]
    ///   that does not parse, or a row that names no lv1 capture TSV;
    /// - [`LedgerError::UndeclaredSpace`] for an lv1 capture TSV that
    ///   [`LV1_PEEK_SPACES`] gives no row, or whose path is not UTF-8.
    pub fn load(workspace_root: &Path) -> Result<Self, LedgerError> {
        // The record lies in the suite directory. List the suite first: when
        // it is a file, Linux refuses the record read with NotADirectory and
        // Windows with NotFound, and only this order names the suite on both.
        let captures = lv1_captures(workspace_root)?;
        let spaces = load_spaces(workspace_root)?;
        let mut found = BTreeSet::new();
        let mut pages = BTreeSet::new();
        for capture in captures {
            for (file, path) in capture_tsvs(&capture)? {
                let Some(declared) = spaces.get(&file) else {
                    return Err(LedgerError::UndeclaredSpace { file });
                };
                if declared.space == Space::Lv1 {
                    let text = std::fs::read_to_string(&path)
                        .map_err(|source| LedgerError::Io { path, source })?;
                    pages.extend(pages_of_tsv(&text));
                }
                found.insert(file);
            }
        }
        if let Some((file, declared)) = spaces.iter().find(|(file, _)| !found.contains(*file)) {
            return Err(LedgerError::Malformed {
                file: LV1_PEEK_SPACES,
                line: declared.line,
                reason: format!("{file} is not a TSV under an lv1 capture's peek directory"),
            });
        }
        Ok(Self { pages })
    }

    /// The set that names exactly the pages that hold `addresses`.
    #[cfg(test)]
    pub(crate) fn from_addresses(addresses: impl IntoIterator<Item = u64>) -> Self {
        Self {
            pages: addresses.into_iter().map(page_of).collect(),
        }
    }

    /// Whether the range from `first` to `last` lies in one page, and a
    /// committed capture names that page.
    pub fn names_page(&self, first: u64, last: u64) -> bool {
        first <= last && page_of(first) == page_of(last) && self.pages.contains(&page_of(first))
    }
}

/// One row of [`LV1_PEEK_SPACES`].
struct Declared {
    /// The row's line, counted from 1.
    line: usize,
    space: Space,
}

/// The rows of [`LV1_PEEK_SPACES`] by file. A missing file holds none.
fn load_spaces(workspace_root: &Path) -> Result<BTreeMap<String, Declared>, LedgerError> {
    let path = workspace_root.join(LV1_PEEK_SPACES);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(BTreeMap::new()),
        Err(source) => return Err(LedgerError::Io { path, source }),
    };
    let malformed = |line: usize, reason: String| LedgerError::Malformed {
        file: LV1_PEEK_SPACES,
        line,
        reason,
    };
    let mut lines = text.lines();
    let header = lines.next().unwrap_or_default();
    if header != LV1_PEEK_SPACES_HEADER {
        return Err(malformed(
            1,
            format!("header {header:?} is not {LV1_PEEK_SPACES_HEADER:?}"),
        ));
    }
    let mut spaces = BTreeMap::new();
    for (index, row) in lines.enumerate() {
        let line = index + 2;
        let Some((file, word)) = row
            .split_once('\t')
            .filter(|(_, word)| !word.contains('\t'))
        else {
            return Err(malformed(line, format!("{row:?} is not two fields")));
        };
        let space = Space::from_name(word)
            .ok_or_else(|| malformed(line, format!("space {word:?} is not lv1 or lv2")))?;
        if spaces
            .insert(file.to_owned(), Declared { line, space })
            .is_some()
        {
            return Err(malformed(line, format!("{file} has an earlier row")));
        }
    }
    Ok(spaces)
}

/// The first address of the page that holds `address`.
fn page_of(address: u64) -> u64 {
    address & !(PAGE - 1)
}

/// The directory of each peek capture of lv1 in the suite under
/// `workspace_root`. A missing suite directory holds none.
fn lv1_captures(workspace_root: &Path) -> Result<Vec<PathBuf>, LedgerError> {
    let suite = MicroSuite::at(workspace_root);
    let entries = match suite.entries() {
        Ok(entries) => entries,
        Err(SuiteError::Io { path, source })
            if source.kind() == std::io::ErrorKind::NotFound && path == suite.dir() =>
        {
            return Ok(Vec::new());
        }
        Err(SuiteError::Io { path, source }) => return Err(LedgerError::Io { path, source }),
        Err(other) => return Err(LedgerError::Suite(other)),
    };
    Ok(entries
        .into_iter()
        .filter(|entry| {
            entry.kind == EntryKind::PeekCapture && entry.id.starts_with(LV1_CAPTURE_PREFIX)
        })
        .map(|entry| entry.dir)
        .collect())
}

/// The TSV files of one capture's `peek` directory, whatever the profile
/// directory. Each comes with its [`LV1_PEEK_SPACES`] path.
fn capture_tsvs(capture: &Path) -> Result<Vec<(String, PathBuf)>, LedgerError> {
    let mut files = Vec::new();
    for profile in entries(&capture.join("peek"))? {
        if !profile.is_dir() {
            continue;
        }
        for file in entries(&profile)? {
            if !(file.extension().is_some_and(|ext| ext == "tsv") && file.is_file()) {
                continue;
            }
            let names = [capture, profile.as_path(), file.as_path()]
                .map(|path| path.file_name().unwrap_or_default());
            let [capture_name, profile_name, file_name] = names.map(|name| name.to_string_lossy());
            let key = format!("{capture_name}/peek/{profile_name}/{file_name}");
            // The record is UTF-8 text, so it can give no row to a name
            // that is not UTF-8. Its lossy key can stand for several such
            // files, and one row would then give each of them its space.
            if names.iter().any(|name| name.to_str().is_none()) {
                return Err(LedgerError::UndeclaredSpace { file: key });
            }
            files.push((key, file));
        }
    }
    Ok(files)
}

/// The paths in `dir`, sorted. A `dir` that does not exist holds none.
fn entries(dir: &Path) -> Result<Vec<PathBuf>, LedgerError> {
    let io = |source| LedgerError::Io {
        path: dir.to_path_buf(),
        source,
    };
    let read = match std::fs::read_dir(dir) {
        Ok(read) => read,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(source) => return Err(io(source)),
    };
    let mut paths = read
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<Result<Vec<_>, _>>()
        .map_err(io)?;
    paths.sort();
    Ok(paths)
}

/// The pages that the address cells of one capture TSV name.
fn pages_of_tsv(text: &str) -> BTreeSet<u64> {
    let mut lines = text.lines();
    let header: Vec<&str> = lines.next().unwrap_or_default().split('\t').collect();
    let address_columns: Vec<usize> = header
        .iter()
        .enumerate()
        .filter(|(_, name)| **name == "address")
        .map(|(index, _)| index)
        .collect();
    // [CBE-Handbook p:79 s:4.2.1] The PPE implements a 42-bit real address.
    // [CBE-Handbook p:98 s:4.2.8] Real mode drops the effective address bits
    // above it, so a higher address would alias a page no capture read.
    let real_end = 1u64 << PPE_REAL_ADDRESS_BITS;
    let Some(reads_column) = header.iter().position(|name| *name == "reads") else {
        return BTreeSet::new();
    };
    let mut pages = BTreeSet::new();
    for line in lines {
        let cells: Vec<&str> = line.split('\t').collect();
        let read = cells
            .get(reads_column)
            .and_then(|reads| reads.parse::<u32>().ok())
            .is_some_and(|reads| reads >= 1);
        if !read {
            continue;
        }
        let addresses = address_columns
            .iter()
            .filter_map(|&column| cells.get(column))
            .filter_map(|cell| cell.strip_prefix("0x"))
            .filter_map(|digits| u64::from_str_radix(digits, 16).ok())
            .filter(|&address| address < real_end);
        pages.extend(addresses.map(page_of));
    }
    pages
}

#[cfg(test)]
#[path = "tests/captured_lv1_pages_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/captured_lv1_spaces_tests.rs"]
mod spaces_tests;

#[cfg(test)]
#[path = "tests/captured_lv1_suite_tests.rs"]
mod suite_tests;
