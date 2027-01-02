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
            },
            "fact.tsv: denied; every table has its old text",
        ),
        (
            ReplaceFilesError::Undated {
                path: path(),
                source: denied(),
            },
            "fact.tsv: denied; every table has its new text, but ref.db can keep the old text. \
             Delete docs/reference/ref.db before the next query",
        ),
        (
            ReplaceFilesError::Torn {
                path: path(),
                source: refused(),
                changed: vec!["tag.tsv".into(), "fact_tag.tsv".into()],
            },
            "fact.tsv: denied; the tables disagree, because these keep their new text: tag.tsv, \
             fact_tag.tsv. Restore them with git before the next command",
        ),
    ] {
        let error = FactTablesError::from(error);
        assert_eq!(error.to_string(), expected);
        assert_eq!(error.exit_code(), exit_codes::FAILED);
    }
}
