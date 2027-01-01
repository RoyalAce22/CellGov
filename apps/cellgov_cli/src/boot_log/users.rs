//! Reads the names of the console's users, which a shared copy hides.

use std::io;
use std::path::Path;

use cellgov_log::ShareError;
use cellgov_ps3_abi::format::hdd0::HOME_DIR;

/// The file with the name of a user, in the directory of that user.
const USER_NAME_FILE: &str = "localusername";

/// `result` with the path that the host refused.
fn at<T>(path: &Path, result: io::Result<T>) -> Result<T, ShareError> {
    result.map_err(|source| ShareError::Read {
        path: path.to_path_buf(),
        source,
    })
}

/// The names of the users in the home directories below `vfs_root`. The guest
/// can print them.
pub(super) fn console_users(vfs_root: &Path) -> Result<Vec<String>, ShareError> {
    let home = vfs_root.join(HOME_DIR);
    let users = match std::fs::read_dir(&home) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        users => at(&home, users)?,
    };
    let mut names = Vec::new();
    for user in users {
        let file = at(&home, user)?.path().join(USER_NAME_FILE);
        match std::fs::read(&file) {
            // An entry can be a plain file, or the directory of a user with no
            // name.
            Err(error)
                if [io::ErrorKind::NotFound, io::ErrorKind::NotADirectory]
                    .contains(&error.kind()) => {}
            name => {
                let name = at(&file, name)?;
                let name = String::from_utf8_lossy(&name);
                names.push(name.trim_matches(char::is_control).to_string());
            }
        }
    }
    Ok(names)
}

#[cfg(test)]
#[path = "tests/users_tests.rs"]
mod tests;
