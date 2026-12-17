//! Table test of `refused_nodes`, the README's list of refused nodes.
//!
//! The committed read log holds no refused read, so the drift gate
//! renders only the `none` branch. This table covers the join branch.

use cellgov_lv1::ReadBasis;
use cellgov_lv1_archive::RepositoryReadRow;
use cellgov_ps3_abi::lv1::repository::RepositoryKey;

/// One read row of the boot `pup` for `node`, refused when `refused`.
///
/// `refused_nodes` reads only the node text and whether the read was
/// answered, so the key words stay 0.
fn row(pup: &str, node: &str, refused: bool) -> RepositoryReadRow {
    let (basis, values) = if refused {
        (ReadBasis::Unsourced, None)
    } else {
        (ReadBasis::Node, Some((1, 0)))
    };
    RepositoryReadRow {
        pup_sha256: pup.to_string(),
        key: RepositoryKey {
            lpar: 1,
            n1: 0,
            n2: 0,
            n3: 0,
            n4: 0,
        },
        node: node.to_string(),
        first: 0,
        pc: 0,
        lr: 0,
        registered: 0,
        basis,
        values,
    }
}

/// One read of a case: the boot's PUP, the node, and whether it was
/// refused.
type Read = (&'static str, &'static str, bool);

#[test]
fn refused_nodes_names_each_refused_node_once_in_order_or_none() {
    let cases: &[(&str, &[Read], &str)] = &[
        ("no rows", &[], "none"),
        (
            "one refused",
            &[("a", "bi.pun", false), ("a", "bi.rgntotal", true)],
            "`bi.rgntotal`",
        ),
        (
            "two refused rows of one node",
            &[("a", "bi.rgntotal", true), ("b", "bi.rgntotal", true)],
            "`bi.rgntotal`",
        ),
        (
            "two refused, out of order",
            &[
                ("a", "bi.rgntotal", true),
                ("a", "bi.pun", false),
                ("b", "be.0.clock", true),
            ],
            "`be.0.clock`, `bi.rgntotal`",
        ),
        ("zero refused", &[("a", "bi.pun", false)], "none"),
    ];
    assert_eq!(cases.len(), 5);
    for (name, rows, expected) in cases {
        let reads: Vec<RepositoryReadRow> = rows
            .iter()
            .map(|(pup, node, refused)| row(pup, node, *refused))
            .collect();
        assert_eq!(super::refused_nodes(&reads), *expected, "case {name}");
    }
}
