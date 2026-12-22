//! The host-path resolver that content and mounts share.

use super::*;

#[test]
fn a_leading_slash_is_absolute_on_every_platform() {
    // On Windows, a drive-qualified base distinguishes the expected `/abs` from `C:/abs`.
    let r = resolve_host_path(Path::new("C:\\workspace"), "/abs");
    assert_eq!(r, PathBuf::from("/abs"));
}

#[test]
fn a_path_without_a_leading_slash_joins_the_base() {
    let r = resolve_host_path(Path::new("/workspace"), "assets/sub");
    assert_eq!(r, PathBuf::from("/workspace").join("assets/sub"));
}
