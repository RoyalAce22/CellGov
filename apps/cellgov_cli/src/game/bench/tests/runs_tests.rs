//! What `boot bench` repeats from the stderr of a run.

use super::*;

#[test]
fn the_repeated_line_is_the_summary_after_the_lines_of_single_breaks() {
    let summary = "lv2 host invariant break at a.site: one (the first of 2)";
    let stderr = format!(
        "lv2 host invariant break at a.site: one: unit 1\n\
         lv2 host invariant break at b.site: two: unit 1\n\
         {summary}\n\
         BENCH_RESULT: steps=1\n"
    );
    assert_eq!(invariant_break_summary(&stderr), Some(summary));
    assert_eq!(invariant_break_summary("BENCH_RESULT: steps=1\n"), None);
}
