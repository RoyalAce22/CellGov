//! The microtest suite's layout: where each microtest and each console
//! capture lives under the workspace root, found by ID.
//!
//! A suite entry is a directory whose leaf name is its ID. The walk
//! finds two kinds:
//!
//! - a microtest, which holds a [`MANIFEST_FILE`];
//! - a peek capture, which holds a [`PEEK_DIR`] and no manifest.
//!
//! Each directory in [`MICRO_DIR`] other than [`SUPPORT_DIR`] is a
//! subsystem directory, and each entry lies directly in one of them:
//! `tests/micro/<subsystem>/<ID>/`. The walk refuses these layouts:
//!
//! - an entry directly in [`MICRO_DIR`];
//! - an entry deeper than one subsystem directory;
//! - two entries with one ID;
//! - a directory in the place of an entry that holds a [`CAPTURE_DIR`]
//!   and is no entry, such as a captured microtest whose manifest is gone.
//!
//! The walk skips a directory in a subsystem directory that holds no
//! entry at any depth, such as the build output of a removed test. It
//! never descends into an entry or into [`SUPPORT_DIR`].
//!
//! A family is a microtest directory whose manifest holds a
//! [`FAMILY_TABLE`] header. It is no entry itself. Each row of its
//! [`CASES_FILE`] is one entry, a family case, whose ID is the family
//! directory's name, `_`, and the row's ID. All cases share the family's
//! manifest and sources, and each case has its own build directory and
//! captures.
//!
//! A console capture lives under the entry, in a directory named for its
//! console profile: `ps3/<profile>/` for a runner capture and
//! `peek/<profile>/` for a peek capture. A family case's capture is in
//! the directory named for its ID under that. The reference profile is the
//! one that [`CONSOLE_PROFILES_FILE`] names. Every path to a microtest
//! directory or to a reference capture comes from this crate.
//!
//! The crate has no workspace dependency and reads the profiles file
//! only for the reference name and the profile names.
//! `cellgov_observation::console_profile` parses the whole file. Test
//! crates of every layer depend on this crate, so a dependency it adds
//! reaches all of their builds. Their console tests find their captures
//! through it without the serialization crates.

#![cfg_attr(test, allow(clippy::unwrap_used))]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

mod frame;

pub use frame::frame_payload;

/// The microtest directory, relative to the workspace root.
pub const MICRO_DIR: &str = "tests/micro";

/// The console profiles file, under [`MICRO_DIR`].
pub const CONSOLE_PROFILES_FILE: &str = "console_profiles.toml";

/// The directory that holds a microtest's runner captures. Each
/// subdirectory carries a console profile's name.
pub const CAPTURE_DIR: &str = "ps3";

/// The file that makes a directory a microtest.
pub const MANIFEST_FILE: &str = "manifest.toml";

/// The directory that makes a directory a peek capture. Each
/// subdirectory carries a console profile's name.
pub const PEEK_DIR: &str = "peek";

/// The directory a microtest's `build.sh` writes its ELFs into. A family
/// case's ELFs go into the directory named for its ID under it.
pub const BUILD_DIR: &str = "build";

/// The case table of a table-driven probe: a header line, then one row
/// per case, each with the case's ID in its first tab-separated field.
pub const CASES_FILE: &str = "cases.tsv";

/// The manifest table header that makes a microtest directory a family.
pub const FAMILY_TABLE: &str = "[family]";

/// The directory in [`MICRO_DIR`] that holds the shared build inputs.
/// The walk never descends into it.
pub const SUPPORT_DIR: &str = "support";

/// The shared build inputs of every microtest build, in [`SUPPORT_DIR`]:
/// the build driver, the start file and the shared headers.
pub const COMMON_DIR: &str = "common";

/// The common directory, relative to a microtest directory.
pub const COMMON_FROM_TEST: &str = "../../support/common";

/// The ledger of the microtests that have no capture under the
/// reference profile, in the suite directory. Each row after the header
/// holds a name, a class, a reason and an issue, separated by tabs.
pub const GAPS_FILE: &str = "ps3_gaps.tsv";

/// What a suite entry holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum EntryKind {
    /// A test with a [`MANIFEST_FILE`].
    Microtest,
    /// Console reads under [`PEEK_DIR`], with no manifest.
    PeekCapture,
}

/// One entry the walk found: a directory, or one case of a family.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuiteEntry {
    /// The directory's leaf name, or the family case's ID.
    pub id: String,
    /// The directory. For a family case, the family's directory.
    pub dir: PathBuf,
    /// What the entry holds.
    pub kind: EntryKind,
    /// For a family case, the ID of its row in the family's
    /// [`CASES_FILE`]; `None` for any other entry.
    pub row: Option<String>,
}

impl SuiteEntry {
    /// The microtest in `dir`, with the directory's name as its ID. The
    /// directory is not read, so the caller checks that it is no family.
    ///
    /// # Errors
    ///
    /// [`SuiteError::NotUtf8`] when the directory's name is not UTF-8.
    pub fn microtest(dir: &Path) -> Result<Self, SuiteError> {
        let id = dir
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| SuiteError::NotUtf8(dir.to_path_buf()))?;
        Ok(Self {
            id: id.to_string(),
            dir: dir.to_path_buf(),
            kind: EntryKind::Microtest,
            row: None,
        })
    }

    /// The manifest. All cases of a family share the family's manifest.
    pub fn manifest_path(&self) -> PathBuf {
        self.dir.join(MANIFEST_FILE)
    }

    /// The directory the build writes the entry's ELFs into:
    /// `build/` in the entry's directory, and `build/<case ID>/` in the
    /// family's directory for a family case.
    pub fn build_dir(&self) -> PathBuf {
        self.case_dir(self.dir.join(BUILD_DIR))
    }

    /// The runner capture directory of the entry under `profile`. The
    /// directory is not read.
    pub fn capture_dir(&self, profile: &str) -> PathBuf {
        self.case_dir(self.dir.join(CAPTURE_DIR).join(profile))
    }

    /// The peek capture directory of the entry under `profile`. The
    /// directory is not read.
    pub fn peek_dir(&self, profile: &str) -> PathBuf {
        self.case_dir(self.dir.join(PEEK_DIR).join(profile))
    }

    /// `dir`, or the directory named for the case ID in it for a family
    /// case.
    fn case_dir(&self, dir: PathBuf) -> PathBuf {
        match self.row {
            Some(_) => dir.join(&self.id),
            None => dir,
        }
    }

    /// The text of the entry's case table. For a family case, it is the
    /// header line of the family's [`CASES_FILE`] and the case's own row,
    /// so it reads as a one-case table.
    ///
    /// # Errors
    ///
    /// - [`SuiteError::Io`] when the table does not read;
    /// - [`SuiteError::CaseRow`] when the family's table no longer holds
    ///   a valid row with the case's ID.
    pub fn case_table(&self) -> Result<String, SuiteError> {
        let path = self.dir.join(CASES_FILE);
        let text = read_text(&path)?;
        let Some(row) = &self.row else {
            return Ok(text);
        };
        let table = parse_case_rows(&path, &text)?;
        let line = table
            .rows
            .iter()
            .find(|(id, _)| id == row)
            .map(|(_, line)| *line)
            .ok_or_else(|| SuiteError::CaseRow {
                table: path.clone(),
                row: row.clone(),
            })?;
        Ok(format!("{}\n{line}\n", table.header))
    }
}

/// The family cases of the microtest in `dir`, in table order, or `None`
/// when its manifest declares no family.
///
/// # Errors
///
/// - [`SuiteError::Io`] when the manifest or the family's table does not
///   read;
/// - [`SuiteError::NotUtf8`] when the directory's name is not UTF-8;
/// - [`SuiteError::CaseRow`] for a row whose ID is empty or holds a
///   character other than an ASCII letter, digit or `_`;
/// - [`SuiteError::DuplicateCaseRow`] for two rows with one ID;
/// - [`SuiteError::EmptyFamily`] for a table that holds no row.
pub fn family_cases(dir: &Path) -> Result<Option<Vec<SuiteEntry>>, SuiteError> {
    if !declares_family(&read_text(&dir.join(MANIFEST_FILE))?) {
        return Ok(None);
    }
    let family = SuiteEntry::microtest(dir)?.id;
    let path = dir.join(CASES_FILE);
    let text = read_text(&path)?;
    let table = parse_case_rows(&path, &text)?;
    // A family with no row would have no entry, so its directory would
    // drop out of every walk of the suite without a refusal.
    if table.rows.is_empty() {
        return Err(SuiteError::EmptyFamily { table: path });
    }
    Ok(Some(
        table
            .rows
            .into_iter()
            .map(|(row, _)| SuiteEntry {
                id: format!("{family}_{row}"),
                dir: dir.to_path_buf(),
                kind: EntryKind::Microtest,
                row: Some(row),
            })
            .collect(),
    ))
}

/// Whether a manifest's text holds the [`FAMILY_TABLE`] header line.
fn declares_family(manifest: &str) -> bool {
    manifest
        .lines()
        .any(|line| line.split('#').next().unwrap_or_default().trim() == FAMILY_TABLE)
}

/// A case table split into its header line and its rows.
struct CaseRows<'a> {
    header: &'a str,
    /// Each row's ID and its whole line, in table order.
    rows: Vec<(String, &'a str)>,
}

/// The rows of the case table `text`, read from `path`. Blank lines are
/// skipped.
fn parse_case_rows<'a>(path: &Path, text: &'a str) -> Result<CaseRows<'a>, SuiteError> {
    let mut lines = text.lines();
    let header = lines.next().unwrap_or_default();
    let mut rows: Vec<(String, &'a str)> = Vec::new();
    for line in lines.filter(|line| !line.trim().is_empty()) {
        let id = line.split('\t').next().unwrap_or_default();
        let valid = !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
        if !valid {
            return Err(SuiteError::CaseRow {
                table: path.to_path_buf(),
                row: id.to_string(),
            });
        }
        // Two rows with one ID would share one case ID, build directory
        // and capture directory, and a lookup would take the first.
        if rows.iter().any(|(seen, _)| seen == id) {
            return Err(SuiteError::DuplicateCaseRow {
                table: path.to_path_buf(),
                row: id.to_string(),
            });
        }
        rows.push((id.to_string(), line));
    }
    Ok(CaseRows { header, rows })
}

fn read_text(path: &Path) -> Result<String, SuiteError> {
    std::fs::read_to_string(path).map_err(|source| SuiteError::Io {
        path: path.to_path_buf(),
        source,
    })
}

/// Why the suite or one of its entries was not found.
#[derive(Debug, thiserror::Error)]
pub enum SuiteError {
    /// A directory of the suite cannot be read.
    #[error("microtest suite {path}: {source}")]
    Io {
        /// The directory.
        path: PathBuf,
        /// The I/O error.
        #[source]
        source: std::io::Error,
    },
    /// No ancestor of the start directory holds the suite's profiles
    /// file.
    #[error("no ancestor of {0} holds {MICRO_DIR}/{CONSOLE_PROFILES_FILE}")]
    NoSuite(PathBuf),
    /// A directory name is not UTF-8, so it cannot be an ID.
    #[error("microtest suite: the directory {0} has a name that is not UTF-8")]
    NotUtf8(PathBuf),
    /// Two entries have one ID.
    #[error("microtest suite: the ID {id:?} names both {first} and {second}")]
    DuplicateId {
        /// The shared ID.
        id: String,
        /// The entry the walk or the lookup found first.
        first: PathBuf,
        /// The other entry.
        second: PathBuf,
    },
    /// An entry lies directly in the suite directory.
    #[error(
        "microtest suite: {0} lies directly in the suite directory; move it into the \
         directory of the subsystem it tests"
    )]
    Ungrouped(PathBuf),
    /// An entry lies deeper than one subsystem directory.
    #[error(
        "microtest suite: {0} lies below a directory of its subsystem directory; move it \
         directly into the subsystem directory"
    )]
    TooDeep(PathBuf),
    /// A directory in the place of an entry holds a [`CAPTURE_DIR`] and
    /// is no entry, so no walk reaches its captures.
    #[error(
        "microtest suite: {0} holds console captures but no {MANIFEST_FILE}; restore the \
         manifest or remove the captures"
    )]
    OrphanedCapture(PathBuf),
    /// No entry has the ID.
    #[error("microtest suite {suite}: no entry has the ID {id:?}")]
    Unknown {
        /// The ID.
        id: String,
        /// The suite directory.
        suite: PathBuf,
    },
    /// The profiles file cannot be read.
    #[error("microtest suite {path}: {source}")]
    ProfilesIo {
        /// The profiles file.
        path: PathBuf,
        /// The I/O error.
        #[source]
        source: std::io::Error,
    },
    /// The profiles file holds no top-level `reference = "<name>"` line.
    #[error("microtest suite {0}: no top-level reference = \"<profile>\" line")]
    NoReference(PathBuf),
    /// A capture path that must be a directory is something else.
    #[error("microtest suite: {0} is not a directory")]
    NotADirectory(PathBuf),
    /// A family's case table holds no valid row with this ID.
    #[error(
        "microtest suite {table}: no valid case row {row:?}; a row ID is ASCII letters, \
         digits and _"
    )]
    CaseRow {
        /// The case table.
        table: PathBuf,
        /// The row ID.
        row: String,
    },
    /// A family's case table holds two rows with this ID.
    #[error("microtest suite {table}: two case rows have the ID {row:?}")]
    DuplicateCaseRow {
        /// The case table.
        table: PathBuf,
        /// The row ID.
        row: String,
    },
    /// A family's case table holds no case row.
    #[error("microtest suite {table}: the family's case table holds no case row")]
    EmptyFamily {
        /// The case table.
        table: PathBuf,
    },
}

/// The microtest suite under one workspace root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MicroSuite {
    dir: PathBuf,
}

impl MicroSuite {
    /// The suite under `workspace_root`. Nothing is read.
    pub fn at(workspace_root: &Path) -> Self {
        Self {
            dir: workspace_root.join(MICRO_DIR),
        }
    }

    /// The suite of the nearest ancestor of `start`, `start` included,
    /// that holds `tests/micro/console_profiles.toml`.
    ///
    /// # Errors
    ///
    /// - [`SuiteError::NoSuite`] when no ancestor holds the file;
    /// - [`SuiteError::Io`] when the search needs the current directory
    ///   and cannot read it.
    pub fn find(start: &Path) -> Result<Self, SuiteError> {
        let start = std::path::absolute(start).map_err(|source| SuiteError::Io {
            path: start.to_path_buf(),
            source,
        })?;
        start
            .ancestors()
            .map(Self::at)
            .find(|suite| suite.profiles_path().is_file())
            .ok_or(SuiteError::NoSuite(start))
    }

    /// The suite directory.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The shared build inputs: [`COMMON_DIR`] in [`SUPPORT_DIR`].
    pub fn common_dir(&self) -> PathBuf {
        self.dir.join(SUPPORT_DIR).join(COMMON_DIR)
    }

    /// The console profiles file.
    pub fn profiles_path(&self) -> PathBuf {
        self.dir.join(CONSOLE_PROFILES_FILE)
    }

    fn profiles_text(&self) -> Result<String, SuiteError> {
        let path = self.profiles_path();
        std::fs::read_to_string(&path).map_err(|source| SuiteError::ProfilesIo { path, source })
    }

    /// The name of the reference profile: the value of the profiles
    /// file's top-level `reference` key.
    ///
    /// # Errors
    ///
    /// - [`SuiteError::ProfilesIo`] when the file cannot be read;
    /// - [`SuiteError::NoReference`] when it holds no such key.
    pub fn reference_profile(&self) -> Result<String, SuiteError> {
        reference_of(&self.profiles_text()?)
            .ok_or_else(|| SuiteError::NoReference(self.profiles_path()))
    }

    /// The name of every profile, from each `[profile.<name>]` table
    /// header, in file order.
    ///
    /// # Errors
    ///
    /// [`SuiteError::ProfilesIo`] when the file cannot be read.
    pub fn profile_names(&self) -> Result<Vec<String>, SuiteError> {
        Ok(profile_names_of(&self.profiles_text()?))
    }

    /// Every entry, sorted by ID.
    ///
    /// # Errors
    ///
    /// - [`SuiteError::Io`] for a directory that does not read;
    /// - [`SuiteError::NotUtf8`] for an entry whose name is not UTF-8;
    /// - [`SuiteError::Ungrouped`] for an entry directly in the suite
    ///   directory;
    /// - [`SuiteError::TooDeep`] for an entry below a directory of a
    ///   subsystem directory;
    /// - [`SuiteError::OrphanedCapture`] for a subsystem directory, or a
    ///   directory in one, that holds a [`CAPTURE_DIR`] and is no entry;
    /// - [`SuiteError::DuplicateId`] for two entries with one ID.
    pub fn entries(&self) -> Result<Vec<SuiteEntry>, SuiteError> {
        let mut found = BTreeMap::new();
        for (_, subsystem) in child_dirs(&self.dir, true)? {
            if entry_kind(&subsystem).is_some() {
                return Err(SuiteError::Ungrouped(subsystem));
            }
            refuse_orphaned_capture(&subsystem)?;
            walk_subsystem(&subsystem, &mut found)?;
        }
        Ok(found.into_values().collect())
    }

    /// Every microtest, sorted by ID.
    ///
    /// # Errors
    ///
    /// See [`MicroSuite::entries`].
    pub fn microtests(&self) -> Result<Vec<SuiteEntry>, SuiteError> {
        let mut entries = self.entries()?;
        entries.retain(|entry| entry.kind == EntryKind::Microtest);
        Ok(entries)
    }

    /// The entry `id`.
    ///
    /// The lookup checks `<subsystem>/<id>` in each subsystem directory
    /// and does not list the subsystem directories. It reads the case
    /// table of a family only when `id` starts with the family's name and
    /// `_`. It checks every subsystem directory, so it finds a second
    /// entry with the ID. It does not look below a directory in a
    /// subsystem directory; only [`MicroSuite::entries`] refuses an entry
    /// there.
    ///
    /// # Errors
    ///
    /// - [`SuiteError::Ungrouped`] when the entry `id` lies directly in
    ///   the suite directory;
    /// - [`SuiteError::DuplicateId`] when two entries have the ID, in
    ///   one subsystem directory or in two;
    /// - [`SuiteError::Unknown`] when no entry has the ID, or the ID is
    ///   empty, hidden or holds a path separator;
    /// - [`SuiteError::Io`] for a directory, manifest or case table that
    ///   does not read;
    /// - [`SuiteError::NotUtf8`] for a directory whose name is not UTF-8;
    /// - [`SuiteError::CaseRow`] for a family row the lookup reads that
    ///   has no valid ID;
    /// - [`SuiteError::DuplicateCaseRow`] for a family table the lookup
    ///   reads that holds two rows with one ID.
    pub fn entry(&self, id: &str) -> Result<SuiteEntry, SuiteError> {
        // An ID is one leaf name the walk can list: a path, an empty or a
        // hidden name would reach a directory that entries() never holds.
        let leaf = !id.is_empty() && !id.starts_with('.') && !id.contains(['/', '\\']);
        let found = if leaf {
            find_entry(&self.dir, id)?
        } else {
            None
        };
        found.ok_or_else(|| SuiteError::Unknown {
            id: id.to_string(),
            suite: self.dir.clone(),
        })
    }

    /// The directory of the entry `id`. For a family case, it is the
    /// family's directory, which holds the shared manifest and sources.
    ///
    /// # Errors
    ///
    /// See [`MicroSuite::entry`].
    pub fn test_dir(&self, id: &str) -> Result<PathBuf, SuiteError> {
        Ok(self.entry(id)?.dir)
    }

    /// The build output directory of the microtest `id`; see
    /// [`SuiteEntry::build_dir`].
    ///
    /// # Errors
    ///
    /// See [`MicroSuite::entry`].
    pub fn build_dir(&self, id: &str) -> Result<PathBuf, SuiteError> {
        Ok(self.entry(id)?.build_dir())
    }

    /// The text of the case table of the microtest `id`; see
    /// [`SuiteEntry::case_table`].
    ///
    /// # Errors
    ///
    /// See [`MicroSuite::entry`] and [`SuiteEntry::case_table`].
    pub fn case_table(&self, id: &str) -> Result<String, SuiteError> {
        self.entry(id)?.case_table()
    }

    /// The runner capture of `id` under the reference profile, or `None`
    /// when that directory is absent.
    ///
    /// # Errors
    ///
    /// - See [`MicroSuite::test_dir`] and [`MicroSuite::reference_profile`].
    /// - [`SuiteError::NotADirectory`] when the capture path is a file.
    /// - [`SuiteError::Io`] when the capture path does not read.
    pub fn reference_capture_dir(&self, id: &str) -> Result<Option<PathBuf>, SuiteError> {
        self.reference_dir(id, CAPTURE_DIR)
    }

    /// The file `file` of the runner capture of `id` under the reference
    /// profile, or `None` when that capture directory is absent. The
    /// file itself is not checked.
    ///
    /// # Errors
    ///
    /// See [`MicroSuite::reference_capture_dir`].
    pub fn reference_capture(&self, id: &str, file: &str) -> Result<Option<PathBuf>, SuiteError> {
        Ok(self.reference_capture_dir(id)?.map(|dir| dir.join(file)))
    }

    /// The peek capture of `id` under the reference profile, or `None`
    /// when that directory is absent.
    ///
    /// # Errors
    ///
    /// See [`MicroSuite::reference_capture_dir`].
    pub fn reference_peek_dir(&self, id: &str) -> Result<Option<PathBuf>, SuiteError> {
        self.reference_dir(id, PEEK_DIR)
    }

    /// The file `file` of the peek capture of `id` under the reference
    /// profile, or `None` when that capture directory is absent. The
    /// file itself is not checked.
    ///
    /// # Errors
    ///
    /// See [`MicroSuite::reference_peek_dir`].
    pub fn reference_peek(&self, id: &str, file: &str) -> Result<Option<PathBuf>, SuiteError> {
        Ok(self.reference_peek_dir(id)?.map(|dir| dir.join(file)))
    }

    /// The class that the [`GAPS_FILE`] row of `id` gives, or `None` when
    /// no row names `id`.
    ///
    /// # Errors
    ///
    /// [`SuiteError::Io`] when the ledger does not read.
    pub fn gap_class(&self, id: &str) -> Result<Option<String>, SuiteError> {
        let path = self.dir.join(GAPS_FILE);
        let text = std::fs::read_to_string(&path).map_err(|source| SuiteError::Io {
            path: path.clone(),
            source,
        })?;
        Ok(text.lines().skip(1).find_map(|row| {
            let mut fields = row.split('\t');
            (fields.next() == Some(id)).then(|| fields.next().unwrap_or_default().to_string())
        }))
    }

    /// The capture directory of `id` under the reference profile, when
    /// each directory on the way to it is present.
    fn reference_dir(&self, id: &str, kind: &str) -> Result<Option<PathBuf>, SuiteError> {
        let entry = self.entry(id)?;
        let profile = self.reference_profile()?;
        let mut steps = vec![profile];
        steps.extend(entry.row.as_ref().map(|_| entry.id.clone()));
        let Some(mut dir) = present_dir(entry.dir.join(kind))? else {
            return Ok(None);
        };
        for step in steps {
            let Some(next) = present_dir(dir.join(step))? else {
                return Ok(None);
            };
            dir = next;
        }
        Ok(Some(dir))
    }
}

/// `Some(dir)` when `dir` is a directory, `None` when it is absent. A
/// file in its place and a failed read are errors.
fn present_dir(dir: PathBuf) -> Result<Option<PathBuf>, SuiteError> {
    match std::fs::metadata(&dir) {
        Ok(meta) if meta.is_dir() => Ok(Some(dir)),
        Ok(_) => Err(SuiteError::NotADirectory(dir)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(SuiteError::Io { path: dir, source }),
    }
}

/// The value of the top-level `reference = "<name>"` key of a profiles
/// file, or `None` when no line before the first table header sets it.
fn reference_of(text: &str) -> Option<String> {
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or_default().trim();
        if line.starts_with('[') {
            return None;
        }
        let Some(value) = line
            .strip_prefix("reference")
            .and_then(|rest| rest.trim_start().strip_prefix('='))
        else {
            continue;
        };
        let name = value.trim().strip_prefix('"')?.strip_suffix('"')?;
        return (!name.is_empty()).then(|| name.to_string());
    }
    None
}

/// The `<name>` of each `[profile.<name>]` table header, in file order.
fn profile_names_of(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| {
            let line = line.split('#').next().unwrap_or_default().trim();
            line.strip_prefix("[profile.")?.strip_suffix(']')
        })
        .map(str::to_string)
        .collect()
}

/// What `path` holds when it is a suite entry, or `None`.
fn entry_kind(path: &Path) -> Option<EntryKind> {
    if path.join(MANIFEST_FILE).is_file() {
        Some(EntryKind::Microtest)
    } else if path.join(PEEK_DIR).is_dir() {
        Some(EntryKind::PeekCapture)
    } else {
        None
    }
}

/// Each directory directly in `dir` the walk may enter, with its name.
/// The walk skips hidden directories and, at the top, [`SUPPORT_DIR`].
/// A `dir` that does not read, the suite included, is an error.
///
/// The list is in name order, so the walk, the lookup and the paths an
/// error names do not depend on the order in which the host file system
/// lists a directory.
fn child_dirs(dir: &Path, top: bool) -> Result<Vec<(String, PathBuf)>, SuiteError> {
    let io = |source| SuiteError::Io {
        path: dir.to_path_buf(),
        source,
    };
    let listing = std::fs::read_dir(dir).map_err(io)?;
    let mut dirs = Vec::new();
    for item in listing {
        let item = item.map_err(io)?;
        if !item.file_type().map_err(io)?.is_dir() {
            continue;
        }
        let path = item.path();
        let Some(name) = item.file_name().to_str().map(str::to_string) else {
            return Err(SuiteError::NotUtf8(path));
        };
        if name.starts_with('.') || (top && name == SUPPORT_DIR) {
            continue;
        }
        dirs.push((name, path));
    }
    dirs.sort();
    Ok(dirs)
}

/// The entries `path` holds: itself when it is an entry that is no
/// family, its cases when it is a family, and `None` when it is no
/// entry.
fn entries_in(path: &Path, name: &str) -> Result<Option<Vec<SuiteEntry>>, SuiteError> {
    let Some(kind) = entry_kind(path) else {
        return Ok(None);
    };
    if kind == EntryKind::Microtest {
        if let Some(cases) = family_cases(path)? {
            return Ok(Some(cases));
        }
    }
    Ok(Some(vec![SuiteEntry {
        id: name.to_string(),
        dir: path.to_path_buf(),
        kind,
        row: None,
    }]))
}

/// Add every entry in the subsystem directory `dir` to `found`.
fn walk_subsystem(dir: &Path, found: &mut BTreeMap<String, SuiteEntry>) -> Result<(), SuiteError> {
    for (name, path) in child_dirs(dir, false)? {
        let Some(entries) = entries_in(&path, &name)? else {
            refuse_orphaned_capture(&path)?;
            if let Some(nested) = first_entry_below(&path)? {
                return Err(SuiteError::TooDeep(nested));
            }
            continue;
        };
        for entry in entries {
            if let Some(first) = found.get(&entry.id) {
                return Err(SuiteError::DuplicateId {
                    id: entry.id,
                    first: first.dir.clone(),
                    second: entry.dir,
                });
            }
            found.insert(entry.id.clone(), entry);
        }
    }
    Ok(())
}

/// Refuse `dir`, a directory that is no entry, when it holds a
/// [`CAPTURE_DIR`]. Such a directory is a microtest that lost its
/// manifest, so the walk would skip its captures without a refusal.
fn refuse_orphaned_capture(dir: &Path) -> Result<(), SuiteError> {
    if dir.join(CAPTURE_DIR).is_dir() {
        return Err(SuiteError::OrphanedCapture(dir.to_path_buf()));
    }
    Ok(())
}

/// The case `id` of the microtest `path` named `name`, when `id` names
/// one. The function reads the table of a family only when the family's
/// name and `_` start `id`.
fn family_case(path: &Path, name: &str, id: &str) -> Result<Option<SuiteEntry>, SuiteError> {
    let prefixed = id
        .strip_prefix(name)
        .is_some_and(|rest| rest.starts_with('_'));
    if !prefixed {
        return Ok(None);
    }
    Ok(family_cases(path)?.and_then(|cases| cases.into_iter().find(|case| case.id == id)))
}

/// The first entry found in or below a directory of `dir`, or `None`.
fn first_entry_below(dir: &Path) -> Result<Option<PathBuf>, SuiteError> {
    for (_, path) in child_dirs(dir, false)? {
        if entry_kind(&path).is_some() {
            return Ok(Some(path));
        }
        if let Some(found) = first_entry_below(&path)? {
            return Ok(Some(found));
        }
    }
    Ok(None)
}

/// The one entry `id` in the subsystem directories of the suite `suite`,
/// or `None`. A second entry with the ID is a [`SuiteError::DuplicateId`].
fn find_entry(suite: &Path, id: &str) -> Result<Option<SuiteEntry>, SuiteError> {
    // entries() refuses an entry in the suite directory itself, so the
    // lookup names that layout too instead of reporting no such ID.
    let flat = suite.join(id);
    if id != SUPPORT_DIR && entry_kind(&flat).is_some() {
        return Err(SuiteError::Ungrouped(flat));
    }
    let mut found: Option<SuiteEntry> = None;
    for (_, subsystem) in child_dirs(suite, true)? {
        for entry in entries_in_subsystem(&subsystem, id)? {
            if let Some(first) = found {
                return Err(SuiteError::DuplicateId {
                    id: entry.id,
                    first: first.dir,
                    second: entry.dir,
                });
            }
            found = Some(entry);
        }
    }
    Ok(found)
}

/// Each entry `id` in the subsystem directory `subsystem`, in the order
/// of the walk:
///
/// - each case `id` of a family whose name and `_` start `id`;
/// - the directory `id` when it is an entry that is no family.
fn entries_in_subsystem(subsystem: &Path, id: &str) -> Result<Vec<SuiteEntry>, SuiteError> {
    let mut found = Vec::new();
    // A case ID is `<family>_<row>`, so each `_` names one candidate
    // family. Trying them saves a listing of each subsystem directory.
    for (end, _) in id.match_indices('_') {
        let name = &id[..end];
        let path = subsystem.join(name);
        // Only a microtest can be a family; a peek capture has no
        // manifest to read.
        if name.is_empty() || entry_kind(&path) != Some(EntryKind::Microtest) {
            continue;
        }
        found.extend(family_case(&path, name, id)?);
    }
    let direct = entries_in(&subsystem.join(id), id)?.unwrap_or_default();
    found.extend(direct.into_iter().filter(|entry| entry.id == id));
    Ok(found)
}

/// The suite that holds the calling crate, found from its
/// `CARGO_MANIFEST_DIR`. It is for tests.
///
/// # Panics
///
/// Panics when no ancestor holds the suite.
#[macro_export]
macro_rules! micro_suite {
    () => {
        $crate::MicroSuite::find(::std::path::Path::new(env!("CARGO_MANIFEST_DIR")))
            .unwrap_or_else(|e| panic!("{e}"))
    };
}

/// [`MicroSuite::reference_capture`] in the suite of [`micro_suite!`]:
/// `Some(path)` to the file of the reference capture, or `None` when the
/// microtest has no capture under the reference profile. It is for
/// tests.
///
/// # Panics
///
/// Panics on an unknown ID, an ID that two entries share, or a suite
/// that does not read.
#[macro_export]
macro_rules! reference_capture {
    ($id:expr, $file:expr) => {
        $crate::micro_suite!()
            .reference_capture($id, $file)
            .unwrap_or_else(|e| panic!("{e}"))
    };
}

/// [`reference_capture!`] for a microtest that must have a capture: the
/// path to the file of its reference capture. It is for tests.
///
/// # Panics
///
/// Panics in these cases:
///
/// - [`reference_capture!`] panics;
/// - the microtest has no capture under the reference profile.
#[macro_export]
macro_rules! required_capture {
    ($id:expr, $file:expr) => {{
        let id: &str = &$id;
        $crate::reference_capture!(id, $file)
            .unwrap_or_else(|| panic!("{id}: no capture under the reference profile"))
    }};
}

/// The [`GAPS_FILE`] class of the microtest `id`, for a microtest that
/// the ledger names as one the console cannot capture. It is for tests.
///
/// # Panics
///
/// Panics in these cases:
///
/// - the ID is unknown, two entries share it, or the suite does not read;
/// - the microtest has a capture under the reference profile;
/// - no [`GAPS_FILE`] row names the microtest.
#[macro_export]
macro_rules! capture_gap {
    ($id:expr) => {{
        let id: &str = &$id;
        let suite = $crate::micro_suite!();
        let captured = suite
            .reference_capture_dir(id)
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(
            captured.is_none(),
            "{id}: {} names a gap, but the reference profile holds a capture",
            $crate::GAPS_FILE
        );
        suite
            .gap_class(id)
            .unwrap_or_else(|e| panic!("{e}"))
            .unwrap_or_else(|| {
                panic!(
                    "{id}: no capture under the reference profile and no row in {}",
                    $crate::GAPS_FILE
                )
            })
    }};
}

/// [`MicroSuite::reference_peek`] in the suite of [`micro_suite!`]:
/// `Some(path)` to the file of the reference peek capture, or `None`
/// when the entry has no peek capture under the reference profile. It is
/// for tests.
///
/// # Panics
///
/// Panics on an unknown ID, an ID that two entries share, or a suite
/// that does not read.
#[macro_export]
macro_rules! reference_peek {
    ($id:expr, $file:expr) => {
        $crate::micro_suite!()
            .reference_peek($id, $file)
            .unwrap_or_else(|e| panic!("{e}"))
    };
}

/// [`reference_peek!`] for an entry that must have a peek capture: the
/// path to the file of its reference peek capture. It is for tests.
///
/// # Panics
///
/// Panics in these cases:
///
/// - [`reference_peek!`] panics;
/// - the entry has no peek capture under the reference profile.
#[macro_export]
macro_rules! required_peek {
    ($id:expr, $file:expr) => {{
        let id: &str = &$id;
        $crate::reference_peek!(id, $file)
            .unwrap_or_else(|| panic!("{id}: no peek capture under the reference profile"))
    }};
}

/// [`MicroSuite::reference_capture_dir`] in the suite of
/// [`micro_suite!`]. It is for tests.
///
/// # Panics
///
/// Panics on an unknown ID, an ID that two entries share, or a suite
/// that does not read.
#[macro_export]
macro_rules! reference_capture_dir {
    ($id:expr) => {
        $crate::micro_suite!()
            .reference_capture_dir($id)
            .unwrap_or_else(|e| panic!("{e}"))
    };
}

/// [`MicroSuite::reference_peek_dir`] in the suite of [`micro_suite!`].
/// It is for tests.
///
/// # Panics
///
/// Panics on an unknown ID, an ID that two entries share, or a suite
/// that does not read.
#[macro_export]
macro_rules! reference_peek_dir {
    ($id:expr) => {
        $crate::micro_suite!()
            .reference_peek_dir($id)
            .unwrap_or_else(|e| panic!("{e}"))
    };
}

/// [`reference_peek_dir!`] for an entry that must have a peek capture:
/// the directory of its reference peek capture. It is for tests.
///
/// # Panics
///
/// Panics in these cases:
///
/// - [`reference_peek_dir!`] panics;
/// - the entry has no peek capture under the reference profile.
#[macro_export]
macro_rules! required_peek_dir {
    ($id:expr) => {{
        let id: &str = &$id;
        $crate::reference_peek_dir!(id)
            .unwrap_or_else(|| panic!("{id}: no peek capture under the reference profile"))
    }};
}

/// [`MicroSuite::test_dir`] in the suite of [`micro_suite!`]. It is for
/// tests.
///
/// # Panics
///
/// Panics on an unknown ID or an ID that two entries share.
#[macro_export]
macro_rules! microtest_dir {
    ($id:expr) => {
        $crate::micro_suite!()
            .test_dir($id)
            .unwrap_or_else(|e| panic!("{e}"))
    };
}

/// [`MicroSuite::build_dir`] in the suite of [`micro_suite!`]. It is for
/// tests.
///
/// # Panics
///
/// Panics on an unknown ID or an ID that two entries share.
#[macro_export]
macro_rules! microtest_build_dir {
    ($id:expr) => {
        $crate::micro_suite!()
            .build_dir($id)
            .unwrap_or_else(|e| panic!("{e}"))
    };
}

#[cfg(test)]
#[path = "tests/micro_suite_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/family_tests.rs"]
mod family_tests;

#[cfg(test)]
#[path = "tests/layout_tests.rs"]
mod layout_tests;

#[cfg(test)]
#[path = "tests/orphan_tests.rs"]
mod orphan_tests;

#[cfg(test)]
#[path = "tests/lookup_tests.rs"]
mod lookup_tests;

#[cfg(test)]
#[path = "tests/frame_tests.rs"]
mod frame_tests;

#[cfg(test)]
#[path = "tests/gap_tests.rs"]
mod gap_tests;
