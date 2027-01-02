//! `log share` and the PS3 VFS root.

use super::*;

/// The error of `log share` with an empty `--vfs-root`, which does not resolve.
fn error_under_an_empty_root(log_dir: Option<&str>) -> String {
    let args = ShareArgs {
        run: None,
        output: PathBuf::from("unwritten.tar.gz"),
        log_dir: log_dir.map(PathBuf::from),
    };
    let globals = Globals {
        vfs_root: Some(PathBuf::new()),
        ..Globals::default()
    };
    run(&args, &globals).unwrap_err().to_string()
}

#[test]
fn a_named_log_directory_needs_no_vfs_root() {
    let error = error_under_an_empty_root(Some("no-such-log-directory"));
    assert!(error.contains("no-such-log-directory"), "{error}");
    let error = error_under_an_empty_root(None);
    assert!(error.contains("--vfs-root is empty"), "{error}");
}
