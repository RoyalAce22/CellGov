//! Convention guard: every PPU microtest writes its result frame through
//! the one shared writer, `cgov_write_frame` in `support/common/cgov_out.h`.
//!
//! The frame format is the contract between a probe and both readers of
//! its output. A probe source under `<test>/ppu/` that holds one of these
//! marks writes the frame itself, and the guard refuses it:
//!
//! - the identifier `CGOV_MAGIC`;
//! - the character literals `'C', 'G', 'O', 'V'` in sequence, or the
//!   string literal `"CGOV"`;
//! - the identifier `sysTtyWrite`, the TTY half of a frame writer.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

/// The shared header, relative to the suite directory.
const HEADER: &str = "support/common/cgov_out.h";

/// The definition the header must hold.
const SHARED_WRITER: &str = "cgov_write_frame(const volatile void *payload,";

/// Floor on the probe sources the guard reads. A walk that finds fewer is
/// broken.
const MIN_SOURCES: usize = 400;

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// Whether `src` holds `ident` as a whole identifier.
fn has_ident(src: &str, ident: &str) -> bool {
    let bytes = src.as_bytes();
    src.match_indices(ident).any(|(at, _)| {
        let before = at.checked_sub(1).map(|i| bytes[i]);
        let after = bytes.get(at + ident.len()).copied();
        !before.is_some_and(is_ident_byte) && !after.is_some_and(is_ident_byte)
    })
}

/// The marks of an own frame writer that `src` holds, in a fixed order.
fn frame_writer_marks(src: &str) -> Vec<&'static str> {
    let squeezed: String = src.chars().filter(|c| !c.is_whitespace()).collect();
    let mut marks = Vec::new();
    if has_ident(src, "CGOV_MAGIC") {
        marks.push("CGOV_MAGIC");
    }
    if squeezed.contains("'C','G','O','V'") {
        marks.push("'C', 'G', 'O', 'V'");
    }
    if src.contains("\"CGOV\"") {
        marks.push("\"CGOV\"");
    }
    if has_ident(src, "sysTtyWrite") {
        marks.push("sysTtyWrite");
    }
    marks
}

/// Whether `path` is a probe source: C, a header a probe includes (such
/// as `cases.h`), or assembly the build links in (such as `entry_crt0.S`).
fn is_probe_source(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| matches!(ext, "c" | "h" | "S"))
}

/// Every probe source under `<dir>/ppu/` of each microtest, a family's
/// directory once.
fn probe_sources(suite: &cellgov_micro_suite::MicroSuite) -> Vec<PathBuf> {
    let dirs: BTreeSet<PathBuf> = suite
        .microtests()
        .unwrap_or_else(|e| panic!("{e}"))
        .into_iter()
        .map(|entry| entry.dir.join("ppu"))
        .filter(|ppu| ppu.is_dir())
        .collect();
    let mut sources = Vec::new();
    for ppu in &dirs {
        let entries =
            fs::read_dir(ppu).unwrap_or_else(|e| panic!("cannot read {}: {e}", ppu.display()));
        for entry in entries {
            let path = entry
                .unwrap_or_else(|e| panic!("cannot read an entry under {}: {e}", ppu.display()))
                .path();
            if is_probe_source(&path) {
                sources.push(path);
            }
        }
    }
    sources.sort();
    sources
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
}

#[test]
fn no_probe_source_writes_its_own_result_frame() {
    let suite = cellgov_micro_suite::micro_suite!();
    let header = suite.dir().join(HEADER);
    assert!(
        read(&header).contains(SHARED_WRITER),
        "{} does not define the shared frame writer",
        header.display()
    );
    let sources = probe_sources(&suite);
    assert!(
        sources.len() >= MIN_SOURCES,
        "only {} probe sources found under {}",
        sources.len(),
        suite.dir().display()
    );
    let problems: Vec<String> = sources
        .iter()
        .filter_map(|path| {
            let marks = frame_writer_marks(&read(path));
            (!marks.is_empty()).then(|| format!("  {}: {}", path.display(), marks.join(", ")))
        })
        .collect();
    assert!(
        problems.is_empty(),
        "probe sources that write their own frame instead of calling cgov_write_frame:\n{}",
        problems.join("\n")
    );
}

#[test]
fn a_header_or_assembly_file_beside_a_probe_is_a_probe_source() {
    for name in ["t/ppu/main.c", "t/ppu/cases.h", "t/ppu/entry_crt0.S"] {
        assert!(is_probe_source(Path::new(name)), "{name}");
    }
    for name in ["t/ppu/Makefile", "t/ppu/main.o", "t/ppu/README.md"] {
        assert!(!is_probe_source(Path::new(name)), "{name}");
    }
}

#[test]
fn frame_writer_marks_names_each_refused_shape() {
    let src = "static const char CGOV_MAGIC[4] = { 'C', 'G', 'O',\n 'V' };\n\
               static const char tag[] = \"CGOV\";\n\
               void f(void) { sysTtyWrite(0, tag, 4, &w); }\n";
    assert_eq!(
        frame_writer_marks(src),
        [
            "CGOV_MAGIC",
            "'C', 'G', 'O', 'V'",
            "\"CGOV\"",
            "sysTtyWrite"
        ]
    );
}

#[test]
fn frame_writer_marks_passes_a_probe_that_calls_the_shared_writer() {
    let src = "/* The CGOV frame goes out through the shared writer. */\n\
               #define CGOV_MAGIC_WORDS 2\n\
               int main(void) { cgov_write_frame(out, sizeof(out)); return 0; }\n";
    assert_eq!(frame_writer_marks(src), Vec::<&str>::new());
}

#[test]
fn frame_writer_marks_passes_longer_identifiers_and_a_partial_tag() {
    let src = "int MY_CGOV_MAGIC = 1;\n\
               void g(void) { xsysTtyWrite(); sysTtyWriteAll(); }\n\
               static const char t[] = { 'C', 'G', 'O' };\n";
    assert_eq!(frame_writer_marks(src), Vec::<&str>::new());
}
