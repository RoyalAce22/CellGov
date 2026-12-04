use super::*;

use crate::game_install::sha256_of;
use crate::scratch_dir::scratch;

fn firmware_record() -> InstallRecord {
    InstallRecord {
        format_version: INSTALL_RECORD_FORMAT_VERSION,
        artifact: ArtifactRecord {
            kind: ArtifactKind::Firmware,
            version: "4.91".to_string(),
            store_path: "firmware/4.91".to_string(),
        },
        source: SourceRecord::local("pup", sha256_of(b"pup")),
        title: None,
        files: BTreeMap::new(),
        rap: None,
        core_os: None,
    }
}

#[test]
fn load_returns_none_for_an_absent_record() {
    let dir = scratch();
    let loaded = InstallRecord::load(&dir.join("absent.toml")).expect("absence is not an error");
    assert!(loaded.is_none());
}

#[test]
fn load_returns_the_record_the_file_holds() {
    let dir = scratch();
    let path = dir.join("record.toml");
    let text = firmware_record().to_toml().expect("serialise");
    std::fs::write(&path, &text).expect("write record");
    let loaded = InstallRecord::load(&path).expect("load").expect("present");
    assert_eq!(loaded.to_toml().expect("serialise"), text);
}

#[test]
fn load_refuses_an_unreadable_record_as_read_with_its_path() {
    let dir = scratch();
    let path = dir.join("record.toml");
    std::fs::create_dir(&path).expect("a directory where the record goes");
    match InstallRecord::load(&path).unwrap_err() {
        RecordLoadError::Read { path: at, source } => {
            assert_eq!(at, path);
            assert_ne!(source.kind(), std::io::ErrorKind::NotFound);
        }
        other => panic!("expected Read, got {other:?}"),
    }
}

#[test]
fn load_refuses_unparseable_text_as_parse_with_its_path() {
    let dir = scratch();
    let path = dir.join("record.toml");
    std::fs::write(&path, "format_version = [").expect("write record");
    match InstallRecord::load(&path).unwrap_err() {
        RecordLoadError::Parse { path: at, source } => {
            assert_eq!(at, path);
            assert!(matches!(*source, InstallRecordParseError::Toml(_)));
        }
        other => panic!("expected Parse, got {other:?}"),
    }
}

#[test]
fn read_refuses_an_absent_record_as_read_not_found_with_its_path() {
    let dir = scratch();
    let path = dir.join("absent.toml");
    match InstallRecord::read(&path).unwrap_err() {
        RecordLoadError::Read { path: at, source } => {
            assert_eq!(at, path);
            assert_eq!(source.kind(), std::io::ErrorKind::NotFound);
        }
        other => panic!("expected Read, got {other:?}"),
    }
}
