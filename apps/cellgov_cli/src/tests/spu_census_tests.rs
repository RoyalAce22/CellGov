//! The path of an unread file in the JSON document of `dev spu-census`.

use super::*;

#[test]
fn an_unread_file_keeps_its_place_in_the_store_for_each_spelling_of_the_store() {
    let invented = Path::new(if cfg!(windows) {
        r"Q:\invented owner"
    } else {
        "/invented owner"
    });
    let up = Path::new("..");
    // The VFS root, the root that the path starts with, and the text that the
    // document holds for that root.
    let mut rows = vec![
        (up.to_path_buf(), up.to_path_buf(), ".."),
        (
            up.join("my store").join("dev_hdd0"),
            up.join("my store"),
            "<path>/my store",
        ),
        (
            invented
                .join("other")
                .join("..")
                .join("my store")
                .join("dev_hdd0"),
            invented.join("other").join("..").join("my store"),
            "<vfs>",
        ),
        (
            invented.join("my store").join("dev_hdd0"),
            invented.join("my store"),
            "<vfs>",
        ),
        (
            Path::new("vfs").join("dev_hdd0"),
            PathBuf::from("vfs"),
            "vfs",
        ),
    ];
    // A VFS root that ends in `..`, which is not below its own store as a
    // text. Only the Windows absolute form of it has no `..` part.
    if cfg!(windows) {
        let ends_up = invented.join("my store").join("dev_hdd0").join("..");
        rows.push((ends_up.clone(), ends_up, "<vfs>/my store"));
    }
    let tree = Path::new("game").join("TEST00000").join("EBOOT.BIN");
    for (vfs_root, root, text) in rows {
        let store = install_root_of(&vfs_root);
        let mask = Mask::of_process(&store, &[]);
        assert_eq!(
            unread_path(&mask, [&store, &vfs_root], &root.join(&tree)),
            format!("{text}/game/TEST00000/EBOOT.BIN"),
            "{}",
            vfs_root.display()
        );
    }
}
