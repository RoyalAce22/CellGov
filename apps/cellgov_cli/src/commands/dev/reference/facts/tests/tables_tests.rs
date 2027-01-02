use cellgov_install::store::RenameRefused;

use super::*;

#[test]
fn a_failed_replace_tells_which_text_the_tables_hold_and_what_to_do() {
    let path = || PathBuf::from("fact.tsv");
    let denied = || std::io::Error::other("denied");
    let refused = || RenameRefused {
        attempts: 1,
        source: denied(),
    };
    for (error, expected) in [
        (
            ReplaceFilesError::OldTextKept {
                paths: vec!["tag.tsv".into(), path()],
            },
            "an earlier change left tag.tsv.old, fact.tsv.old; no table changed. Compare each \
             with its table. Keep the old text in every table or the new text in every table, and \
             delete tag.tsv.old, fact.tsv.old. ref.db can keep other text. Delete \
             docs/reference/ref.db before the next query",
        ),
        (
            ReplaceFilesError::OldTextStays {
                paths: vec!["tag.tsv".into(), path()],
                source: refused(),
            },
            "denied; every table has its new text. Before the next command, delete tag.tsv.old, \
             fact.tsv.old",
        ),
        (
            ReplaceFilesError::Stage {
                path: path(),
                source: denied(),
            },
            "fact.tsv: denied; no table changed",
        ),
        (
            ReplaceFilesError::Refused {
                path: path(),
                source: refused(),
                undated: vec![],
            },
            "fact.tsv: denied; every table has its old text",
        ),
        (
            ReplaceFilesError::Refused {
                path: path(),
                source: refused(),
                undated: vec!["tag.tsv".into()],
            },
            "fact.tsv: denied; every table has its old text. ref.db can keep other text. \
             Delete docs/reference/ref.db before the next query",
        ),
        (
            ReplaceFilesError::Undated {
                path: path(),
                source: denied(),
            },
            "fact.tsv: denied; every table has its new text. ref.db can keep other text. \
             Delete docs/reference/ref.db before the next query",
        ),
        (
            ReplaceFilesError::Torn {
                path: path(),
                source: refused(),
                changed: vec!["tag.tsv".into(), "fact_tag.tsv".into()],
                undated: vec![],
            },
            "fact.tsv: denied; the tables disagree, because some keep their new text. Before the \
             next command, move the old text back: tag.tsv.old to tag.tsv, fact_tag.tsv.old to \
             fact_tag.tsv. ref.db can keep other text. Delete docs/reference/ref.db before the \
             next query",
        ),
    ] {
        let error = FactTablesError::from(error);
        assert_eq!(error.to_string(), expected);
        assert_eq!(error.exit_code(), exit_codes::FAILED);
    }
}
