//! Convention guard: the facts the root README's legal notice states.
//!
//! The notice says the repository holds no Sony firmware, keys, SDK
//! material or game data, and that the default build contains no
//! decryption. Each test below holds one of those facts, so the notice
//! goes red before it goes false.

mod common;

use cellgov_ps3_abi::format::sce::SCE_MAGIC;
use common::{read, workspace_root};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::process::Command;

/// File extensions of PS3 firmware, executable, package, disc and
/// licence containers. No tracked file carries one.
const CONTAINER_EXTENSIONS: &[&str] = &[
    "edat", "iso", "npdrm", "pkg", "pup", "rap", "sdat", "self", "sfo", "sprx",
];

/// `.gitignore` rules that keep operator inputs out of git:
/// - `vfs/`: installed firmware, titles and the imported key vault;
/// - `/keys/` and `keys.toml`: key vaults anywhere in the tree;
/// - `tools/`: third-party tools and the operator's RPCS3 checkout;
/// - `docs/dev/`: the official documents and lookup notes.
const OPERATOR_INPUT_RULES: &[&str] = &["vfs/", "/keys/", "keys.toml", "tools/", "docs/dev/"];

/// A path under each of [`OPERATOR_INPUT_RULES`] that git must ignore.
/// A later `!` rule that re-includes a directory leaves the rule's text
/// in `.gitignore` and stops it from ignoring anything.
const IGNORED_PROBES: &[&str] = &[
    "docs/dev/probe",
    "keys/probe",
    "keys.toml",
    "sub/keys.toml",
    "tools/probe",
    "vfs/probe",
];

/// The directories of [`OPERATOR_INPUT_RULES`] that `.gitignore` matches
/// at any depth.
///
/// A rule does not untrack a file that `git add -f` added or that was
/// tracked before the rule, so no tracked path may lie under one.
const ANY_DEPTH_INPUT_DIRS: &[&str] = &["tools", "vfs"];

/// The directories of [`OPERATOR_INPUT_RULES`] that `.gitignore` anchors
/// at the root.
const ROOT_INPUT_DIRS: &[&str] = &["docs/dev/", "keys/"];

/// The crates that `cellgov_install`'s `decrypt` feature links.
///
/// `flate2` is no cipher, and `cellgov_cli` links it in each build to compress
/// boot logs. In `cellgov_install`, only decryption needs it.
const CIPHER_CRATES: &[&str] = &["aes", "cbc", "ctr", "hmac", "sha1", "flate2"];

/// The feature items that turn decryption on from another manifest.
const INSTALL_DECRYPT_ITEMS: &[&str] = &["cellgov_install/decrypt", "cellgov_install?/decrypt"];

/// Floor on the tracked-file population, so an empty listing fails.
const MIN_TRACKED_FILES: usize = 1000;

fn tracked_files(root: &Path) -> Vec<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["ls-files", "-z"])
        .output()
        .expect("git runs");
    assert!(output.status.success(), "git ls-files fails");
    String::from_utf8(output.stdout)
        .expect("tracked paths are UTF-8")
        .split('\0')
        .filter(|path| !path.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The tracked paths that are a PS3 container, a key vault, or a file
/// under an operator-input directory.
fn forbidden_paths(paths: &[String]) -> Vec<&str> {
    paths
        .iter()
        .map(String::as_str)
        .filter(|path| {
            let mut components: Vec<&str> = path.split('/').collect();
            let name = components.pop().unwrap_or(path);
            let extension = name
                .rsplit_once('.')
                .map(|(_, ext)| ext.to_ascii_lowercase());
            name.eq_ignore_ascii_case("keys.toml")
                || extension.is_some_and(|ext| CONTAINER_EXTENSIONS.contains(&ext.as_str()))
                || components
                    .iter()
                    .any(|dir| ANY_DEPTH_INPUT_DIRS.contains(dir))
                || ROOT_INPUT_DIRS.iter().any(|dir| path.starts_with(dir))
        })
        .collect()
}

/// Whether a file that opens with `head` is an SCE container (a SELF or
/// an SPRX), whatever its name. A game's `EBOOT.BIN` is one.
fn is_sce_container(head: &[u8]) -> bool {
    head.starts_with(&SCE_MAGIC)
}

/// The tracked paths under `root` whose first bytes are the SCE magic.
fn sce_wrapped_paths<'a>(root: &Path, paths: &'a [String]) -> Vec<&'a str> {
    let head_len = u64::try_from(SCE_MAGIC.len()).expect("the SCE magic is four bytes");
    paths
        .iter()
        .map(String::as_str)
        .filter(|path| {
            let file = root.join(path);
            let mut head = Vec::new();
            File::open(&file)
                .and_then(|f| f.take(head_len).read_to_end(&mut head))
                .unwrap_or_else(|e| panic!("cannot read {}: {e}", file.display()));
            is_sce_container(&head)
        })
        .collect()
}

fn strip_comment(line: &str) -> &str {
    line.split('#').next().unwrap_or(line).trim()
}

/// The `[features]` table of `manifest`: each feature and the items it
/// enables. An array that spans several lines is read to its `]`.
fn features(manifest: &str) -> BTreeMap<String, Vec<String>> {
    let mut table = BTreeMap::new();
    let mut in_features = false;
    let mut pending: Option<(String, String)> = None;
    for raw in manifest.lines() {
        let line = strip_comment(raw);
        let (name, value) = match pending.take() {
            Some((name, mut value)) => {
                value.push_str(line);
                (name, value)
            }
            None if line.starts_with('[') => {
                in_features = line == "[features]";
                continue;
            }
            None if in_features => match line.split_once('=') {
                Some((name, value)) => (name.trim().to_owned(), value.trim().to_owned()),
                None => continue,
            },
            None => continue,
        };
        if !value.contains(']') {
            pending = Some((name, value));
            continue;
        }
        let items = value
            .trim_start_matches('[')
            .trim_end_matches(']')
            .split(',')
            .map(|item| item.trim().trim_matches('"').to_owned())
            .filter(|item| !item.is_empty())
            .collect();
        table.insert(name, items);
    }
    table
}

/// Every feature item the `default` feature of `manifest` reaches,
/// through the features it names in turn.
fn default_closure(manifest: &str) -> BTreeSet<String> {
    let table = features(manifest);
    let mut reached = BTreeSet::new();
    let mut stack = vec!["default".to_owned()];
    while let Some(item) = stack.pop() {
        if let Some(enabled) = table.get(&item) {
            if !reached.contains(&item) {
                stack.extend(enabled.iter().cloned());
            }
        }
        reached.insert(item);
    }
    reached
}

/// Whether a build of `manifest` with its default features turns
/// decryption on: its default features reach `cellgov_install/decrypt`
/// or a cipher crate, or a normal dependency on `cellgov_install` names
/// `decrypt`.
fn enables_decryption_by_default(manifest: &str) -> bool {
    let reaches_decrypt = default_closure(manifest).iter().any(|item| {
        INSTALL_DECRYPT_ITEMS.contains(&item.as_str())
            || item
                .strip_prefix("dep:")
                .is_some_and(|name| CIPHER_CRATES.contains(&name))
    });
    let mut section = "";
    let dependency_names_decrypt = manifest.lines().map(strip_comment).any(|line| {
        if line.starts_with('[') {
            section = line;
            return false;
        }
        let normal = section.contains("dependencies") && !section.contains("dev-dependencies");
        let names_install = section.ends_with("dependencies.cellgov_install]")
            || line.starts_with("cellgov_install");
        normal && names_install && line.contains("decrypt")
    });
    reaches_decrypt || dependency_names_decrypt
}

#[test]
fn the_container_matcher_takes_containers_and_vaults_only() {
    let paths: Vec<String> = [
        "a/PS3UPDAT.PUP",
        "apps/cellgov_install/src/keys/error.rs",
        "b/EBOOT.self",
        "c/keys.toml",
        "d/title.pkg",
        "docs/dev/official_docs/manual.pdf",
        "docs/guides/keys.md",
        "e/notes.md",
        "f/frame.bin",
        "g/pup.tsv",
        "keys/vault.txt",
        "src/tools.rs",
        "tools/vendor/main.cpp",
        "x/vfs/dev_flash/sys.txt",
    ]
    .iter()
    .map(|p| (*p).to_owned())
    .collect();
    assert_eq!(
        forbidden_paths(&paths),
        [
            "a/PS3UPDAT.PUP",
            "b/EBOOT.self",
            "c/keys.toml",
            "d/title.pkg",
            "docs/dev/official_docs/manual.pdf",
            "keys/vault.txt",
            "tools/vendor/main.cpp",
            "x/vfs/dev_flash/sys.txt",
        ]
    );
    let heads: [(&[u8], bool); 4] = [
        (b"\x7fELF", false),
        (b"SC", false),
        (b"SCE\0\0\0\0\x02", true),
        (b"SCEUF\0\0\0", false),
    ];
    for (head, sce) in heads {
        assert_eq!(is_sce_container(head), sce, "head {head:?}");
    }
    let scratch = cellgov_testkit::scratch::scratch_labeled("legal_notice_sce_heads");
    let files: [(&str, &[u8]); 4] = [
        ("a_sce.bin", b"SCE\0\0\0\0\x02payload"),
        ("b_elf.bin", b"\x7fELF payload"),
        ("c_short.bin", b"SC"),
        ("d_empty.bin", b""),
    ];
    for (name, bytes) in files {
        std::fs::write(scratch.join(name), bytes).expect("a scratch file is writable");
    }
    let names: Vec<String> = files.iter().map(|(name, _)| (*name).to_owned()).collect();
    assert_eq!(sce_wrapped_paths(&scratch, &names), ["a_sce.bin"]);
}

#[test]
fn the_decrypt_matcher_follows_default_features_and_dependencies() {
    let manifests: [(&str, &str, bool); 10] = [
        (
            "a default naming a feature that implies decrypt",
            "[features]\ndefault = [\"microtests\"]\nmicrotests = [\"decrypt\"]\n\
             decrypt = [\"cellgov_install/decrypt\"]\n",
            true,
        ),
        (
            "a default reaching a non-cipher dependency",
            "[features]\ndefault = [\"serde\"]\nserde = [\"dep:serde\"]\n",
            false,
        ),
        (
            "a default reaching decrypt through an optional dependency",
            "[features]\ndefault = [\"x\"]\nx = [\"cellgov_install?/decrypt\"]\n",
            true,
        ),
        (
            "a default that reaches no decrypt item",
            "[features]\ndefault = [\"rpcs3-runner\"]\nrpcs3-runner = []\n\
             decrypt = [\"cellgov_install/decrypt\"]\n",
            false,
        ),
        (
            "a dependency table naming decrypt",
            "[dependencies.cellgov_install]\npath = \"../x\"\nfeatures = [\"decrypt\"]\n",
            true,
        ),
        (
            "a dev-dependency naming decrypt",
            "[dev-dependencies]\n\
             cellgov_install = { path = \"../x\", features = [\"decrypt\"] }\n",
            false,
        ),
        (
            "a dev-dependency table naming decrypt",
            "[dev-dependencies.cellgov_install]\npath = \"../x\"\nfeatures = [\"decrypt\"]\n",
            false,
        ),
        (
            "a multi-line default reaching a cipher crate",
            "[features]\ndefault = [\n  \"x\", # the base\n  \"decrypt\",\n]\n\
             decrypt = [\"dep:aes\"]\n",
            true,
        ),
        (
            "a normal dependency naming decrypt",
            "[dependencies]\n\
             cellgov_install = { path = \"../x\", features = [\"decrypt\"] }\n",
            true,
        ),
        (
            "no default feature",
            "[features]\ndecrypt = [\"cellgov_install/decrypt\"]\n",
            false,
        ),
    ];
    for (what, manifest, decrypts) in manifests {
        assert_eq!(enables_decryption_by_default(manifest), decrypts, "{what}");
    }
}

#[test]
fn no_tracked_file_is_a_firmware_game_or_key_container() {
    let root = workspace_root();
    let paths = tracked_files(root);
    assert!(
        paths.len() >= MIN_TRACKED_FILES,
        "git ls-files listed {} files, below the floor of {MIN_TRACKED_FILES}",
        paths.len()
    );
    assert_eq!(forbidden_paths(&paths), Vec::<&str>::new());
    assert_eq!(sce_wrapped_paths(root, &paths), Vec::<&str>::new());
}

#[test]
fn gitignore_keeps_operator_inputs_out_of_git() {
    let gitignore = read(&workspace_root().join(".gitignore"));
    let rules: Vec<&str> = gitignore.lines().map(str::trim).collect();
    let missing: Vec<&str> = OPERATOR_INPUT_RULES
        .iter()
        .copied()
        .filter(|rule| !rules.contains(rule))
        .collect();
    assert_eq!(missing, Vec::<&str>::new());
    let root = workspace_root();
    let leaking: Vec<&str> = IGNORED_PROBES
        .iter()
        .copied()
        .filter(|probe| {
            let status = Command::new("git")
                .arg("-C")
                .arg(root)
                .args(["check-ignore", "-q", "--no-index", "--", probe])
                .status()
                .expect("git runs");
            status.code() != Some(0)
        })
        .collect();
    assert_eq!(leaking, Vec::<&str>::new());
}

#[test]
fn the_default_build_links_no_decryption() {
    let root = workspace_root();
    let manifests: Vec<String> = tracked_files(root)
        .into_iter()
        .filter(|path| path == "Cargo.toml" || path.ends_with("/Cargo.toml"))
        .collect();
    assert!(
        manifests
            .iter()
            .any(|path| path == "apps/cellgov_install/Cargo.toml"),
        "the manifest scan misses cellgov_install: {manifests:?}"
    );
    let decrypting: Vec<&str> = manifests
        .iter()
        .map(String::as_str)
        .filter(|path| enables_decryption_by_default(&read(&root.join(path))))
        .collect();
    assert_eq!(decrypting, Vec::<&str>::new());
    let install = read(&root.join("apps/cellgov_install/Cargo.toml"));
    let mandatory: Vec<&str> = CIPHER_CRATES
        .iter()
        .copied()
        .filter(|name| {
            let line = install
                .lines()
                .find(|line| line.trim_start().starts_with(&format!("{name} =")));
            !line.is_some_and(|line| line.contains("optional = true"))
        })
        .collect();
    assert_eq!(mandatory, Vec::<&str>::new());
}
