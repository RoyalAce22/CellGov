//! The partition's id in the replies of the dispatcher manager, held to
//! the console capture of the partition's `ss.laid` node.

use super::*;
use crate::lv1::partition::LPAR_ID_GAME_OS;
use crate::lv1::repository::{field, first_field};
use crate::lv1::storage_command::CONTROLLER_QUERY_CAPTURE;
use crate::lv1::storage_region::console_tests::words;

#[test]
fn the_partition_id_of_a_reply_is_the_captured_ss_laid_value_of_the_game_os_partition() {
    // The secure loader gives one id to the dispatcher manager's port and
    // to the node [OFW-4.93 lv1 a:0x5B7AFC-0x5B7B24]. The capture holds the
    // node's four key words, then its two values, in address order
    // [OFW-4.93 lv1 a:0x2E3E2C-0x2E3E34].
    let node: Vec<u64> = words(CONTROLLER_QUERY_CAPTURE, &["laid.tsv"])
        .into_values()
        .collect();
    assert_eq!(
        node,
        [
            first_field(b"ss", 0),
            field(b"laid", 0),
            LPAR_ID_GAME_OS,
            0,
            GAME_OS_DISPATCHER_PARTITION_ID,
            0,
        ]
    );
}
