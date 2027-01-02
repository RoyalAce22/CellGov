//! Loads a directory of observations, for `diff compare` and `explore micro`.

use cellgov_compare::Observation;

use crate::cli::exit::CommandError;

/// Load every `.json` observation in a directory, sorted by name.
///
/// # Errors
///
/// Returns an error if the directory or one of its observations does not load.
pub(crate) fn load_observations_from_dir(dir: &str) -> Result<Vec<Observation>, CommandError> {
    Ok(load_observations_with_paths(dir)?
        .into_iter()
        .map(|(_, obs)| obs)
        .collect())
}

/// [`load_observations_from_dir`] with the file each observation was
/// read from, so a report can name the file.
pub(crate) fn load_observations_with_paths(
    dir: &str,
) -> Result<Vec<(std::path::PathBuf, Observation)>, CommandError> {
    cellgov_compare::baseline::load_dir(std::path::Path::new(dir))
        .map_err(|error| CommandError::failed(error.to_string()))
}
