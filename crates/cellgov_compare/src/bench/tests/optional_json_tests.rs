use super::*;

#[test]
fn load_optional_json_decodes_any_deserializable_type() {
    let dir = cellgov_testkit::scratch::scratch();
    let path = dir.join("values.json");
    std::fs::write(&path, "[3, 1, 2]").expect("write scratch file");
    let loaded: Option<Vec<u32>> = load_optional_json(&path).expect("a valid file loads");
    assert_eq!(loaded, Some(vec![3, 1, 2]));
}

#[test]
fn load_optional_json_reads_an_absent_file_as_none() {
    let dir = cellgov_testkit::scratch::scratch();
    let loaded: Option<Vec<u32>> =
        load_optional_json(&dir.join("absent.json")).expect("absent is not an error");
    assert_eq!(loaded, None);
}

#[test]
fn load_optional_json_refuses_a_file_of_another_shape_with_its_path() {
    let dir = cellgov_testkit::scratch::scratch();
    let path = dir.join("values.json");
    std::fs::write(&path, "{\"a\": 1}").expect("write scratch file");
    let err = load_optional_json::<Vec<u32>>(&path).expect_err("an object is no list");
    match err {
        JsonLoadError::Parse { path: p, .. } => assert_eq!(p, path),
        other => panic!("expected Parse, got {other:?}"),
    }
}

#[test]
fn load_optional_json_refuses_a_non_utf8_file_as_a_parse_error() {
    let dir = cellgov_testkit::scratch::scratch();
    let path = dir.join("values.json");
    std::fs::write(&path, b"[\"\xff\"]").expect("write scratch file");
    let err = load_optional_json::<Vec<String>>(&path).expect_err("0xff is no UTF-8");
    assert!(matches!(err, JsonLoadError::Parse { .. }), "got {err:?}");
}
