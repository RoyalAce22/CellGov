//! The synthetic title-base record the commit tests write and commit.

#![cfg_attr(not(feature = "decrypt"), allow(dead_code))]

use super::*;
use crate::store::ArtifactKind;

/// Placeholder identity: the commit tests build every tree by hand and
/// name no installed content.
pub(super) const SYNTHETIC_TITLE_ID: &str = "TEST00001";

/// The install record of a title base of [`SYNTHETIC_TITLE_ID`], with
/// `rap` as its RAP entry.
pub(super) fn synthetic_record(rap: Option<RapRecord>) -> InstallRecord {
    build_record(
        "pkg",
        b"src-bytes",
        ArtifactRecord {
            kind: ArtifactKind::TitleBase,
            version: "01.00".to_string(),
            store_path: format!("dev_hdd0/game/{SYNTHETIC_TITLE_ID}"),
        },
        BTreeMap::new(),
        TitleRecord {
            title_id: SYNTHETIC_TITLE_ID.to_string(),
            content_id: SYNTHETIC_TITLE_ID.to_string(),
            category: "HG".to_string(),
            title: "T".to_string(),
            distribution: "psn-hdd".to_string(),
            system_ver: None,
            shipped_firmware: None,
        },
        rap,
    )
}
