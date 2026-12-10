use std::path::{Path, PathBuf};

use cellgov_testkit::param_sfo::build_param_sfo;
use cellgov_testkit::scratch::scratch;

use super::{boots_with_param_sfo, read_title_id, title_param_sfo_path, TitleSfoError};
use crate::manifest::GameSource;

fn write(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().expect("a parent")).expect("create dirs");
    std::fs::write(path, bytes).expect("write file");
}

fn title_sfo(title_id: &str) -> Vec<u8> {
    build_param_sfo(&[("TITLE_ID", title_id)])
}

#[test]
fn title_param_sfo_path_finds_each_tree_layout() {
    let root = scratch();
    let game = root.join("game").join("CGOV00002");
    write(&game.join("PARAM.SFO"), &title_sfo("CGOV00002"));
    let disc = root.join("dev_bdvd").join("CGOV00003").join("PS3_GAME");
    write(&disc.join("PARAM.SFO"), &title_sfo("CGOV00003"));
    let build = root.join("build");
    write(
        &build.join("ps3").join("PARAM.SFO"),
        &title_sfo("CGOV00001"),
    );
    let bare = root.join("bare");
    let manifest_relative = GameSource::ManifestRelative { dir: build.clone() };
    let firmware_exec = GameSource::FirmwareExec { dir: bare.clone() };
    // (source, executable, expected PARAM.SFO)
    let cases: [(&GameSource, PathBuf, Option<PathBuf>); 5] = [
        (
            &GameSource::Hdd,
            game.join("USRDIR").join("EBOOT.BIN"),
            Some(game.join("PARAM.SFO")),
        ),
        (
            &GameSource::Disc,
            disc.join("USRDIR").join("EBOOT.BIN"),
            Some(disc.join("PARAM.SFO")),
        ),
        (
            &manifest_relative,
            build.join("t.elf"),
            Some(build.join("ps3").join("PARAM.SFO")),
        ),
        (&firmware_exec, bare.join("vsh.self"), None),
        (
            &GameSource::Hdd,
            bare.join("USRDIR").join("EBOOT.BIN"),
            None,
        ),
    ];
    for (source, elf, expected) in cases {
        assert_eq!(
            title_param_sfo_path(source, &elf),
            expected,
            "{}",
            elf.display()
        );
    }
}

#[test]
fn only_a_firmware_executable_boots_without_a_param_sfo() {
    let dir = PathBuf::from("dir");
    // (source, whether a missing PARAM.SFO warns)
    let cases = [
        (GameSource::Disc, true),
        (GameSource::FirmwareExec { dir: dir.clone() }, false),
        (GameSource::Hdd, true),
        (GameSource::ManifestRelative { dir }, true),
    ];
    for (source, expected) in cases {
        assert_eq!(boots_with_param_sfo(&source), expected, "{source:?}");
    }
}

#[test]
fn read_title_id_returns_the_title_id_string() {
    let root = scratch();
    let path = root.join("PARAM.SFO");
    write(
        &path,
        &build_param_sfo(&[("TITLE", "t"), ("TITLE_ID", "CGOV00001")]),
    );
    assert_eq!(read_title_id(&path).expect("a title id"), "CGOV00001");
}

#[test]
fn read_title_id_refuses_a_table_without_one() {
    let root = scratch();
    let path = root.join("PARAM.SFO");
    write(&path, &build_param_sfo(&[("TITLE", "t")]));
    assert!(matches!(
        read_title_id(&path),
        Err(TitleSfoError::NoTitleId { .. })
    ));
    write(&path, b"not a table");
    assert!(matches!(
        read_title_id(&path),
        Err(TitleSfoError::Parse { .. })
    ));
}
