use super::*;
use crate::lv1::boot_record_capture::{captured_doubleword, has_boot_record};
use crate::lv1::repository::BOOT_RECORD_4_93;

/// The offset of `bi.pu` in the 4.93 boot record. The README of the
/// capture gives the offsets.
const BOOT_RECORD_PU: u64 = 0x18;
/// The offset of `bi.pu.<id>.rm_size` in the 4.93 boot record.
const BOOT_RECORD_RM_SIZE: u64 = 0x38;

/// Linux `make_first_field("bi", 0)` and `make_field("pu", 0)`.
#[test]
fn the_pu_id_node_is_bi_pu_at_index_0_of_the_game_os_partition() {
    assert_eq!(GAME_OS_PU_ID_NODE.lpar, 2);
    assert_eq!(GAME_OS_PU_ID_NODE.n1, 0x6269_0000);
    assert_eq!(GAME_OS_PU_ID_NODE.n2, 0x7075_0000_0000_0000);
    assert_eq!((GAME_OS_PU_ID_NODE.n3, GAME_OS_PU_ID_NODE.n4), (0, 0));
}

/// At 4.93 the source is the boot record capture. Before 4.93 it is the
/// repository dump [PS3DEVWIKI-REPO s:3.41_GameOS], which gives 1.
#[test]
fn the_game_os_logical_ppe_id_is_bi_pu_where_a_source_gives_it() {
    assert_eq!(game_os_logical_ppe_id("3.70"), Some(1));
    assert_eq!(game_os_logical_ppe_id("4.92"), None);
    assert_eq!(game_os_logical_ppe_id(""), None);
    if !has_boot_record() {
        return;
    }
    assert_eq!(
        game_os_logical_ppe_id("4.93"),
        Some(captured_doubleword(BOOT_RECORD_4_93 + BOOT_RECORD_PU))
    );
}

/// Linux `ps3_repository_read_mm_info` reads `bi.pu.<id>.rm_size` with
/// the logical PPE id, so the repository holds that node for the id.
#[test]
fn the_repository_holds_the_real_mode_size_of_the_4_93_logical_ppe() {
    if !has_boot_record() {
        return;
    }
    let id = game_os_logical_ppe_id("4.93").expect("the 4.93 id");
    let rm_size = RepositoryKey {
        n3: id,
        n4: field(b"rm_size", 0),
        ..GAME_OS_PU_ID_NODE
    };
    assert_eq!(
        lookup(&rm_size, "4.93").map(|node| node.v1),
        Some(captured_doubleword(BOOT_RECORD_4_93 + BOOT_RECORD_RM_SIZE))
    );
}
