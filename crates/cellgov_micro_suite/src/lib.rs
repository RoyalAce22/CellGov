//! The microtest suite's layout: where each microtest and each console
//! capture lives under the workspace root, found by ID.
//!
//! A suite entry is a directory under [`MICRO_DIR`] whose leaf name is
//! its ID. The walk finds two kinds:
//!
//! - a microtest, which holds a [`MANIFEST_FILE`];
//! - a peek capture, which holds a [`PEEK_DIR`] and no manifest.
//!
//! The walk descends into any other directory, so an entry is found at
//! any depth. It never descends into an entry or into
//! [`SUPPORT_DIRS`]. Two entries with one ID are an error.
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
//! directory or to a reference capture comes from this crate, so a
//! change of layout or of reference profile edits one file.
//!
//! The crate has no workspace dependency and reads the profiles file
//! only for the reference name and the profile names.
//! `cellgov_observation::console_profile` parses the whole file. Test
//! crates of every layer depend on this crate, so a dependency it adds
//! reaches all of their builds.

#![cfg_attr(test, allow(clippy::unwrap_used))]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The microtest directory, relative to the workspace root.
pub const MICRO_DIR: &str = "tests/micro";

/// The console profiles file, under [`MICRO_DIR`].
pub const CONSOLE_PROFILES_FILE: &str = "console_profiles.toml";

/// The directory that holds a microtest's runner captures. Each of its
/// subdirectories is named for a console profile.
pub const CAPTURE_DIR: &str = "ps3";

/// The file that makes a directory a microtest.
pub const MANIFEST_FILE: &str = "manifest.toml";

/// The directory that makes a directory a peek capture. Each of its
/// subdirectories is named for a console profile.
pub const PEEK_DIR: &str = "peek";

/// The directory a microtest's `build.sh` writes its ELFs into. A family
/// case's ELFs go into the directory named for its ID under it.
pub const BUILD_DIR: &str = "build";

/// The case table of a table-driven probe: a header line, then one row
/// per case, each with the case's ID in its first tab-separated field.
pub const CASES_FILE: &str = "cases.tsv";

/// The manifest table header that makes a microtest directory a family.
pub const FAMILY_TABLE: &str = "[family]";

/// The directories under [`MICRO_DIR`] that hold shared build inputs.
/// The walk never descends into them.
pub const SUPPORT_DIRS: &[&str] = &["common", "toolchain", "support"];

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
        /// The entry the walk found first.
        first: PathBuf,
        /// The other entry.
        second: PathBuf,
    },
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
    /// [`SuiteError::NoSuite`] when no ancestor holds the file, and
    /// [`SuiteError::Io`] when the current directory is needed and
    /// cannot be read.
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
    /// - [`SuiteError::DuplicateId`] for two entries with one ID.
    pub fn entries(&self) -> Result<Vec<SuiteEntry>, SuiteError> {
        let mut found = BTreeMap::new();
        walk(&self.dir, true, &mut found)?;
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
    /// The lookup checks `<dir>/<id>` in each directory it descends into
    /// before it lists that directory, so it reads only the grouping
    /// directories above a found entry. It reads the case table of a
    /// family only when `id` starts with the family's name and `_`. It
    /// returns the first entry it finds and does not look for a second
    /// one with the ID; [`MicroSuite::entries`] refuses two.
    ///
    /// # Errors
    ///
    /// - [`SuiteError::Unknown`] when no entry has the ID, or the ID is
    ///   empty, hidden or holds a path separator;
    /// - [`SuiteError::Io`] for a directory, manifest or case table that
    ///   does not read;
    /// - [`SuiteError::NotUtf8`] for a directory whose name is not UTF-8;
    /// - [`SuiteError::CaseRow`] for a family row the lookup reads that
    ///   has no valid ID, and [`SuiteError::DuplicateCaseRow`] for a
    ///   family table it reads that holds two rows with one ID.
    pub fn entry(&self, id: &str) -> Result<SuiteEntry, SuiteError> {
        // An ID is one leaf name the walk can list: a path, an empty or a
        // hidden name would reach a directory that entries() never holds.
        let leaf = !id.is_empty() && !id.starts_with('.') && !id.contains(['/', '\\']);
        let found = if leaf {
            find_entry(&self.dir, id, true)?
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
    /// See [`MicroSuite::test_dir`] and [`MicroSuite::reference_profile`].
    /// [`SuiteError::NotADirectory`] when the capture path is a file, and
    /// [`SuiteError::Io`] when it does not read.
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
/// The walk skips hidden directories and, at the top, [`SUPPORT_DIRS`].
/// A `dir` that does not read, the suite included, is an error.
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
        if name.starts_with('.') || (top && SUPPORT_DIRS.contains(&name.as_str())) {
            continue;
        }
        dirs.push((name, path));
    }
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

/// Add every entry under `dir` to `found`.
fn walk(dir: &Path, top: bool, found: &mut BTreeMap<String, SuiteEntry>) -> Result<(), SuiteError> {
    for (name, path) in child_dirs(dir, top)? {
        let Some(entries) = entries_in(&path, &name)? else {
            walk(&path, false, found)?;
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

/// The case `id` of the microtest `path` named `name`, when `id` names
/// one: only a family whose name and `_` start `id` is read.
fn family_case(path: &Path, name: &str, id: &str) -> Result<Option<SuiteEntry>, SuiteError> {
    let prefixed = id
        .strip_prefix(name)
        .is_some_and(|rest| rest.starts_with('_'));
    if !prefixed {
        return Ok(None);
    }
    Ok(family_cases(path)?.and_then(|cases| cases.into_iter().find(|case| case.id == id)))
}

/// The first entry `id` under `dir`: `<dir>/<id>` when it is an entry
/// that is no family, else the first found in or under a directory in
/// `dir`.
fn find_entry(dir: &Path, id: &str, top: bool) -> Result<Option<SuiteEntry>, SuiteError> {
    let direct = dir.join(id);
    if !(top && SUPPORT_DIRS.contains(&id)) {
        if let Some(entries) = entries_in(&direct, id)? {
            if let Some(entry) = entries.into_iter().find(|entry| entry.id == id) {
                return Ok(Some(entry));
            }
        }
    }
    // A case ID is `<family>_<row>`, so each `_` names one candidate
    // family here. Trying them first saves a walk of the whole suite.
    for (end, _) in id.match_indices('_') {
        let name = &id[..end];
        let path = dir.join(name);
        if name.starts_with('.') || (top && SUPPORT_DIRS.contains(&name)) || !path.is_dir() {
            continue;
        }
        if entry_kind(&path).is_some() {
            if let Some(case) = family_case(&path, name, id)? {
                return Ok(Some(case));
            }
        }
    }
    for (name, path) in child_dirs(dir, top)? {
        if entry_kind(&path).is_some() {
            if let Some(case) = family_case(&path, &name, id)? {
                return Ok(Some(case));
            }
            continue;
        }
        if let Some(found) = find_entry(&path, id, false)? {
            return Ok(Some(found));
        }
    }
    Ok(None)
}

/// The suite that holds the calling crate, found from its
/// `CARGO_MANIFEST_DIR`. It panics when no ancestor holds the suite, so
/// it is for tests.
#[macro_export]
macro_rules! micro_suite {
    () => {
        $crate::MicroSuite::find(::std::path::Path::new(env!("CARGO_MANIFEST_DIR")))
            .unwrap_or_else(|e| panic!("{e}"))
    };
}

/// [`MicroSuite::reference_capture`] in the suite of [`micro_suite!`]:
/// `Some(path)` to the file of the reference capture, or `None` when the
/// microtest has no capture under the reference profile. It panics on
/// an unknown ID or a suite that does not read, so it is for tests.
#[macro_export]
macro_rules! reference_capture {
    ($id:expr, $file:expr) => {
        $crate::micro_suite!()
            .reference_capture($id, $file)
            .unwrap_or_else(|e| panic!("{e}"))
    };
}

/// [`MicroSuite::reference_peek`] in the suite of [`micro_suite!`]:
/// `Some(path)` to the file of the reference peek capture, or `None`
/// when the entry has no peek capture under the reference profile. It
/// panics on an unknown ID or a suite that does not read, so it is for
/// tests.
#[macro_export]
macro_rules! reference_peek {
    ($id:expr, $file:expr) => {
        $crate::micro_suite!()
            .reference_peek($id, $file)
            .unwrap_or_else(|e| panic!("{e}"))
    };
}

/// [`MicroSuite::reference_capture_dir`] in the suite of
/// [`micro_suite!`]. It panics on an unknown ID or a suite that does
/// not read, so it is for tests.
#[macro_export]
macro_rules! reference_capture_dir {
    ($id:expr) => {
        $crate::micro_suite!()
            .reference_capture_dir($id)
            .unwrap_or_else(|e| panic!("{e}"))
    };
}

/// [`MicroSuite::reference_peek_dir`] in the suite of [`micro_suite!`].
/// It panics on an unknown ID or a suite that does not read, so it is
/// for tests.
#[macro_export]
macro_rules! reference_peek_dir {
    ($id:expr) => {
        $crate::micro_suite!()
            .reference_peek_dir($id)
            .unwrap_or_else(|e| panic!("{e}"))
    };
}

/// [`MicroSuite::test_dir`] in the suite of [`micro_suite!`]. It panics
/// on an unknown ID, so it is for tests.
#[macro_export]
macro_rules! microtest_dir {
    ($id:expr) => {
        $crate::micro_suite!()
            .test_dir($id)
            .unwrap_or_else(|e| panic!("{e}"))
    };
}

/// [`MicroSuite::build_dir`] in the suite of [`micro_suite!`]. It panics
/// on an unknown ID, so it is for tests.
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
