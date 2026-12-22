use super::discover::discover;
use super::tests::kernel_with_table;
use super::types::Lv2TableDiscoveryError;

#[test]
fn discovery_refuses_a_segment_that_runs_past_the_file_end() {
    let mut elf = kernel_with_table(true);
    elf.truncate(elf.len() - 1);
    assert!(matches!(
        discover(&elf),
        Err(Lv2TableDiscoveryError::MalformedSegment { index: 1 })
    ));
}
