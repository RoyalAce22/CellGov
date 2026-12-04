//! Title-manifest refusals and the root versus `[cellgov]` layouts, as
//! case tables over one minimal manifest.

use super::*;

/// The smallest manifest the loader takes: a complete `[title]` and a
/// `[checkpoint]`. Every row starts from it, so the row's own change
/// causes the refusal and no missing field does.
const MINIMAL: &str = r#"[title]
content_id = "NPAA00000"
short_name = "minimal"
display_name = "Minimal manifest"
eboot_candidates = ["EBOOT.elf"]
year = 2007
developer = "test"
engine = "test-engine"
distribution = "psn-hdd"
system_ver = "4.93"

[checkpoint]
kind = "process-exit"
"#;

fn manifest_with(tail: &str) -> String {
    format!("{MINIMAL}\n{tail}")
}

/// `text` with every table header moved under `cellgov.`, the nested
/// layout of a microtest manifest.
fn nest(text: &str) -> String {
    let nested: String = text
        .lines()
        .map(|line| {
            if let Some(rest) = line.strip_prefix("[[") {
                format!("[[cellgov.{rest}\n")
            } else if let Some(rest) = line.strip_prefix('[') {
                format!("[cellgov.{rest}\n")
            } else {
                format!("{line}\n")
            }
        })
        .collect();
    assert!(
        nested.contains("[cellgov.title]"),
        "nest moved no header: {nested}"
    );
    nested
}

/// The sibling tables a microtest manifest carries for its other
/// runner. The nested layout reads `[cellgov]` and leaves them alone.
const MICROTEST_SIBLINGS: &str = r#"[test]
name = "dummy_microtest"

[rpcs3]
binary = "build/foo.elf"
decoder = "interpreter"

"#;

/// How a refusal row builds its manifest text.
enum Text {
    /// [`MINIMAL`] with `tail` appended.
    Tail(&'static str),
    /// [`MINIMAL`] with its one `from` replaced by `to`, then `tail`
    /// appended.
    Edit {
        from: &'static str,
        to: &'static str,
        tail: &'static str,
    },
    /// [`MINIMAL`] in the root layout and again under `[cellgov]`.
    BothLayouts,
    /// A text that is not built from [`MINIMAL`].
    Whole(&'static str),
}

impl Text {
    fn render(&self) -> String {
        match self {
            Text::Tail(tail) => manifest_with(tail),
            Text::Edit { from, to, tail } => {
                assert_eq!(
                    MINIMAL.matches(from).count(),
                    1,
                    "edit target {from:?} must occur once in MINIMAL"
                );
                format!("{}\n{tail}", MINIMAL.replace(from, to))
            }
            Text::BothLayouts => format!("{MINIMAL}\n{}", nest(MINIMAL)),
            Text::Whole(text) => (*text).to_string(),
        }
    }
}

/// The refusal a row expects.
#[derive(Debug)]
enum Want {
    /// [`ManifestError::Parse`], whatever the message.
    Parse,
    /// [`ManifestError::Parse`] whose message contains the needle.
    ParseNamed(&'static str),
    /// [`ManifestError::BadCheckpointPc`].
    BadCheckpointPc,
    /// [`ManifestError::UnknownCheckpointKind`] for this kind.
    UnknownCheckpointKind(&'static str),
}

impl Want {
    fn matches(&self, err: &ManifestError) -> bool {
        match (self, err) {
            (Want::Parse, ManifestError::Parse { .. }) => true,
            (Want::ParseNamed(needle), ManifestError::Parse { message, .. }) => {
                message.contains(needle)
            }
            (Want::BadCheckpointPc, ManifestError::BadCheckpointPc { .. }) => true,
            (
                Want::UnknownCheckpointKind(want),
                ManifestError::UnknownCheckpointKind { kind, .. },
            ) => kind == want,
            _ => false,
        }
    }
}

const PROCESS_EXIT: &str = "kind = \"process-exit\"";

const REFUSALS: &[(&str, Text, Want)] = &[
    (
        "eboot_candidates lists EBOOT.elf before EBOOT.BIN",
        Text::Edit {
            from: "eboot_candidates = [\"EBOOT.elf\"]",
            to: "eboot_candidates = [\"EBOOT.elf\", \"EBOOT.BIN\"]",
            tail: "",
        },
        Want::ParseNamed("EBOOT.elf before EBOOT.BIN"),
    ),
    (
        // Distribution tokens are case-sensitive; the diagnostic lists
        // the accepted spellings, which the edited text no longer holds.
        "an uppercase distribution token names the accepted values",
        Text::Edit {
            from: "\"psn-hdd\"",
            to: "\"PSN-HDD\"",
            tail: "",
        },
        Want::ParseNamed("psn-hdd"),
    ),
    (
        "a title without distribution",
        Text::Edit {
            from: "distribution = \"psn-hdd\"\n",
            to: "",
            tail: "",
        },
        Want::ParseNamed("missing field `distribution`"),
    ),
    (
        "a [content] block with no files",
        Text::Tail("[content]\nfiles = []\n"),
        Want::ParseNamed("[content] lists no files"),
    ),
    (
        // The backticks matter: the "expected ..." list still names
        // `override_base_env`, and a bare `base` would match inside it.
        "a [content] block with the retired base key",
        Text::Tail("[content]\nbase = \"some/checked-in/dir\"\nfiles = []\n"),
        Want::ParseNamed("unknown field `base`"),
    ),
    (
        "a [content] entry with a misspelled host_path",
        Text::Tail(
            "[content]\nfiles = [\n{ guest_path = \"/foo\", \"host-path\" = \"bar\" },\n]\n",
        ),
        Want::ParseNamed("unknown field `host-path`"),
    ),
    (
        "[rsx] mirror with a first-rsx-write checkpoint",
        Text::Edit {
            from: PROCESS_EXIT,
            to: "kind = \"first-rsx-write\"",
            tail: "[rsx]\nmirror = true\n",
        },
        Want::ParseNamed("incompatible with"),
    ),
    (
        "an [[fs.mounts]] prefix without a leading slash",
        Text::Tail("[[fs.mounts]]\nprefix = \"app_home\"\nhost = \"fx\"\n"),
        Want::ParseNamed("must start with '/'"),
    ),
    (
        "two [[fs.mounts]] entries with one prefix",
        Text::Tail(
            "[[fs.mounts]]\nprefix = \"/app_home\"\nhost = \"fx1\"\n\n\
             [[fs.mounts]]\nprefix = \"/app_home\"\nhost = \"fx2\"\n",
        ),
        Want::ParseNamed("duplicate prefix"),
    ),
    (
        "an [[fs.mounts]] entry with the unknown key host_path",
        Text::Tail("[[fs.mounts]]\nprefix = \"/app_home\"\nhost_path = \"fx\"\n"),
        Want::ParseNamed("unknown field `host_path`"),
    ),
    (
        "a pc checkpoint without a pc value",
        Text::Edit {
            from: PROCESS_EXIT,
            to: "kind = \"pc\"",
            tail: "",
        },
        Want::BadCheckpointPc,
    ),
    (
        "a pc checkpoint with unprefixed hex letters",
        Text::Edit {
            from: PROCESS_EXIT,
            to: "kind = \"pc\"\npc = \"1ce8\"",
            tail: "",
        },
        Want::BadCheckpointPc,
    ),
    (
        "an unknown checkpoint kind",
        Text::Edit {
            from: PROCESS_EXIT,
            to: "kind = \"whatever\"",
            tail: "",
        },
        Want::UnknownCheckpointKind("whatever"),
    ),
    (
        "text that is not TOML",
        Text::Whole("not valid toml at all [[["),
        Want::Parse,
    ),
    (
        // Deleting the `is_table` guard would still reject this, via
        // serde's generic "invalid type" -- so the row has to reach the
        // message, or it passes without the named refusal existing.
        "a scalar cellgov key",
        Text::Whole("cellgov = \"hello\"\n"),
        Want::ParseNamed("must be a table"),
    ),
    (
        "root tables beside a [cellgov] copy of them",
        Text::BothLayouts,
        Want::ParseNamed("ambiguous layout"),
    ),
    (
        // MINIMAL is otherwise complete, so only the typo can be what
        // rejects it -- an incomplete fixture would reject on the
        // missing fields and never reach `deny_unknown_fields`.
        "an unknown key in [title]",
        Text::Edit {
            from: "short_name = \"minimal\"\n",
            to: "short_name = \"minimal\"\nshort-name = \"typo\"\n",
            tail: "",
        },
        Want::ParseNamed("short-name"),
    ),
];

#[test]
fn a_manifest_the_loader_refuses_is_refused_by_name() {
    TitleManifest::load_from_text(MINIMAL, Path::new("minimal.toml"))
        .expect("MINIMAL loads, so each row is refused by its own change");
    assert_eq!(REFUSALS.len(), 17, "a refusal row was added or lost");
    for (case, text, want) in REFUSALS {
        let text = text.render();
        match TitleManifest::load_from_text(&text, Path::new("refused.toml")) {
            Ok(m) => panic!("{case}: loaded, want {want:?}\n{text}\n-> {m:?}"),
            Err(err) => assert!(
                want.matches(&err),
                "{case}: want {want:?}, got {err:?}\n{text}"
            ),
        }
    }
}

/// The optional parts of a manifest a layout row checks.
#[derive(Debug, PartialEq)]
struct Optional {
    rsx_mirror: bool,
    content: Option<ContentManifest>,
    mounts: Vec<MountEntry>,
}

const NOTHING_OPTIONAL: Optional = Optional {
    rsx_mirror: false,
    content: None,
    mounts: Vec::new(),
};

fn entry(guest_path: &str, host_path: &str) -> ContentEntry {
    ContentEntry {
        guest_path: guest_path.to_string(),
        host_path: host_path.to_string(),
    }
}

fn mount(prefix: &str, host: Option<&str>, override_env: Option<&str>) -> MountEntry {
    MountEntry {
        prefix: prefix.to_string(),
        host: host.map(str::to_string),
        override_env: override_env.map(str::to_string),
    }
}

/// A layout row: the case, the tail appended to [`MINIMAL`], and the
/// optional parts that tail must read as.
type Layout = (&'static str, &'static str, fn() -> Optional);

const LAYOUTS: &[Layout] = &[
    (
        // An absent [rsx] is no mirror, an absent [content] is no
        // content provider, and an absent [fs] is no mount.
        "title and checkpoint only",
        "",
        || NOTHING_OPTIONAL,
    ),
    ("[rsx] mirror = true", "[rsx]\nmirror = true\n", || Optional {
        rsx_mirror: true,
        ..NOTHING_OPTIONAL
    }),
    (
        // override_base_env defaults to None when omitted.
        "[content] files without override_base_env",
        "[content]\nfiles = [\n\
         { guest_path = \"/app_home/Data/Resources/first.xml\", host_path = \"first.xml\" },\n\
         { guest_path = \"/app_home/Data/Local/Localization.xml\", host_path = \"Localization.xml\" },\n\
         ]\n",
        || Optional {
            content: Some(ContentManifest {
                override_base_env: None,
                files: vec![
                    entry("/app_home/Data/Resources/first.xml", "first.xml"),
                    entry("/app_home/Data/Local/Localization.xml", "Localization.xml"),
                ],
            }),
            ..NOTHING_OPTIONAL
        },
    ),
    (
        "[content] with override_base_env",
        "[content]\noverride_base_env = \"CELLGOV_NPAA77779_CONTENT_DIR\"\n\
         files = [\n{ guest_path = \"/p\", host_path = \"h.bin\" },\n]\n",
        || Optional {
            content: Some(ContentManifest {
                override_base_env: Some("CELLGOV_NPAA77779_CONTENT_DIR".to_string()),
                files: vec![entry("/p", "h.bin")],
            }),
            ..NOTHING_OPTIONAL
        },
    ),
    (
        "[[fs.mounts]] in declaration order",
        "[[fs.mounts]]\nprefix = \"/dev_hdd0\"\nhost = \"ps3/dev_hdd0\"\n\n\
         [[fs.mounts]]\nprefix = \"/app_home\"\nhost = \"tests/fixtures/flow_assets\"\n\
         override_env = \"CELLGOV_FLOW_APP_HOME\"\n",
        || Optional {
            mounts: vec![
                mount("/dev_hdd0", Some("ps3/dev_hdd0"), None),
                mount(
                    "/app_home",
                    Some("tests/fixtures/flow_assets"),
                    Some("CELLGOV_FLOW_APP_HOME"),
                ),
            ],
            ..NOTHING_OPTIONAL
        },
    ),
    (
        // An omitted host is the EBOOT's directory, decided at boot.
        "an [[fs.mounts]] entry without host",
        "[[fs.mounts]]\nprefix = \"/app_home\"\noverride_env = \"CELLGOV_HOSTLESS_APP_HOME\"\n",
        || Optional {
            mounts: vec![mount(
                "/app_home",
                None,
                Some("CELLGOV_HOSTLESS_APP_HOME"),
            )],
            ..NOTHING_OPTIONAL
        },
    ),
    (
        // No env var to consult: the EBOOT directory is the only
        // choice at boot.
        "an [[fs.mounts]] entry with only a prefix",
        "[[fs.mounts]]\nprefix = \"/app_home\"\n",
        || Optional {
            mounts: vec![mount("/app_home", None, None)],
            ..NOTHING_OPTIONAL
        },
    ),
];

#[test]
fn each_manifest_table_reads_the_same_at_the_root_and_under_cellgov() {
    assert_eq!(LAYOUTS.len(), 7, "a layout row was added or lost");
    for (case, tail, want) in LAYOUTS {
        let root = manifest_with(tail);
        let nested = nest(&root);
        let layouts = [
            ("root", root.clone()),
            ("[cellgov]", nested.clone()),
            (
                "[cellgov] beside the microtest sibling tables",
                format!("{MICROTEST_SIBLINGS}{nested}"),
            ),
        ];
        for (layout, text) in layouts {
            let m = TitleManifest::load_from_text(&text, Path::new("layout.toml"))
                .unwrap_or_else(|e| panic!("{case} in the {layout} layout: {e}\n{text}"));
            assert_eq!(
                (m.content_id.as_str(), m.short_name.as_str(), &m.checkpoint),
                ("NPAA00000", "minimal", &CheckpointTrigger::ProcessExit),
                "{case} in the {layout} layout: title or checkpoint\n{text}"
            );
            let seen = Optional {
                rsx_mirror: m.rsx_mirror(),
                content: m.content,
                mounts: m.mounts,
            };
            assert_eq!(seen, want(), "{case} in the {layout} layout\n{text}");
        }
    }
}
