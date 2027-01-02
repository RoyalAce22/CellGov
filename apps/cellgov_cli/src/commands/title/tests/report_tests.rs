//! The reports of `title list` and `title show`.

use super::list::render_title_list;
use super::orphan::NO_MANIFEST;
use super::show::render_title_detail;
use crate::cli::store::read::model::{
    AnchorDoc, BaseDoc, TitleDoc, TitleListDoc, UpdateDoc, NO_VERSION_KEY, STORE_FORMAT_VERSION,
};

/// Synthetic identity for records built without installed content.
const TITLE_ID: &str = "TEST00000";

fn title(short_name: Option<&str>, base: Option<BaseDoc>, updates: Vec<UpdateDoc>) -> TitleDoc {
    TitleDoc {
        title_id: TITLE_ID.to_string(),
        short_name: short_name.map(str::to_string),
        display_name: short_name.map(str::to_string),
        ships_in_firmware: false,
        base,
        updates,
        anchors: Vec::new(),
    }
}

fn base(version: &str) -> BaseDoc {
    BaseDoc {
        version: version.to_string(),
        version_key: None,
        param_sfo_error: None,
        dir: format!("dev_hdd0/game/{TITLE_ID}"),
        tree: "game".to_string(),
        distribution: "psn-hdd".to_string(),
        source_sha256: "ab".repeat(32),
        system_ver: None,
        shipped_firmware: None,
        record: Some(format!(
            ".cellgov/installs/titles/{TITLE_ID}/base.install.toml"
        )),
    }
}

fn update(version: &str) -> UpdateDoc {
    UpdateDoc {
        version: version.to_string(),
        version_key: None,
        param_sfo_error: None,
        dir: format!("titles/{TITLE_ID}/updates/{version}/game"),
        source_sha256: "cd".repeat(32),
        min_system_ver: None,
        system_ver: None,
        record: Some(format!(
            ".cellgov/installs/titles/{TITLE_ID}/update-{version}.install.toml"
        )),
    }
}

fn title_doc(titles: Vec<TitleDoc>) -> TitleListDoc {
    TitleListDoc {
        format_version: STORE_FORMAT_VERSION,
        store: "vfs".to_string(),
        store_moved: false,
        titles,
    }
}

#[test]
fn an_empty_store_says_so_rather_than_printing_a_bare_header() {
    let rendered = render_title_list(&title_doc(Vec::new()));
    assert!(
        rendered.contains("no title installed under vfs"),
        "{rendered}"
    );
    assert!(!rendered.contains("TITLE ID"), "{rendered}");
}

#[test]
fn a_listed_title_names_its_base_and_every_update() {
    let rendered = render_title_list(&title_doc(vec![title(
        Some("synthetic"),
        Some(base("01.00")),
        vec![update("02.10"), update("02.51")],
    )]));
    assert!(rendered.contains(TITLE_ID), "{rendered}");
    assert!(rendered.contains("synthetic"), "{rendered}");
    assert!(rendered.contains("01.00"), "{rendered}");
    assert!(rendered.contains("02.10, 02.51"), "{rendered}");
}

#[test]
fn a_base_whose_table_named_no_version_is_labelled_rather_than_blank() {
    let rendered = render_title_list(&title_doc(vec![title(
        Some("synthetic"),
        Some(base("")),
        Vec::new(),
    )]));
    assert!(rendered.contains(NO_VERSION_KEY), "{rendered}");

    let rendered = render_title_detail(&title(Some("synthetic"), Some(base("")), Vec::new()));
    assert!(
        rendered.contains(&format!("base       {NO_VERSION_KEY} (psn-hdd, game tree)")),
        "{rendered}"
    );
}

#[test]
fn a_base_with_a_version_prints_it_and_not_the_no_version_label() {
    let rendered = render_title_detail(&title(Some("synthetic"), Some(base("01.00")), Vec::new()));
    assert!(
        rendered.contains("base       01.00 (psn-hdd, game tree)"),
        "{rendered}"
    );
    assert!(!rendered.contains(NO_VERSION_KEY), "{rendered}");
}

#[test]
fn a_declared_system_version_is_printed_per_entry_and_omitted_when_absent() {
    let silent = render_title_detail(&title(
        Some("synthetic"),
        Some(base("01.00")),
        vec![update("02.51")],
    ));
    assert!(!silent.contains("needs fw"), "{silent}");

    let mut declaring_base = base("01.00");
    declaring_base.system_ver = Some("01.5000".to_string());
    let mut declaring_update = update("02.51");
    declaring_update.system_ver = Some("03.5500".to_string());
    declaring_update.min_system_ver = Some("03.5000".to_string());
    let rendered = render_title_detail(&title(
        Some("synthetic"),
        Some(declaring_base),
        vec![declaring_update],
    ));
    assert!(rendered.contains("  needs fw   01.5000\n"), "{rendered}");
    assert!(rendered.contains("    needs fw 03.5500\n"), "{rendered}");
    assert!(
        rendered.contains("    min fw   03.5000\n"),
        "the metadata's claim stays its own line: {rendered}"
    );
}

#[test]
fn a_title_no_manifest_declares_is_flagged_as_an_orphan() {
    let rendered = render_title_list(&title_doc(vec![title(
        None,
        Some(base("01.00")),
        Vec::new(),
    )]));
    assert!(rendered.contains(NO_MANIFEST), "{rendered}");
    assert!(
        rendered.contains(&format!(
            "{TITLE_ID}: orphan -- no {}/*.toml declares this title",
            crate::cli::title::DEFAULT_TITLE_REGISTRY_DIR
        )),
        "{rendered}"
    );
}

#[test]
fn updates_with_no_base_are_flagged_as_an_orphan() {
    let rendered = render_title_list(&title_doc(vec![title(
        Some("synthetic"),
        None,
        vec![update("02.51")],
    )]));
    assert!(
        rendered.contains("orphan") && rendered.contains("no base to patch"),
        "{rendered}"
    );
}

#[test]
fn a_declared_title_with_a_base_is_flagged_neither_way() {
    let rendered = render_title_list(&title_doc(vec![title(
        Some("synthetic"),
        Some(base("01.00")),
        vec![update("02.51")],
    )]));
    assert!(!rendered.contains("orphan"), "{rendered}");
}

#[test]
fn a_title_detail_names_each_cell_and_whether_it_has_an_anchor() {
    let mut doc = title(Some("synthetic"), Some(base("01.00")), Vec::new());
    doc.anchors = vec![
        AnchorDoc {
            fw: "4.91".to_string(),
            game_ver: Some("base".to_string()),
            expect: "frontier".to_string(),
            reference: true,
            recorded: true,
            installed: true,
        },
        AnchorDoc {
            fw: "3.55".to_string(),
            game_ver: Some("base".to_string()),
            expect: "probe".to_string(),
            reference: false,
            recorded: false,
            installed: false,
        },
    ];
    let rendered = render_title_detail(&doc);
    assert!(rendered.contains("fw 4.91 x base"), "{rendered}");
    assert!(rendered.contains("recorded, reference"), "{rendered}");
    assert!(rendered.contains("fw 3.55 x base"), "{rendered}");
    assert!(
        rendered.contains("no anchor") && rendered.contains("not installed here"),
        "{rendered}"
    );
}
