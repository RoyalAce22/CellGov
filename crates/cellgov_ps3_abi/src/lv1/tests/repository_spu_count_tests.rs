use super::*;
use crate::lv1::capture_support::peek_field;

fn captured(field: &str) -> u64 {
    peek_field(LOGICAL_SPE_TYPE_0_CAPTURE, "type_0_objects.tsv", field)
}

/// The return address of the `bi.spun` accessor's helper call
/// [OFW-4.93 lv2_kernel a:0x8000000000010E34-0x8000000000010E38].
const SPUN_LR: u64 = 0x8000_0000_0001_0e38;

/// The return address of the `bi.spursvn` accessor's helper call
/// [OFW-4.93 lv2_kernel a:0x8000000000010DE4-0x8000000000010DE8].
const SPURSVN_LR: u64 = 0x8000_0000_0001_0de8;

#[test]
fn each_4_93_spu_count_is_the_value_the_captured_count_words_give_at_its_own_accessor() {
    // Facts: `topic:lv1.repository.spu_counts`.
    assert_eq!(captured("array"), SPU_COUNT_WORDS_4_93, "the array");
    let words = captured("counts");
    let (reserved, rest) = (words >> 32, words & 0xffff_ffff);
    // The accessors build the key words with immediates
    // [OFW-4.93 lv2_kernel a:0x8000000000010DB4-0x8000000000010E30].
    let cases = [
        (
            "bi.spun",
            0x7370_756e_0000_0000,
            reserved,
            SPUN_LR,
            SPURSVN_LR,
        ),
        (
            "bi.spursvn",
            0x7370_7572_7376_6e00,
            reserved + rest,
            SPURSVN_LR,
            SPUN_LR,
        ),
    ];
    for (path, n2, v1, lr, other_lr) in cases {
        let key = RepositoryKey {
            lpar: LPAR_ID_GAME_OS,
            n1: 0x6269_0000,
            n2,
            n3: 0,
            n4: 0,
        };
        assert_eq!(key.path(), path);
        let node = lookup(&key, "4.93").unwrap_or_else(|| panic!("no 4.93 row for {key}"));
        assert_eq!(node.v1, v1, "{path}");
        assert_eq!(
            node.source,
            NodeSource::ComputedCapture {
                capture: LOGICAL_SPE_TYPE_0_CAPTURE,
                address: SPU_COUNT_WORDS_4_93,
            },
            "{path}"
        );
        let v2_at = |lr| node.v2.at("4.93", SPU_COUNT_READ_SC_4_93, lr);
        assert_eq!((v2_at(lr), v2_at(other_lr)), (Some(0), None), "{path}");
    }
}
