use super::tests::windows;
use super::*;

#[test]
fn a_long_run_of_spaces_in_a_name_takes_one_scan() {
    let mask = windows();
    for spaces in [1, 100] {
        let line = format!(r"E:\a{}b\c.iso", " ".repeat(spaces));
        let before = SCANS.get();
        assert_eq!(mask.line(&line), "<path>/c.iso");
        assert_eq!(SCANS.get() - before, 1, "{spaces} spaces");
    }
}
