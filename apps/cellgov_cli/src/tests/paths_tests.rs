use std::path::Path;

use super::*;

fn key(fw: &str, game_ver: Option<&str>) -> CellKey {
    CellKey {
        fw: fw.to_string(),
        game_ver: game_ver.map(str::to_string),
    }
}

#[test]
fn a_root_without_a_registry_or_a_fixture_tree_names_the_absent_directory() {
    let root = cellgov_testkit::scratch::scratch_labeled("checkout_root");
    let registry = root.join(DEFAULT_TITLE_REGISTRY_DIR);
    assert_eq!(absent_checkout_dir(&root), Some(registry.clone()));
    std::fs::create_dir_all(&registry).expect("create the registry");
    assert_eq!(absent_checkout_dir(&root), Some(fixtures_dir(&root)));
    std::fs::create_dir_all(fixtures_dir(&root)).expect("create the fixture tree");
    assert_eq!(absent_checkout_dir(&root), None);

    // A build with an embedded root does not read the current directory.
    for (trimmed, remedy, other) in [
        (false, "build it in one", "run it in"),
        (true, "run it in the root", "build it in"),
    ] {
        let notice = absent_checkout_notice(&registry, trimmed);
        assert!(notice.contains(&registry.display().to_string()), "{notice}");
        assert!(notice.contains(remedy), "trimmed {trimmed}: {notice}");
        assert!(!notice.contains(other), "trimmed {trimmed}: {notice}");
    }
}

#[test]
fn a_workspace_roots_anchor_sits_in_its_fixture_tree_beside_the_cells_history() {
    let cell = key("4.93", Some("base"));
    let anchor = boot_anchor_path(Path::new("/w"), "NPUA80001", &cell);
    let rendered = anchor.to_string_lossy().replace('\\', "/");
    assert!(
        rendered
            .ends_with("tests/fixtures/NPUA80001/cellgov/anchors/fw-4.93/base/boot_summary.json"),
        "{rendered}"
    );
    let history = history_path(Path::new("/w"), "NPUA80001", &cell);
    assert_ne!(anchor, history);
    assert_eq!(anchor.parent(), history.parent());
}
