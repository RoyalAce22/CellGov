use super::*;

#[test]
fn fact_keys_refuse_ranges_that_wrap_and_syscalls_absent_from_the_census() {
    let address = "0x7fffffffffffffff-0x8000000000000000";
    let fact = [
        "test.fact",
        "none",
        "lv2_kernel",
        address,
        "disasm",
        "current",
        "none",
        "Test.",
    ];
    assert!(matches!(
        row_keys(&cellgov_facts_archive::FACT, &fact.map(String::from)),
        Err(RefDbError::BadKey { table: "fact", column: "address", value, .. }) if value == address
    ));
    for tag in ["syscall:-1", "syscall:0368", "syscall:9999"] {
        assert!(matches!(
            fact_tag_keys("test.fact", tag, |_| None),
            Err(RefDbError::BadKey { table: "fact_tag", column: "tag", value, .. }) if value == tag
        ));
    }
    for tag in ["hcall:missing", "invalid", "syscall:0368"] {
        assert!(matches!(
            resolve_tag(None, tag, |_| None),
            Err(RefDbError::BadKey { table: "tag", column: "tag", value, .. }) if value == tag
        ));
    }
}
