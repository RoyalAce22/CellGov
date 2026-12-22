use super::*;

const FIRMWARE_TEXT: &str = "fw\torder\trelease_date\tpriority\trole\n4.93\t493\tnone\t1\tnone\n";

const FACT_HEADER: &str = "id\tfw\timage\taddress\tevidence\tstatus\treplaced_by\ttext\n";

/// The starting tables pass row validation before each test edits them.
#[derive(Clone)]
struct Fixture {
    tag: String,
    fact: String,
    fact_citation: String,
    fact_tag: String,
}

impl Fixture {
    fn new() -> Self {
        Fixture {
            tag: "tag\tdescription\n\
                  hcall:net_control\tThe net_control hypercall.\n\
                  image:lv1\tThe hypervisor image.\n\
                  unit:ppu\tThe PPE core that runs `image:lv1`.\n"
                .to_string(),
            fact: format!(
                "{FACT_HEADER}\
                 a.current\t4.93\tlv1\t0x3083a8\tdisasm\tcurrent\tnone\tThe handler returns r3.\n\
                 a.new\t4.93\tlv1\t0x30829c-0x3082b0\tcapture\tcurrent\tnone\tThe check runs first.\n\
                 a.old\t4.93\tlv1\tnone\tdisasm\twithdrawn\ta.new\tThe check runs last.\n\
                 a.stated\tnone\tnone\tnone\tcapture\tstated\tnone\tThe time base of `unit:ppu` counts.\n"
            ),
            fact_citation: "fact_id\tcitation\n\
                            a.current\t[OFW-4.93 lv1 a:0x3083A8]\n\
                            a.new\t`NET_CONTROL_CAPTURE`\n\
                            a.old\t[OFW-4.93 lv1 a:0x3083A0]\n"
                .to_string(),
            fact_tag: "fact_id\ttag\n\
                       a.current\thcall:net_control\n\
                       a.current\timage:lv1\n\
                       a.stated\tunit:ppu\n"
                .to_string(),
        }
    }

    fn read(&self) -> Result<FactTables, FactsError> {
        read_tables(&TableTexts {
            firmware: FIRMWARE_TEXT,
            tag: &self.tag,
            fact: &self.fact,
            fact_citation: &self.fact_citation,
            fact_tag: &self.fact_tag,
        })
    }
}

fn replaced(text: &str, from: &str, to: &str) -> String {
    assert!(text.contains(from), "{from:?} is not in {text:?}");
    text.replacen(from, to, 1)
}

#[test]
fn a_well_formed_set_reads_into_typed_rows() {
    let tables = Fixture::new().read().unwrap_or_else(|e| panic!("{e}"));
    let tag = |kind, name: &str| Tag {
        kind,
        name: name.to_string(),
    };
    assert_eq!(
        tables.tags,
        vec![
            TagRow {
                tag: tag(TagKind::Hypercall, "net_control"),
                description: "The net_control hypercall.".to_string(),
            },
            TagRow {
                tag: tag(TagKind::Image, "lv1"),
                description: "The hypervisor image.".to_string(),
            },
            TagRow {
                tag: tag(TagKind::Unit, "ppu"),
                description: "The PPE core that runs `image:lv1`.".to_string(),
            },
        ]
    );
    assert_eq!(
        tables.facts,
        vec![
            FactRow {
                id: "a.current".to_string(),
                fw: Some("4.93".to_string()),
                image: Some("lv1".to_string()),
                address: Some(Address::At(0x3083a8)),
                evidence: "disasm".to_string(),
                status: Status::Current,
                replaced_by: None,
                text: "The handler returns r3.".to_string(),
            },
            FactRow {
                id: "a.new".to_string(),
                fw: Some("4.93".to_string()),
                image: Some("lv1".to_string()),
                address: Some(Address::Range {
                    lo: 0x30829c,
                    hi: 0x3082b0,
                }),
                evidence: "capture".to_string(),
                status: Status::Current,
                replaced_by: None,
                text: "The check runs first.".to_string(),
            },
            FactRow {
                id: "a.old".to_string(),
                fw: Some("4.93".to_string()),
                image: Some("lv1".to_string()),
                address: None,
                evidence: "disasm".to_string(),
                status: Status::Withdrawn,
                replaced_by: Some("a.new".to_string()),
                text: "The check runs last.".to_string(),
            },
            FactRow {
                id: "a.stated".to_string(),
                fw: None,
                image: None,
                address: None,
                evidence: "capture".to_string(),
                status: Status::Stated,
                replaced_by: None,
                text: "The time base of `unit:ppu` counts.".to_string(),
            },
        ]
    );
    assert_eq!(
        tables.citations,
        vec![
            CitationRow {
                fact_id: "a.current".to_string(),
                citation: "[OFW-4.93 lv1 a:0x3083A8]".to_string(),
            },
            CitationRow {
                fact_id: "a.new".to_string(),
                citation: "`NET_CONTROL_CAPTURE`".to_string(),
            },
            CitationRow {
                fact_id: "a.old".to_string(),
                citation: "[OFW-4.93 lv1 a:0x3083A0]".to_string(),
            },
        ]
    );
    assert_eq!(
        tables.fact_tags,
        vec![
            FactTagRow {
                fact_id: "a.current".to_string(),
                tag: tag(TagKind::Hypercall, "net_control"),
            },
            FactTagRow {
                fact_id: "a.current".to_string(),
                tag: tag(TagKind::Image, "lv1"),
            },
            FactTagRow {
                fact_id: "a.stated".to_string(),
                tag: tag(TagKind::Unit, "ppu"),
            },
        ]
    );
}

#[test]
fn each_rule_is_refused_by_name() {
    let base = Fixture::new();
    let with = |edit: &dyn Fn(&mut Fixture)| {
        let mut fixture = base.clone();
        edit(&mut fixture);
        fixture
    };
    let dangling = |table, line, column: &'static str, cell: &str, target| {
        FactsError::Archive(ArchiveError::DanglingReference {
            table,
            line,
            column,
            cell: cell.to_string(),
            target_table: target,
            target_column: if column == "fw" {
                "fw"
            } else if target == "tag" {
                "tag"
            } else {
                "id"
            },
        })
    };
    let cases: Vec<(&str, Fixture, FactsError)> = vec![
        (
            "unsorted rows",
            with(&|f| {
                f.fact_tag =
                    "fact_id\ttag\na.stated\tunit:ppu\na.current\thcall:net_control\n".to_string()
            }),
            FactsError::Archive(ArchiveError::Unsorted {
                table: "fact_tag",
                line: 3,
            }),
        ),
        (
            "a duplicate line",
            with(&|f| f.fact_tag.push_str("a.stated\tunit:ppu\n")),
            FactsError::Archive(ArchiveError::DuplicateKey {
                table: "fact_tag",
                line: 5,
            }),
        ),
        (
            "a duplicate id",
            with(&|f| {
                f.fact = replaced(
                    &f.fact,
                    "a.new\t",
                    "a.current\t4.93\tlv1\tnone\tdisasm\tstated\tnone\tAgain.\na.new\t",
                )
            }),
            FactsError::Archive(ArchiveError::DuplicateKey {
                table: "fact",
                line: 3,
            }),
        ),
        (
            "a wrong column count",
            with(&|f| f.tag = replaced(&f.tag, "The PPE core", "The PPE core\textra")),
            FactsError::Archive(ArchiveError::CellCount {
                table: "tag",
                line: 4,
                expected: 2,
                found: 3,
            }),
        ),
        (
            "an unknown fact id",
            with(&|f| {
                f.fact_citation
                    .push_str("a.unknown\t[OFW-4.93 lv1 a:0x10]\n")
            }),
            dangling("fact_citation", 5, "fact_id", "a.unknown", "fact"),
        ),
        (
            "an unknown tag",
            with(&|f| f.fact_tag.push_str("a.stated\tunit:spu\n")),
            dangling("fact_tag", 5, "tag", "unit:spu", "tag"),
        ),
        (
            "an unknown replacement",
            with(&|f| f.fact = replaced(&f.fact, "withdrawn\ta.new", "withdrawn\ta.newer")),
            dangling("fact", 4, "replaced_by", "a.newer", "fact"),
        ),
        (
            "an unknown firmware",
            with(&|f| f.fact = replaced(&f.fact, "a.current\t4.93", "a.current\t9.99")),
            dangling("fact", 2, "fw", "9.99", "firmware"),
        ),
        (
            "a fact id of one word",
            with(&|f| {
                f.fact
                    .push_str("b\tnone\tnone\tnone\tcapture\tstated\tnone\tText.\n")
            }),
            FactsError::BadFactId {
                line: 6,
                id: "b".to_string(),
            },
        ),
        (
            "a tag of an unknown kind",
            with(&|f| f.tag = replaced(&f.tag, "unit:ppu", "kind:x\tA kind.\nunit:ppu")),
            FactsError::BadTag {
                table: "tag",
                line: 4,
                tag: "kind:x".to_string(),
            },
        ),
        (
            "an address with a leading zero",
            with(&|f| f.fact = replaced(&f.fact, "0x3083a8", "0x03083a8")),
            FactsError::BadAddress {
                line: 2,
                address: "0x03083a8".to_string(),
            },
        ),
        (
            "an address in uppercase",
            with(&|f| f.fact = replaced(&f.fact, "0x3083a8", "0x3083A8")),
            FactsError::BadAddress {
                line: 2,
                address: "0x3083A8".to_string(),
            },
        ),
        (
            "a falling range",
            with(&|f| f.fact = replaced(&f.fact, "0x30829c-0x3082b0", "0x3082b0-0x30829c")),
            FactsError::BadAddress {
                line: 3,
                address: "0x3082b0-0x30829c".to_string(),
            },
        ),
        (
            "an address with no firmware",
            with(&|f| f.fact = replaced(&f.fact, "a.current\t4.93", "a.current\tnone")),
            FactsError::AddressWithoutImageVersion {
                id: "a.current".to_string(),
            },
        ),
        (
            "an address with no image",
            with(&|f| f.fact = replaced(&f.fact, "lv1\t0x3083a8", "none\t0x3083a8")),
            FactsError::AddressWithoutImageVersion {
                id: "a.current".to_string(),
            },
        ),
        (
            "an image tag for a different image",
            with(&|f| {
                f.tag = replaced(
                    &f.tag,
                    "unit:ppu\t",
                    "image:lv2_kernel\tThe kernel.\nunit:ppu\t",
                );
                f.fact_tag = replaced(
                    &f.fact_tag,
                    "a.current\timage:lv1",
                    "a.current\timage:lv2_kernel",
                );
            }),
            FactsError::ImageTagMismatch {
                id: "a.current".to_string(),
                tag: "image:lv2_kernel".to_string(),
            },
        ),
        (
            "an image tag with no image",
            with(&|f| {
                f.fact = replaced(&f.fact, "lv1\t0x3083a8", "none\tnone");
            }),
            FactsError::ImageTagMismatch {
                id: "a.current".to_string(),
                tag: "image:lv1".to_string(),
            },
        ),
        (
            "an unknown tag in a fact",
            with(&|f| f.fact = replaced(&f.fact, "`unit:ppu`", "`unit:spu`")),
            FactsError::UnknownTagMention {
                table: "fact",
                line: 5,
                tag: "unit:spu".to_string(),
            },
        ),
        (
            "an unknown tag after a known one",
            with(&|f| f.fact = replaced(&f.fact, "`unit:ppu`", "`unit:ppu` and `unit:spu`")),
            FactsError::UnknownTagMention {
                table: "fact",
                line: 5,
                tag: "unit:spu".to_string(),
            },
        ),
        (
            "an unknown tag in a tag description",
            with(&|f| f.tag = replaced(&f.tag, "`image:lv1`", "`image:missing`")),
            FactsError::UnknownTagMention {
                table: "tag",
                line: 4,
                tag: "image:missing".to_string(),
            },
        ),
        (
            "two tags in one citation",
            with(&|f| {
                f.fact_citation = replaced(
                    &f.fact_citation,
                    "a:0x3083A0]",
                    "a:0x3083A0] [OFW-4.93 lv1 a:0x3083A4]",
                )
            }),
            FactsError::BadCitation {
                line: 4,
                citation: "[OFW-4.93 lv1 a:0x3083A0] [OFW-4.93 lv1 a:0x3083A4]".to_string(),
            },
        ),
        (
            "a citation with an open bracket",
            with(&|f| {
                f.fact_citation = replaced(
                    &f.fact_citation,
                    "`NET_CONTROL_CAPTURE`",
                    "`NET_CONTROL_CAPTURE` [see below",
                )
            }),
            FactsError::BadCitation {
                line: 3,
                citation: "`NET_CONTROL_CAPTURE` [see below".to_string(),
            },
        ),
        (
            "a withdrawn row with no replaced_by",
            with(&|f| f.fact = replaced(&f.fact, "withdrawn\ta.new", "withdrawn\tnone")),
            FactsError::WithdrawnUnreplaced {
                id: "a.old".to_string(),
            },
        ),
        (
            "a withdrawn row replaced by itself",
            with(&|f| f.fact = replaced(&f.fact, "withdrawn\ta.new", "withdrawn\ta.old")),
            FactsError::SelfReplaced {
                id: "a.old".to_string(),
            },
        ),
        (
            "a replacement chain",
            with(&|f| {
                f.fact = replaced(
                    &f.fact,
                    "current\tnone\tThe check",
                    "withdrawn\ta.stated\tThe check",
                );
            }),
            FactsError::ReplacementWithdrawn {
                id: "a.old".to_string(),
                replacement: "a.new".to_string(),
            },
        ),
        (
            "a replacement cycle",
            with(&|f| {
                f.fact = replaced(
                    &f.fact,
                    "current\tnone\tThe check",
                    "withdrawn\ta.old\tThe check",
                );
            }),
            FactsError::ReplacementWithdrawn {
                id: "a.new".to_string(),
                replacement: "a.old".to_string(),
            },
        ),
        (
            "a current row with a replaced_by",
            with(&|f| {
                f.fact = replaced(
                    &f.fact,
                    "current\tnone\tThe check",
                    "current\ta.old\tThe check",
                )
            }),
            FactsError::ReplacedButLive {
                id: "a.new".to_string(),
                status: "current",
            },
        ),
        (
            "a current row with no citation",
            with(&|f| {
                f.fact_citation = replaced(&f.fact_citation, "a.new\t`NET_CONTROL_CAPTURE`\n", "")
            }),
            FactsError::CurrentUncited {
                id: "a.new".to_string(),
            },
        ),
        (
            "a stated row with a citation",
            with(&|f| f.fact_citation.push_str("a.stated\t`TIME_BASE_CAPTURE`\n")),
            FactsError::StatedCited {
                id: "a.stated".to_string(),
            },
        ),
    ];
    assert_eq!(cases.len(), 29);
    for (name, fixture, expected) in cases {
        assert_eq!(fixture.read(), Err(expected), "{name}");
    }
}

#[test]
fn an_archive_tag_names_a_row_of_its_archive() {
    let rows = |tags: &[&str]| -> Vec<TagRow> {
        tags.iter()
            .map(|tag| TagRow {
                tag: Tag::parse(tag).unwrap(),
                description: "A tag.".to_string(),
            })
            .collect()
    };
    let hypercalls: BTreeSet<String> = ["net_control".to_string()].into();
    let syscalls: BTreeSet<u64> = [368].into();
    let known = rows(&["hcall:net_control", "syscall:368", "unit:ppu", "topic:x"]);
    assert_eq!(check_archive_tags(&known, &hypercalls, &syscalls), Ok(()));
    let cases = [
        (
            "hcall:net_contrl",
            FactsError::UnknownHypercall {
                tag: "hcall:net_contrl".to_string(),
            },
        ),
        (
            "syscall:0368",
            FactsError::UnknownSyscall {
                tag: "syscall:0368".to_string(),
            },
        ),
        (
            "syscall:369",
            FactsError::UnknownSyscall {
                tag: "syscall:369".to_string(),
            },
        ),
        (
            "syscall:open",
            FactsError::UnknownSyscall {
                tag: "syscall:open".to_string(),
            },
        ),
    ];
    for (tag, expected) in cases {
        assert_eq!(
            check_archive_tags(&rows(&[tag]), &hypercalls, &syscalls),
            Err(expected),
            "{tag}"
        );
    }
}
