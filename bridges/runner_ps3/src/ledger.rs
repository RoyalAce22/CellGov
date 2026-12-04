//! The crash ledger's peek ranges as a stop list.
//!
//! [`LEDGER`] records, in prose, every call and read that took the
//! reference console down. [`STOP_LIST`] beside it holds the ranges of
//! the ledger's peek rows in a form the runner reads. The runner loads
//! both before it waits for the console and refuses to use the console
//! when they disagree. The runner refuses a peek whose page overlaps a
//! listed range before the peek waits.
//!
//! [`LV1_RAM_BOUND`] records the end of lv1 RAM and the committed capture
//! that gives it. The runner refuses an lv1 peek whose page is not
//! wholly below that end. While no record exists, it admits an lv1 peek
//! only of a page that a committed lv1 capture names
//! ([`CapturedLv1Pages`]).
//!
//! A peek row of the ledger names its space as `` `peek.lv1` `` or
//! `` `peek.lv2` ``, and its range as `of 0x<first> to 0x<last>`, both
//! ends inside the range.

use std::fmt;
use std::path::{Path, PathBuf};

use crate::captured::{CapturedLv1Pages, LV1_PEEK_SPACES};
use crate::peek::{Space, PAGE};

/// The prose ledger, under the workspace root.
pub const LEDGER: &str = "tests/micro/console_crashes.md";

/// The stop list, under the workspace root.
pub const STOP_LIST: &str = "tests/micro/console_crashes.tsv";

/// The stop list's first line.
pub const HEADER: &str = "space\tfirst\tlast\tstatus";

/// The record of the end of lv1 RAM, under the workspace root.
pub const LV1_RAM_BOUND: &str = "tests/micro/lv1_ram_bound.tsv";

/// The lv1 RAM bound record's first line.
pub const LV1_RAM_BOUND_HEADER: &str = "end\tsource";

/// How sure the ledger is that a range takes the console down.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// A run that sent it crashed, with other suspects.
    Suspected,
    /// A run whose only new read was this one crashed.
    Confirmed,
    /// An operator ruling forbids every peek of it. No crash names it.
    Banned,
}

impl Status {
    fn from_name(word: &str) -> Option<Self> {
        match word {
            "suspected" => Some(Self::Suspected),
            "confirmed" => Some(Self::Confirmed),
            "banned" => Some(Self::Banned),
            _ => None,
        }
    }

    /// What the ledger says of a range with this status, in a refusal.
    fn refusal(self) -> &'static str {
        match self {
            Self::Suspected | Self::Confirmed => "lists as a range that took the console down",
            Self::Banned => "bans by an operator ruling, with no crash that names it",
        }
    }
}

impl fmt::Display for Status {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Suspected => "suspected",
            Self::Confirmed => "confirmed",
            Self::Banned => "banned",
        })
    }
}

/// One listed range: every address from `first` to `last` in `space`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StopRange {
    /// The memory.
    pub space: Space,
    /// The range's first address.
    pub first: u64,
    /// The range's last address.
    pub last: u64,
    /// The ledger's status for the row.
    pub status: Status,
}

impl fmt::Display for StopRange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} 0x{:016x} to 0x{:016x} ({})",
            self.space, self.first, self.last, self.status
        )
    }
}

/// Why the stop list did not load, or refused a peek.
#[derive(Debug, thiserror::Error)]
pub enum LedgerError {
    /// A ledger file did not read.
    #[error("read {path}: {source}")]
    Io {
        /// The file.
        path: PathBuf,
        /// The I/O error.
        #[source]
        source: std::io::Error,
    },
    /// A line of a ledger file does not parse.
    #[error("{file} line {line}: {reason}")]
    Malformed {
        /// [`LEDGER`] or [`STOP_LIST`].
        file: &'static str,
        /// The line, counted from 1.
        line: usize,
        /// What is wrong with it.
        reason: String,
    },
    /// The runner cannot walk the microtest suite that holds the lv1 captures.
    #[error("list the lv1 captures: {0}")]
    Suite(#[source] cellgov_observation::micro_suite::SuiteError),
    /// An lv1 capture TSV has no row in the record of capture spaces.
    #[error("{LV1_PEEK_SPACES} gives no space for the lv1 capture file {file}; add its row")]
    UndeclaredSpace {
        /// The file's key in the record, `<capture ID>/peek/<profile>/<file>`.
        file: String,
    },
    /// The stop list does not hold exactly the ledger's peek ranges.
    #[error("{STOP_LIST} disagrees with {LEDGER}: {reason}; make the two name the same ranges")]
    Disagree {
        /// The first difference.
        reason: String,
    },
    /// The peek's page overlaps a listed range.
    #[error(
        "refused: the {space} page 0x{first:016x} to 0x{last:016x} overlaps {listed}, which \
         {LEDGER} {}; peek outside it",
        .listed.status.refusal()
    )]
    Listed {
        /// The memory.
        space: Space,
        /// The page's first address.
        first: u64,
        /// The page's last address.
        last: u64,
        /// The listed range it overlaps.
        listed: StopRange,
    },
    /// No committed capture records the end of lv1 RAM, and no committed
    /// lv1 capture names the page.
    #[error(
        "refused: the lv1 page 0x{first:016x} to 0x{last:016x} cannot be shown to lie inside \
         lv1 RAM, because {LV1_RAM_BOUND} does not exist and no committed lv1 capture names \
         the page; record the end of lv1 RAM from a committed capture first"
    )]
    NoLv1Bound {
        /// The page's first address.
        first: u64,
        /// The page's last address.
        last: u64,
    },
    /// The lv1 page reaches the end of lv1 RAM or lies above it.
    #[error(
        "refused: the lv1 page 0x{first:016x} to 0x{last:016x} is not inside lv1 RAM, which \
         ends at 0x{end:016x} as {source_dir} records ({LV1_RAM_BOUND}); peek below the end"
    )]
    OutsideLv1Ram {
        /// The page's first address.
        first: u64,
        /// The page's last address.
        last: u64,
        /// The first address above lv1 RAM.
        end: u64,
        /// The committed capture that records `end`.
        source_dir: String,
    },
}

/// The end of lv1 RAM, as a committed capture records it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lv1RamBound {
    /// The first address above lv1 RAM.
    end: u64,
    /// The committed capture directory, under the workspace root.
    source_dir: String,
}

impl Lv1RamBound {
    /// Read [`LV1_RAM_BOUND`] under `workspace_root`. The result is
    /// `None` when the file does not exist.
    ///
    /// # Errors
    ///
    /// [`LedgerError::Io`] for a file that exists and does not read,
    /// and the errors of [`Lv1RamBound::parse`].
    pub fn load(workspace_root: &Path) -> Result<Option<Self>, LedgerError> {
        let path = workspace_root.join(LV1_RAM_BOUND);
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(source) => return Err(LedgerError::Io { path, source }),
        };
        Self::parse(&text, workspace_root).map(Some)
    }

    /// The bound that `text` records. Its source must be a directory
    /// under `workspace_root`.
    ///
    /// # Errors
    ///
    /// [`LedgerError::Malformed`] in each of these cases:
    /// - the header is not [`LV1_RAM_BOUND_HEADER`];
    /// - the file does not hold exactly one row of two fields;
    /// - the end is not `0x` hex, is 0, or is not a multiple of [`PAGE`];
    /// - the source names no directory under `workspace_root`, because
    ///   it is one of these:
    ///   - empty or absolute;
    ///   - a path that starts with a `.` part, or holds a `..` part or a `\`;
    ///   - a name with space at either end;
    ///   - not a directory.
    pub fn parse(text: &str, workspace_root: &Path) -> Result<Self, LedgerError> {
        let malformed = |line: usize, reason: String| LedgerError::Malformed {
            file: LV1_RAM_BOUND,
            line,
            reason,
        };
        let mut lines = text.lines();
        if lines.next() != Some(LV1_RAM_BOUND_HEADER) {
            return Err(malformed(
                1,
                format!("the header is not {LV1_RAM_BOUND_HEADER:?}"),
            ));
        }
        let rows: Vec<&str> = lines.collect();
        let [row] = rows[..] else {
            return Err(malformed(2, format!("{} rows, not 1", rows.len())));
        };
        let fields: Vec<&str> = row.split('\t').collect();
        let [end, source_dir] = fields[..] else {
            return Err(malformed(2, format!("{} fields, not 2", fields.len())));
        };
        // A peek page starts at a multiple of PAGE, so an end at a
        // multiple of PAGE leaves no page that straddles the end.
        let end = hex(end)
            .filter(|&end| end != 0 && end % PAGE == 0)
            .ok_or_else(|| {
                malformed(
                    2,
                    format!("end {end:?} is not nonzero 0x hex at a multiple of 0x{PAGE:x}"),
                )
            })?;
        // join() lets an absolute source replace the root and keeps `..`,
        // and Windows drops space at a name's end and reads `\` as a
        // separator; so only plain `/`-separated names stay under the root
        // on every host.
        let under_root = !source_dir.is_empty()
            && source_dir.trim() == source_dir
            && !source_dir.contains('\\')
            && Path::new(source_dir)
                .components()
                .all(|c| matches!(c, std::path::Component::Normal(_)));
        if !under_root || !workspace_root.join(source_dir).is_dir() {
            return Err(malformed(
                2,
                format!("source {source_dir:?} is not a committed capture directory"),
            ));
        }
        Ok(Self {
            end,
            source_dir: source_dir.to_string(),
        })
    }

    /// The first address above lv1 RAM.
    pub fn end(&self) -> u64 {
        self.end
    }
}

/// Admit an lv1 peek of the page from `first` to `last` in one of these
/// cases:
/// - `bound` shows that the whole page lies inside lv1 RAM;
/// - `bound` is `None`, and `captured` names the page.
///
/// # Errors
///
/// - [`LedgerError::NoLv1Bound`] when `bound` is `None` and `captured`
///   does not name the page;
/// - [`LedgerError::OutsideLv1Ram`] when `last` is at or above the end.
pub fn admit_lv1(
    bound: Option<&Lv1RamBound>,
    captured: &CapturedLv1Pages,
    first: u64,
    last: u64,
) -> Result<(), LedgerError> {
    let Some(bound) = bound else {
        if captured.names_page(first, last) {
            return Ok(());
        }
        return Err(LedgerError::NoLv1Bound { first, last });
    };
    if last >= bound.end {
        return Err(LedgerError::OutsideLv1Ram {
            first,
            last,
            end: bound.end,
            source_dir: bound.source_dir.clone(),
        });
    }
    Ok(())
}

/// The ledger's peek ranges, checked against its prose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StopList {
    ranges: Vec<StopRange>,
}

impl StopList {
    /// Read [`STOP_LIST`] and [`LEDGER`] under `workspace_root`.
    ///
    /// # Errors
    ///
    /// [`LedgerError::Io`] for a file that does not read, and the
    /// errors of [`StopList::parse`].
    pub fn load(workspace_root: &Path) -> Result<Self, LedgerError> {
        let read = |name: &str| {
            let path = workspace_root.join(name);
            std::fs::read_to_string(&path).map_err(|source| LedgerError::Io { path, source })
        };
        Self::parse(&read(STOP_LIST)?, &read(LEDGER)?)
    }

    /// The stop list `list` holds, checked against the prose `ledger`.
    ///
    /// # Errors
    ///
    /// [`LedgerError::Malformed`] for a line of either file that does
    /// not parse, and [`LedgerError::Disagree`] when the two do not name
    /// the same ranges in the same order.
    pub fn parse(list: &str, ledger: &str) -> Result<Self, LedgerError> {
        let listed = list_ranges(list)?;
        let named = ledger_ranges(ledger)?;
        if listed.len() != named.len() {
            return Err(LedgerError::Disagree {
                reason: format!(
                    "the ledger has {} peek rows and the stop list {} ranges",
                    named.len(),
                    listed.len()
                ),
            });
        }
        if let Some((index, (list_row, ledger_row))) = listed
            .iter()
            .zip(&named)
            .enumerate()
            .find(|(_, (a, b))| a != b)
        {
            return Err(LedgerError::Disagree {
                reason: format!(
                    "peek row {} is {ledger_row} in the ledger and {list_row} in the stop list",
                    index + 1
                ),
            });
        }
        Ok(Self { ranges: listed })
    }

    /// Every listed range, in the ledger's order.
    pub fn ranges(&self) -> &[StopRange] {
        &self.ranges
    }

    /// Admit a peek of the page from `first` to `last` in `space`.
    ///
    /// # Errors
    ///
    /// [`LedgerError::Listed`] naming the narrowest listed range the page
    /// overlaps. Of two ranges with the same width, it names the first in
    /// the ledger's order.
    pub fn admit(&self, space: Space, first: u64, last: u64) -> Result<(), LedgerError> {
        // The narrowest range describes the page best: a wide range such
        // as all lv1 above RAM holds narrower banned and confirmed rows.
        match self
            .ranges
            .iter()
            .filter(|r| r.space == space && first <= r.last && r.first <= last)
            .min_by_key(|r| r.last - r.first)
        {
            Some(&listed) => Err(LedgerError::Listed {
                space,
                first,
                last,
                listed,
            }),
            None => Ok(()),
        }
    }
}

/// The value of `0x<hex>`.
fn hex(text: &str) -> Option<u64> {
    let digits = text.strip_prefix("0x")?;
    u64::from_str_radix(digits, 16).ok()
}

/// The ranges of the stop list's lines after its header.
fn list_ranges(list: &str) -> Result<Vec<StopRange>, LedgerError> {
    let malformed = |line: usize, reason: String| LedgerError::Malformed {
        file: STOP_LIST,
        line,
        reason,
    };
    let mut lines = list.lines();
    if lines.next() != Some(HEADER) {
        return Err(malformed(1, format!("the header is not {HEADER:?}")));
    }
    let mut ranges = Vec::new();
    for (index, text) in lines.enumerate() {
        let line = index + 2;
        let fields: Vec<&str> = text.split('\t').collect();
        let [space, first, last, status] = fields[..] else {
            return Err(malformed(line, format!("{} fields, not 4", fields.len())));
        };
        let space = Space::from_name(space)
            .ok_or_else(|| malformed(line, format!("space {space:?} is not lv1 or lv2")))?;
        let first =
            hex(first).ok_or_else(|| malformed(line, format!("first {first:?} is not 0x hex")))?;
        let last =
            hex(last).ok_or_else(|| malformed(line, format!("last {last:?} is not 0x hex")))?;
        let status = Status::from_name(status).ok_or_else(|| {
            malformed(
                line,
                format!("status {status:?} is not suspected, confirmed or banned"),
            )
        })?;
        if first > last {
            return Err(malformed(line, "first is above last".to_string()));
        }
        ranges.push(StopRange {
            space,
            first,
            last,
            status,
        });
    }
    Ok(ranges)
}

/// The hex number after the first `marker` in `text`.
fn number_after(text: &str, marker: &str) -> Option<u64> {
    let rest = &text[text.find(marker)? + marker.len()..];
    let end = rest
        .find(|c: char| !c.is_ascii_hexdigit())
        .unwrap_or(rest.len());
    u64::from_str_radix(&rest[..end], 16).ok()
}

/// The ranges of the ledger's peek rows: the table rows whose call
/// names `` `peek.lv1` `` or `` `peek.lv2` ``.
fn ledger_ranges(ledger: &str) -> Result<Vec<StopRange>, LedgerError> {
    let mut ranges = Vec::new();
    for (index, text) in ledger.lines().enumerate() {
        let malformed = |reason: String| LedgerError::Malformed {
            file: LEDGER,
            line: index + 1,
            reason,
        };
        let Some(row) = text.strip_prefix('|') else {
            continue;
        };
        let cells: Vec<&str> = row.split('|').map(str::trim).collect();
        let (Some(call), Some(status)) = (cells.first(), cells.get(1)) else {
            continue;
        };
        let space = if call.contains("`peek.lv1`") {
            Space::Lv1
        } else if call.contains("`peek.lv2`") {
            Space::Lv2
        } else {
            continue;
        };
        let (Some(first), Some(last)) =
            (number_after(call, " of 0x"), number_after(call, " to 0x"))
        else {
            return Err(malformed(
                "a peek row names no range: write `of 0x<first> to 0x<last>`".to_string(),
            ));
        };
        let status = Status::from_name(status).ok_or_else(|| {
            malformed(format!(
                "status {status:?} is not suspected, confirmed or banned"
            ))
        })?;
        if first > last {
            return Err(malformed(
                "the range's first address is above its last".to_string(),
            ));
        }
        ranges.push(StopRange {
            space,
            first,
            last,
            status,
        });
    }
    Ok(ranges)
}

#[cfg(test)]
#[path = "tests/ledger_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/ledger_stop_row_support.rs"]
mod stop_row_support;

#[cfg(test)]
#[path = "tests/ledger_shadow_window_tests.rs"]
mod shadow_window_tests;

#[cfg(test)]
#[path = "tests/ledger_large_page_area_tests.rs"]
mod large_page_area_tests;

#[cfg(test)]
#[path = "tests/ledger_lv1_ram_bound_tests.rs"]
mod lv1_ram_bound_tests;

#[cfg(test)]
#[path = "tests/ledger_banned_page_tests.rs"]
mod banned_page_tests;

#[cfg(test)]
#[path = "tests/ledger_lv1_ram_bound_alignment_tests.rs"]
mod lv1_ram_bound_alignment_tests;

#[cfg(test)]
#[path = "tests/ledger_banned_refusal_tests.rs"]
mod banned_refusal_tests;
