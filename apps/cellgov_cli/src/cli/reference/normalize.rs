//! The `docs/cli.md` drift normalizer that the unit gate and the
//! `dev cli-gen` integration gate share.
//!
//! Help strings and two commands switch on the `decrypt` feature, so the
//! committed document cannot be byte-exact in both builds. The normalizer
//! replaces or removes those regions, and the gates still compare every
//! other byte. Add a new feature-gated command to
//! [`FEATURE_COMMAND_HEADINGS`] here, once.

/// Stands in for a region that switches on the `decrypt` feature.
pub const FEATURE_DEPENDENT: &str = "<feature-dependent>";

/// First line of the note that `cli::self_load::SCE_INPUT_USAGE_NOTE`
/// spells one way with `decrypt` and another way without.
pub const SCE_NOTE_HEADING: &str = "SCE-wrapped input:";

/// The `--vfs-root` row, whose description names the key vault only in
/// a build that reads one.
pub const VFS_ROOT_ROW: &str = "| `--vfs-root` |";

/// Headings of the commands that only a `decrypt` build declares.
pub const FEATURE_COMMAND_HEADINGS: &[&str] = &[
    "#### `cellgov dev lv2-extract`",
    "#### `cellgov dev caller-census`",
];

/// The exit-code line that only a `decrypt` build documents.
pub const KERNEL_ONLY_EXIT_LINE: &str =
    "  42  --kernel-only completed, but the PUP yielded no stored kernel";

/// Normalizes line endings and blanks the feature-dependent regions.
pub fn normalize(text: &str) -> String {
    let mut out = String::new();
    let mut in_note = false;
    let mut in_feature_command = false;
    let mut skip_kernel_only_tail = 0u8;
    for line in text.replace("\r\n", "\n").lines() {
        if skip_kernel_only_tail > 0 {
            skip_kernel_only_tail -= 1;
            continue;
        }
        if line == KERNEL_ONLY_EXIT_LINE {
            const PREFIX: &str = "```\nExit codes particular to this command:\n";
            assert!(out.ends_with(PREFIX));
            out.truncate(out.len() - PREFIX.len());
            // Skip the closing fence and the blank line after it. The
            // blank line before the opening fence already remains.
            skip_kernel_only_tail = 2;
            continue;
        }
        if FEATURE_COMMAND_HEADINGS.contains(&line) {
            in_feature_command = true;
            continue;
        }
        if in_feature_command {
            if !line.starts_with("#### `") {
                continue;
            }
            in_feature_command = false;
        }
        if line == SCE_NOTE_HEADING {
            in_note = true;
            out.push_str(FEATURE_DEPENDENT);
            out.push('\n');
            continue;
        }
        // The note's own body is indented; the first unindented line
        // ends it.
        if in_note {
            if line.starts_with("  ") {
                continue;
            }
            in_note = false;
        }
        if line.starts_with(VFS_ROOT_ROW) {
            out.push_str(FEATURE_DEPENDENT);
            out.push('\n');
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}
