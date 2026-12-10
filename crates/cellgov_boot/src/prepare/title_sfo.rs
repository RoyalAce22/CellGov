//! The title id the booted title's PARAM.SFO names, which
//! `_sys_process_get_paramsfo` hands back to the title.

use std::path::{Path, PathBuf};

use cellgov_install::param_sfo;
use cellgov_ps3_abi::format::param_sfo::{PARAM_SFO_FILE, TITLE_ID_KEY};
use cellgov_ps3_abi::format::title_tree::USRDIR;

use crate::manifest::GameSource;

/// The directory a title built beside its manifest keeps its PS3
/// package in, under its build directory. The microtest packaging
/// writes the PARAM.SFO the console runner installs there.
const PS3_PACKAGE_DIR: &str = "ps3";

/// Why the booted title's PARAM.SFO gave no title id.
#[derive(Debug, thiserror::Error)]
pub(super) enum TitleSfoError {
    /// The PARAM.SFO exists but could not be read.
    #[error("read {}: {source}", path.display())]
    Read {
        /// The PARAM.SFO file.
        path: PathBuf,
        /// The underlying failure.
        #[source]
        source: std::io::Error,
    },
    /// The PARAM.SFO does not parse.
    #[error("{}: {source}", path.display())]
    Parse {
        /// The PARAM.SFO file.
        path: PathBuf,
        /// The parser's refusal.
        #[source]
        source: param_sfo::SfoError,
    },
    /// The PARAM.SFO holds no `TITLE_ID` string.
    #[error("{}: no {TITLE_ID_KEY} string", path.display())]
    NoTitleId {
        /// The PARAM.SFO file.
        path: PathBuf,
    },
}

/// The PARAM.SFO of the title whose executable is `elf_path`:
///
/// - beside the `USRDIR` directory that holds the executable, as in an
///   installed game tree and in a disc's `PS3_GAME` tree;
/// - otherwise, for a title built beside its manifest, in the
///   [`PS3_PACKAGE_DIR`] child of its build directory.
///
/// The result is `None` when neither place holds a file.
pub(super) fn title_param_sfo_path(source: &GameSource, elf_path: &Path) -> Option<PathBuf> {
    let elf_dir = elf_path.parent()?;
    let candidate = if elf_dir.file_name().is_some_and(|name| name == USRDIR) {
        elf_dir.parent()?.join(PARAM_SFO_FILE)
    } else if let GameSource::ManifestRelative { dir } = source {
        dir.join(PS3_PACKAGE_DIR).join(PARAM_SFO_FILE)
    } else {
        return None;
    };
    candidate.is_file().then_some(candidate)
}

/// Whether a title from `source` has a PARAM.SFO. Only an executable
/// shipped in the firmware image has none.
pub(super) fn boots_with_param_sfo(source: &GameSource) -> bool {
    !matches!(source, GameSource::FirmwareExec { .. })
}

/// The `TITLE_ID` string of the PARAM.SFO at `path`.
///
/// # Errors
///
/// - [`TitleSfoError::Read`] when the file cannot be read.
/// - [`TitleSfoError::Parse`] when the file does not parse.
/// - [`TitleSfoError::NoTitleId`] when the table holds no `TITLE_ID`
///   string.
pub(super) fn read_title_id(path: &Path) -> Result<String, TitleSfoError> {
    let bytes = std::fs::read(path).map_err(|source| TitleSfoError::Read {
        path: path.to_path_buf(),
        source,
    })?;
    let sfo = param_sfo::parse(&bytes).map_err(|source| TitleSfoError::Parse {
        path: path.to_path_buf(),
        source,
    })?;
    sfo.get_string(TITLE_ID_KEY)
        .map(str::to_owned)
        .ok_or_else(|| TitleSfoError::NoTitleId {
            path: path.to_path_buf(),
        })
}

#[cfg(test)]
#[path = "tests/title_sfo_tests.rs"]
mod tests;
