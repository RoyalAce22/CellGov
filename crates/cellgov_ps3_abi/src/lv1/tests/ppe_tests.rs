use super::*;
use crate::lv1::boot_record_capture::captured_doubleword;
use crate::lv1::repository::BOOT_RECORD_4_93;

/// The offset of `bi.pu` in the 4.93 boot record. The README of the
/// capture gives the offsets.
const BOOT_RECORD_PU: u64 = 0x18;
/// The offset of `bi.pu.<id>.rm_size` in the 4.93 boot record.
const BOOT_RECORD_RM_SIZE: u64 = 0x38;

#[test]
fn the_pu_id_node_is_bi_pu_at_index_0_of_the_game_os_partition() {
    // Linux `make_first_field("bi", 0)` and `make_field("pu", 0)`.
    assert_eq!(GAME_OS_PU_ID_NODE.lpar, 2);
    assert_eq!(GAME_OS_PU_ID_NODE.n1, 0x6269_0000);
    assert_eq!(GAME_OS_PU_ID_NODE.n2, 0x7075_0000_0000_0000);
    assert_eq!((GAME_OS_PU_ID_NODE.n3, GAME_OS_PU_ID_NODE.n4), (0, 0));
}

#[test]
fn the_game_os_logical_ppe_id_is_bi_pu_where_a_source_gives_it() {
    // The boot-record capture supplies the 4.93 value.
    // The repository dump [PS3DEVWIKI-REPO s:3.41_GameOS] supplies the value 1.
    assert_eq!(game_os_logical_ppe_id("3.70"), Some(1));
    assert_eq!(game_os_logical_ppe_id("4.92"), None);
    assert_eq!(game_os_logical_ppe_id(""), None);
    assert_eq!(
        game_os_logical_ppe_id("4.93"),
        Some(captured_doubleword(BOOT_RECORD_4_93 + BOOT_RECORD_PU))
    );
}

#[test]
fn the_repository_holds_the_real_mode_size_of_the_4_93_logical_ppe() {
    // Linux `ps3_repository_read_mm_info` reads `bi.pu.<id>.rm_size` with the logical PPE id.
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
