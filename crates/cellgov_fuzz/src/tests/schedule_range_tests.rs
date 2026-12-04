use super::*;

#[test]
fn range_is_one_shard_with_no_cancellation() {
    assert_eq!(
        CampaignSchedule::range(7, 3),
        CampaignSchedule {
            cases: CaseRange { first: 7, count: 3 },
            shard: CampaignShard { index: 0, count: 1 },
            cancellation: None,
        }
    );
}

#[test]
fn range_lists_every_index_from_first() {
    let indices: Vec<u64> = CampaignSchedule::range(7, 3)
        .case_indices()
        .unwrap()
        .collect();

    assert_eq!(indices, [7, 8, 9]);
}
