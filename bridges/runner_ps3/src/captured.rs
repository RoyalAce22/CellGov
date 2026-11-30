//! The lv1 pages that the committed peek captures name.
//!
//! While no committed capture records the end of lv1 RAM, the runner
//! admits an lv1 peek only of a page in [`CapturedLv1Pages`]
//! ([`crate::ledger::admit_lv1`]). A committed capture read each such
//! page, and the console went on answering.
//!
//! A capture of lv1 is a directory `tests/micro/lv1_<name>/`. Each of
//! its TSV files under `peek/<profile>/` names the pages of these cells:
//! - a cell in a column whose header is `address`;
//! - a cell in a row whose `reads` cell is a number of 1 or more.
//!
//! A column such as `node_address` names no page. A cell that is not
//! `0x` hex names no page. A cell at or above the end of the 42-bit real
//! address space names no page. A file with no `reads` column or no
//! `address` column names no page.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use cellgov_observation::console_profile::MICRO_DIR;
use cellgov_ps3_abi::hw::ppu_mmu::PPE_REAL_ADDRESS_BITS;

use crate::ledger::LedgerError;
use crate::peek::PAGE;

/// The name prefix of a capture directory that reads lv1.
const LV1_CAPTURE_PREFIX: &str = "lv1_";

/// The first address of each lv1 page that a committed capture names.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CapturedLv1Pages {
    pages: BTreeSet<u64>,
}

impl CapturedLv1Pages {
    /// Read every lv1 capture TSV under `workspace_root`. A missing
    /// [`MICRO_DIR`], or a capture with no `peek` directory, names no page.
    ///
    /// # Errors
    ///
    /// [`LedgerError::Io`] for a directory or a TSV file that exists and
    /// does not read.
    pub fn load(workspace_root: &Path) -> Result<Self, LedgerError> {
        let mut pages = BTreeSet::new();
        for capture in entries(&workspace_root.join(MICRO_DIR))? {
            if is_lv1_capture(&capture) {
                read_capture_pages(&capture, &mut pages)?;
            }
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

/// The first address of the page that holds `address`.
fn page_of(address: u64) -> u64 {
    address & !(PAGE - 1)
}

/// Whether `path` is a capture directory that reads lv1.
fn is_lv1_capture(path: &Path) -> bool {
    let is_lv1 = path
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.starts_with(LV1_CAPTURE_PREFIX));
    is_lv1 && path.is_dir()
}

/// Add the pages that the TSV files of one capture's `peek` directory
/// name, whatever the profile directory.
fn read_capture_pages(capture: &Path, pages: &mut BTreeSet<u64>) -> Result<(), LedgerError> {
    for profile in entries(&capture.join("peek"))? {
        if !profile.is_dir() {
            continue;
        }
        for file in entries(&profile)? {
            if !(file.extension().is_some_and(|ext| ext == "tsv") && file.is_file()) {
                continue;
            }
            let text = std::fs::read_to_string(&file)
                .map_err(|source| LedgerError::Io { path: file, source })?;
            pages.extend(pages_of_tsv(&text));
        }
    }
    Ok(())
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
