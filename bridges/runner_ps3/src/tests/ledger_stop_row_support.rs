//! The check every committed stop-list row's test makes.

use super::*;
use crate::peek::PAGE;

/// Load the committed stop list and assert that row `index` is `row`.
/// Then assert that `row` admits each case whose `admitted` is true and
/// refuses each other case.
pub(super) fn assert_stop_row(index: usize, row: StopRange, cases: &[(&str, u64, bool)]) {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let list = StopList::load(&root).expect("the committed ledger and stop list agree");
    assert_eq!(list.ranges().get(index), Some(&row), "row {index}");
    for (name, page, admitted) in cases {
        match list.admit(row.space, *page, page + (PAGE - 1)) {
            Ok(()) => assert!(admitted, "{name} ({page:#x}): admitted"),
            Err(LedgerError::Listed { listed, .. }) => {
                assert!(!admitted, "{name} ({page:#x}): refused");
                assert_eq!(listed, row, "{name} ({page:#x})");
            }
            Err(other) => panic!("{name} ({page:#x}): {other}"),
        }
    }
}
