//! README and guide command and configuration claims remain executable.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("CLI manifest is two levels below the workspace root")
        .to_path_buf()
}

/// The documents whose fenced `cellgov` commands must parse: the root
/// README and every guide under `docs/guides/`, in path order.
fn command_documents(root: &Path) -> Vec<PathBuf> {
    let mut guides: Vec<PathBuf> = fs::read_dir(root.join("docs").join("guides"))
        .expect("docs/guides is tracked")
        .map(|entry| entry.expect("a guide directory entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "md"))
        .collect();
    guides.sort();
    let mut documents = vec![root.join("README.md")];
    documents.extend(guides);
    documents
}

fn command_lines(readme: &str) -> Vec<String> {
    let mut in_fence = false;
    let target_command = ["target", "release", "cellgov"].join("/");
    let mut joined = Vec::new();
    let mut pending = String::new();
    for line in readme.lines() {
        if line.trim_start().starts_with("```") {
            assert!(
                pending.is_empty(),
                "a fenced command ends in a continuation: {pending}"
            );
            in_fence = !in_fence;
            continue;
        }
        if !in_fence {
            continue;
        }
        let line = line.split('#').next().unwrap_or_default().trim();
        match line.strip_suffix('\\') {
            Some(head) => {
                pending.push_str(head);
                pending.push(' ');
            }
            None => {
                pending.push_str(line);
                joined.push(std::mem::take(&mut pending));
            }
        }
    }
    joined
        .iter()
        .filter_map(|line| {
            let line = strip_env_assignments(line.trim());
            let command = line
                .strip_prefix(&format!("{target_command} "))
                .or_else(|| line.strip_prefix("cellgov "))
                .or_else(|| line.strip_prefix("cargo run --release -p cellgov_cli -- "))
                .or_else(|| {
                    line.strip_prefix("cargo run --release -p cellgov_cli --features decrypt -- ")
                });
            let runs_cli = line.contains(&target_command)
                || (line.contains("cellgov_cli") && line.contains(" -- "));
            assert!(
                command.is_some() || !runs_cli,
                "a fenced CLI command matches no checked prefix: {line}"
            );
            Some(command?.replace(['<', '>'], ""))
        })
        .collect()
}

/// `line` without its leading `NAME=value` environment assignments.
fn strip_env_assignments(mut line: &str) -> &str {
    while let Some((head, rest)) = line.split_once(' ') {
        let Some((name, _)) = head.split_once('=') else {
            break;
        };
        let is_name = !name.is_empty()
            && name
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_');
        if !is_name {
            break;
        }
        line = rest.trim_start();
    }
    line
}

#[test]
fn command_lines_reads_indented_fences_continuations_and_env_prefixes() {
    let document = r#"Prose before.

```console
cellgov --vfs-root <state> firmware install <pup>.PUP   # a note
```

1. A step:

   ```console
   KEY=<file> target/release/cellgov self decrypt \
     <image> \
     --output <scratch>
   ```

   ```text
   stat -c %s -- '<pup>'
   ```
"#;
    let commands: Vec<String> = command_lines(document)
        .iter()
        .map(|command| command.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect();
    assert_eq!(
        commands,
        [
            "--vfs-root state firmware install pup.PUP",
            "self decrypt image --output scratch",
        ]
    );
}

#[test]
fn readme_and_guide_commands_parse_and_configuration_claims_hold() {
    let root = root();
    let readme = fs::read_to_string(root.join("README.md")).expect("README is tracked");
    let mut commands = Vec::new();
    for document in command_documents(&root) {
        let text = fs::read_to_string(&document).expect("a tracked document");
        for command in command_lines(&text) {
            commands.push((document.clone(), command));
        }
    }
    assert!(
        !commands.is_empty(),
        "README and guide command scan must inspect a command"
    );
    for (document, command) in commands {
        let argv: Vec<&str> = command.split_whitespace().collect();
        let status = Command::new(env!("CARGO_BIN_EXE_cellgov"))
            .args(&argv)
            .arg("--help")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .expect("the built CLI starts");
        assert!(
            status.success(),
            "{} command does not parse: {command}",
            document.display()
        );
    }

    let workspace = fs::read_to_string(root.join("Cargo.toml")).expect("workspace manifest");
    assert!(workspace.contains("rust-version = \"1.89\""));
    assert!(readme.contains("MSRV-1.89"));
    assert!(readme.contains("Rust 1.89 or newer"));
    assert!(readme.contains("A default build contains no decryption"));
    assert!(readme.contains("cargo build --release -p cellgov_cli --features decrypt"));
    assert!(readme.contains("not affiliated with or endorsed by Sony Interactive"));

    let compare = fs::read_to_string(root.join("crates/cellgov_compare/Cargo.toml"))
        .expect("compare manifest");
    assert!(compare.contains("default = [\"rpcs3-runner\"]"));
    let cli = fs::read_to_string(root.join("apps/cellgov_cli/Cargo.toml")).expect("CLI manifest");
    assert!(cli.contains("decrypt = [\"cellgov_install/decrypt\"]"));
    assert!(!cli.contains("default = [\"decrypt\"]"));
}
