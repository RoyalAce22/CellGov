//! The host-path resolver that content and mounts share.

use super::*;

/// The base carries a drive, so on Windows a join that keeps the base's
/// prefix gives `C:/abs` and a path test that reads `/abs` as
/// drive-relative gives the same; only the leading-`/` rule gives `/abs`.
#[test]
fn a_leading_slash_is_absolute_on_every_platform() {
    let r = resolve_host_path(Path::new("C:\\workspace"), "/abs");
    assert_eq!(r, PathBuf::from("/abs"));
}

#[test]
fn a_path_without_a_leading_slash_joins_the_base() {
    let r = resolve_host_path(Path::new("/workspace"), "assets/sub");
    assert_eq!(r, PathBuf::from("/workspace").join("assets/sub"));
}
