use super::*;

#[test]
fn write_local_writes_the_bytes() {
    let dir = cellgov_testkit::scratch::scratch();
    let path = dir.join("out.bin");
    write_local(&path, b"abc").expect("the scratch directory takes a file");
    assert_eq!(std::fs::read(&path).expect("read back"), b"abc");
}

#[test]
fn write_local_names_the_path_it_could_not_write() {
    let dir = cellgov_testkit::scratch::scratch();
    let path = dir.join("absent-dir").join("out.bin");
    match write_local(&path, b"abc") {
        Err(RunnerPs3Error::LocalWrite { path: p, .. }) => assert_eq!(p, path),
        other => panic!("expected LocalWrite, got {other:?}"),
    }
}
