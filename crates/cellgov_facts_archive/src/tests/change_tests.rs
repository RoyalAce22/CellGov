use super::*;
use cellgov_archive::ArchiveError;

const FACT_ROWS: [&str; 5] = [
    "id\tfw\timage\taddress\tevidence\tstatus\treplaced_by\ttext",
    "a.b\t4.93\tlv1\t0x100\tdisasm\tcurrent\tnone\tThe `r3` check runs first.",
    "a.old\tnone\tnone\tnone\tdocument\twithdrawn\ta.b\tThe check runs last.",
    "a.stated\tnone\tnone\tnone\tcapture\tstated\tnone\tThe time base counts.",
    "a.z\tnone\tnone\tnone\tdocument\tcurrent\tnone\tThe mode register holds a \"wake\" bit.",
];

const CITATION_ROWS: [&str; 4] = [
    "fact_id\tcitation",
    "a.b\t[OFW-4.93 lv1 a:0x100]",
    "a.old\t`READ_1`",
    "a.z\t`READ_2`",
];

const FACT_TAG_ROWS: [&str; 3] = ["fact_id\ttag", "a.b\timage:lv1", "a.z\ttopic:mode"];

const TAG_ROWS: [&str; 4] = [
    "tag\tdescription",
    "hcall:net_control\tThe net_control hypercall.",
    "image:lv1\tThe hypervisor image.",
    "topic:mode\tThe mode register.",
];

fn text(rows: &[&str]) -> String {
    rows.iter().map(|row| format!("{row}\n")).collect()
}

struct Texts {
    tag: String,
    fact: String,
    fact_citation: String,
    fact_tag: String,
}

impl Texts {
    fn new() -> Self {
        Self {
            tag: text(&TAG_ROWS),
            fact: text(&FACT_ROWS),
            fact_citation: text(&CITATION_ROWS),
            fact_tag: text(&FACT_TAG_ROWS),
        }
    }

    fn borrow(&self) -> TableTexts<'_> {
        TableTexts {
            firmware: "fw\torder\trelease_date\tpriority\trole\n4.93\t493\tnone\t1\tnone\n",
            tag: &self.tag,
            fact: &self.fact,
            fact_citation: &self.fact_citation,
            fact_tag: &self.fact_tag,
        }
    }

    /// The tables that `change` rewrites, in write order.
    fn change(&self, change: &Change) -> Result<Vec<(&'static str, String)>, ChangeError> {
        let names = ArchiveNames {
            hypercalls: ["net_control".to_string()].into(),
            syscalls: [368].into(),
        };
        let changed = change_tables(&self.borrow(), &names, change)?;
        Ok(changed
            .differences(&self.borrow())
            .into_iter()
            .map(|change| (change.table.name, change.new.to_string()))
            .collect())
    }
}

/// Puts each `replace` row at its index, then each `insert` row before the row at its index.
fn with(rows: &[&str], insert: &[(usize, &str)], replace: &[(usize, &str)]) -> String {
    let mut rows = rows.to_vec();
    for (index, row) in replace {
        rows[*index] = row;
    }
    for (index, row) in insert.iter().rev() {
        rows.insert(*index, row);
    }
    text(&rows)
}

fn strings(cells: &[&str]) -> Vec<String> {
    cells.iter().map(|cell| (*cell).to_string()).collect()
}

fn new_fact(id: &str) -> NewFact {
    NewFact {
        id: id.to_string(),
        fw: "4.93".to_string(),
        image: "lv1".to_string(),
        address: "0x200-0x210".to_string(),
        evidence: "disasm".to_string(),
        text: "The handler's `\"r4\"` test comes  second.".to_string(),
        citations: strings(&["`SECOND`", "[OFW-4.93 lv1 a:0x200-0x210]"]),
        tags: strings(&["image:lv1", "hcall:net_control"]),
    }
}

fn edit(id: &str, edit: FactEdit) -> Change {
    Change::Edit {
        id: id.to_string(),
        edit,
    }
}

fn withdraw(id: &str, replaced_by: &str) -> Change {
    Change::Withdraw {
        id: id.to_string(),
        replaced_by: replaced_by.to_string(),
    }
}

fn add_tag(tag: &str, description: &str) -> Change {
    Change::AddTag {
        tag: tag.to_string(),
        description: description.to_string(),
    }
}

#[test]
fn a_change_rewrites_only_its_rows_and_puts_new_rows_at_their_keys() {
    let cases = [
        (
            "add a cited fact",
            Change::Add(new_fact("a.b_c")),
            vec![
                (
                    "fact_citation",
                    with(
                        &CITATION_ROWS,
                        &[
                            (2, "a.b_c\t[OFW-4.93 lv1 a:0x200-0x210]"),
                            (2, "a.b_c\t`SECOND`"),
                        ],
                        &[],
                    ),
                ),
                (
                    "fact_tag",
                    with(
                        &FACT_TAG_ROWS,
                        &[(2, "a.b_c\thcall:net_control"), (2, "a.b_c\timage:lv1")],
                        &[],
                    ),
                ),
                (
                    "fact",
                    with(
                        &FACT_ROWS,
                        &[(
                            2,
                            "a.b_c\t4.93\tlv1\t0x200-0x210\tdisasm\tcurrent\tnone\t\
                             The handler's `\"r4\"` test comes  second.",
                        )],
                        &[],
                    ),
                ),
            ],
        ),
        (
            "add an uncited fact as stated",
            Change::Add(NewFact {
                citations: Vec::new(),
                tags: Vec::new(),
                ..new_fact("a.zz")
            }),
            vec![(
                "fact",
                with(
                    &FACT_ROWS,
                    &[(
                        5,
                        "a.zz\t4.93\tlv1\t0x200-0x210\tdisasm\tstated\tnone\t\
                         The handler's `\"r4\"` test comes  second.",
                    )],
                    &[],
                ),
            )],
        ),
        (
            "edit every column but the id, the status and the replacement",
            edit(
                "a.z",
                FactEdit {
                    fw: Some("4.93".to_string()),
                    image: Some("lv1".to_string()),
                    address: Some("0x300".to_string()),
                    evidence: Some("disasm".to_string()),
                    text: Some("The mode register is 64 bits wide.".to_string()),
                    ..FactEdit::default()
                },
            ),
            vec![(
                "fact",
                with(
                    &FACT_ROWS,
                    &[],
                    &[(
                        4,
                        "a.z\t4.93\tlv1\t0x300\tdisasm\tcurrent\tnone\t\
                         The mode register is 64 bits wide.",
                    )],
                ),
            )],
        ),
        (
            "exchange a citation and a tag",
            edit(
                "a.z",
                FactEdit {
                    remove_citations: strings(&["`READ_2`"]),
                    add_citations: strings(&["`READ_3`"]),
                    remove_tags: strings(&["topic:mode"]),
                    add_tags: strings(&["hcall:net_control"]),
                    ..FactEdit::default()
                },
            ),
            vec![
                (
                    "fact_citation",
                    with(&CITATION_ROWS, &[], &[(3, "a.z\t`READ_3`")]),
                ),
                (
                    "fact_tag",
                    with(&FACT_TAG_ROWS, &[], &[(2, "a.z\thcall:net_control")]),
                ),
            ],
        ),
        (
            "cite a stated fact",
            edit(
                "a.stated",
                FactEdit {
                    add_citations: strings(&["`TIME_BASE_CAPTURE`"]),
                    ..FactEdit::default()
                },
            ),
            vec![
                (
                    "fact_citation",
                    with(&CITATION_ROWS, &[(3, "a.stated\t`TIME_BASE_CAPTURE`")], &[]),
                ),
                (
                    "fact",
                    with(
                        &FACT_ROWS,
                        &[],
                        &[(
                            3,
                            "a.stated\tnone\tnone\tnone\tcapture\tcurrent\tnone\t\
                             The time base counts.",
                        )],
                    ),
                ),
            ],
        ),
        (
            "cite a withdrawn fact and name another replacement",
            edit(
                "a.old",
                FactEdit {
                    replaced_by: Some("a.z".to_string()),
                    add_citations: strings(&["`READ_3`"]),
                    ..FactEdit::default()
                },
            ),
            vec![
                (
                    "fact_citation",
                    with(&CITATION_ROWS, &[(3, "a.old\t`READ_3`")], &[]),
                ),
                (
                    "fact",
                    with(
                        &FACT_ROWS,
                        &[],
                        &[(
                            2,
                            "a.old\tnone\tnone\tnone\tdocument\twithdrawn\ta.z\t\
                             The check runs last.",
                        )],
                    ),
                ),
            ],
        ),
        (
            "withdraw a fact that replaces an earlier one",
            withdraw("a.b", "a.z"),
            vec![(
                "fact",
                with(
                    &FACT_ROWS,
                    &[],
                    &[
                        (
                            1,
                            "a.b\t4.93\tlv1\t0x100\tdisasm\twithdrawn\ta.z\t\
                             The `r3` check runs first.",
                        ),
                        (
                            2,
                            "a.old\tnone\tnone\tnone\tdocument\twithdrawn\ta.z\t\
                             The check runs last.",
                        ),
                    ],
                ),
            )],
        ),
        (
            "add a tag",
            add_tag("syscall:368", "The syscall that `topic:mode` names."),
            vec![(
                "tag",
                with(
                    &TAG_ROWS,
                    &[(3, "syscall:368\tThe syscall that `topic:mode` names.")],
                    &[],
                ),
            )],
        ),
        ("edit nothing", edit("a.z", FactEdit::default()), Vec::new()),
    ];
    assert_eq!(cases.len(), 9);
    for (name, change, expected) in cases {
        assert_eq!(Texts::new().change(&change), Ok(expected), "{name}");
    }
}

#[test]
fn a_change_that_breaks_a_rule_is_refused_with_the_rule_and_the_row() {
    let refused = |subject: &str, rule: FactsError| ChangeError::Refused {
        subject: subject.to_string(),
        rule,
    };
    let id = |id: &str| id.to_string();
    let cases = [
        (
            Change::Add(new_fact("a.z")),
            ChangeError::FactExists { id: id("a.z") },
        ),
        (
            edit("a.y", FactEdit::default()),
            ChangeError::UnknownFact { id: id("a.y") },
        ),
        (
            withdraw("a.y", "a.z"),
            ChangeError::UnknownFact { id: id("a.y") },
        ),
        (
            withdraw("a.z", "a.y"),
            ChangeError::UnknownFact { id: id("a.y") },
        ),
        (
            withdraw("a.z", "a.z"),
            refused("a.z", FactsError::SelfReplaced { id: id("a.z") }),
        ),
        (
            withdraw("a.b", "a.old"),
            refused(
                "a.b",
                FactsError::ReplacementWithdrawn {
                    id: id("a.b"),
                    replacement: id("a.old"),
                },
            ),
        ),
        (
            withdraw("a.old", "a.z"),
            ChangeError::AlreadyWithdrawn {
                id: id("a.old"),
                replaced_by: id("a.b"),
            },
        ),
        (
            add_tag("image:lv1", "The hypervisor image."),
            ChangeError::TagExists {
                tag: id("image:lv1"),
            },
        ),
        (
            add_tag("syscall:369", "A syscall."),
            refused(
                "syscall:369",
                FactsError::UnknownSyscall {
                    tag: id("syscall:369"),
                },
            ),
        ),
        (
            add_tag("hcall:net_contrl", "A hypercall."),
            refused(
                "hcall:net_contrl",
                FactsError::UnknownHypercall {
                    tag: id("hcall:net_contrl"),
                },
            ),
        ),
        (
            edit(
                "a.z",
                FactEdit {
                    remove_citations: strings(&["`READ_1`"]),
                    ..FactEdit::default()
                },
            ),
            ChangeError::CitationAbsent {
                id: id("a.z"),
                citation: id("`READ_1`"),
            },
        ),
        (
            edit(
                "a.z",
                FactEdit {
                    remove_tags: strings(&["image:lv1"]),
                    ..FactEdit::default()
                },
            ),
            ChangeError::TagAbsent {
                id: id("a.z"),
                tag: id("image:lv1"),
            },
        ),
        (
            edit(
                "a.z",
                FactEdit {
                    remove_citations: strings(&["`READ_2`"]),
                    ..FactEdit::default()
                },
            ),
            refused("a.z", FactsError::CurrentUncited { id: id("a.z") }),
        ),
        (
            edit(
                "a.old",
                FactEdit {
                    remove_citations: strings(&["`READ_1`"]),
                    ..FactEdit::default()
                },
            ),
            ChangeError::WithdrawnUncited { id: id("a.old") },
        ),
        (
            Change::Add(NewFact {
                address: id("0x2A"),
                ..new_fact("a.c")
            }),
            refused(
                "a.c",
                FactsError::BadAddress {
                    line: 3,
                    address: id("0x2A"),
                },
            ),
        ),
        (
            Change::Add(NewFact {
                tags: strings(&["topic:none"]),
                ..new_fact("a.c")
            }),
            refused(
                "a.c",
                FactsError::Archive(ArchiveError::DanglingReference {
                    table: "fact_tag",
                    line: 3,
                    column: "tag",
                    cell: id("topic:none"),
                    target_table: "tag",
                    target_column: "tag",
                }),
            ),
        ),
        (
            Change::Add(NewFact {
                citations: strings(&["`A`", "`A`"]),
                ..new_fact("a.c")
            }),
            refused(
                "a.c",
                FactsError::Archive(ArchiveError::DuplicateKey {
                    table: "fact_citation",
                    line: 4,
                }),
            ),
        ),
    ];
    assert_eq!(cases.len(), 17);
    for (change, expected) in cases {
        assert_eq!(Texts::new().change(&change), Err(expected), "{change:?}");
    }
}

#[test]
fn a_change_to_tables_that_already_break_a_rule_blames_the_tables() {
    let mut texts = Texts::new();
    texts.fact_citation = text(&CITATION_ROWS[..3]);
    assert_eq!(
        texts.change(&add_tag("topic:x", "A topic.")),
        Err(ChangeError::Tables(FactsError::CurrentUncited {
            id: "a.z".to_string(),
        }))
    );
}
