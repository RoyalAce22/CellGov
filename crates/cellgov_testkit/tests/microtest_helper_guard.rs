//! Convention guard: a PPU microtest takes its small helpers and its LV2
//! system call numbers from the shared headers in `support/common/`.
//!
//! `support/common/cgov_ppu.h` and `support/common/cgov_lv2.h` hold one body of each
//! helper, and `support/common/cgov_lv2_syscalls.h` holds one define of each
//! system call number. The guard refuses a probe source under
//! `<test>/ppu/` that holds one of these copies:
//!
//! - a definition of `timebase`, `self_tls`, `sc` or `make_thread_param`;
//! - a definition of `put(unsigned slot, u64 v)`, which
//!   `CGOV_DEFINE_PUT(buf)` writes;
//! - a definition of `struct elfv1_opd` or `struct cg_thread_param`;
//! - a `#define` of a name that `support/common/cgov_lv2_syscalls.h` defines.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

/// The header of system call numbers, relative to the suite directory.
const SYSCALL_HEADER: &str = "support/common/cgov_lv2_syscalls.h";

/// The helper functions the shared headers own, whatever the signature.
const SHARED_FUNCTIONS: &[&str] = &["timebase", "self_tls", "sc", "make_thread_param"];

/// The structures the shared headers own.
const SHARED_STRUCTS: &[&str] = &["elfv1_opd", "cg_thread_param"];

/// The parameter lists of the shared `put`, with whitespace removed.
/// A `put` with other parameters is a different helper.
const SHARED_PUT_PARAMS: &[&str] = &["unsignedslot,u64v", "unsignedintslot,u64v"];

/// Floor on the probe sources the guard reads. A walk that finds fewer is
/// broken.
const MIN_SOURCES: usize = 400;

/// Floor on the names the syscall header defines. A header that yields
/// fewer is broken.
const MIN_SYSCALL_NAMES: usize = 100;

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// The offset in `list` of the `)` that closes the `(` before it. A
/// parameter such as `void (*fn)(void)` holds nested pairs, so the first
/// `)` is not always the close.
fn matching_close(list: &str) -> Option<usize> {
    let mut depth = 0usize;
    for (at, b) in list.bytes().enumerate() {
        match b {
            b'(' => depth += 1,
            b')' if depth == 0 => return Some(at),
            b')' => depth -= 1,
            _ => {}
        }
    }
    None
}

/// The parameter lists, whitespace removed, of each definition of the
/// function `name` in `src`. A definition is the identifier, its
/// parenthesized list, and then `{`; a call is never followed by `{`.
fn definitions(src: &str, name: &str) -> Vec<String> {
    let bytes = src.as_bytes();
    let mut found = Vec::new();
    for (at, _) in src.match_indices(name) {
        let before = at.checked_sub(1).map(|i| bytes[i]);
        let end = at + name.len();
        if before.is_some_and(is_ident_byte) || bytes.get(end).is_some_and(|&b| is_ident_byte(b)) {
            continue;
        }
        let rest = src[end..].trim_start();
        let Some(list) = rest.strip_prefix('(') else {
            continue;
        };
        let Some(close) = matching_close(list) else {
            continue;
        };
        if list[close + 1..].trim_start().starts_with('{') {
            found.push(
                list[..close]
                    .chars()
                    .filter(|c| !c.is_whitespace())
                    .collect(),
            );
        }
    }
    found
}

/// The names that the `#define` lines of `src` define, in order.
fn defined_names(src: &str) -> Vec<&str> {
    src.lines()
        .filter_map(|line| {
            let rest = line.trim_start().strip_prefix('#')?.trim_start();
            let rest = rest.strip_prefix("define")?;
            if !rest.starts_with([' ', '\t']) {
                return None;
            }
            let rest = rest.trim_start();
            let len = rest.bytes().take_while(|&b| is_ident_byte(b)).count();
            (len > 0).then(|| &rest[..len])
        })
        .collect()
}

/// The copies of shared helpers and system call numbers that `src`
/// holds, in a fixed order.
fn shared_copies(src: &str, syscall_names: &BTreeSet<&str>) -> Vec<String> {
    let mut copies = Vec::new();
    for name in SHARED_FUNCTIONS {
        if !definitions(src, name).is_empty() {
            copies.push(format!("{name}()"));
        }
    }
    if definitions(src, "put")
        .iter()
        .any(|params| SHARED_PUT_PARAMS.contains(&params.as_str()))
    {
        copies.push("put(unsigned slot, u64 v)".to_string());
    }
    let squeezed: String = src.chars().filter(|c| !c.is_whitespace()).collect();
    for name in SHARED_STRUCTS {
        if squeezed.contains(&format!("struct{name}{{")) {
            copies.push(format!("struct {name}"));
        }
    }
    for name in defined_names(src) {
        if syscall_names.contains(name) {
            copies.push(format!("#define {name}"));
        }
    }
    copies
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
fn no_probe_source_copies_a_shared_helper_or_syscall_number() {
    let suite = cellgov_micro_suite::micro_suite!();
    let header = read(&suite.dir().join(SYSCALL_HEADER));
    let syscall_names: BTreeSet<&str> = defined_names(&header)
        .into_iter()
        .filter(|name| name.starts_with("SYS_"))
        .collect();
    assert!(
        syscall_names.len() >= MIN_SYSCALL_NAMES,
        "only {} system call names found in {SYSCALL_HEADER}",
        syscall_names.len()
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
            let copies = shared_copies(&read(path), &syscall_names);
            (!copies.is_empty()).then(|| format!("  {}: {}", path.display(), copies.join(", ")))
        })
        .collect();
    assert!(
        problems.is_empty(),
        "probe sources that copy a helper or a system call number the support/common/ headers hold:\n{}",
        problems.join("\n")
    );
}

#[test]
fn shared_copies_names_each_refused_shape() {
    let names = BTreeSet::from(["SYS_TIMER_USLEEP"]);
    let src = "#define SYS_TIMER_USLEEP 141\n\
               struct elfv1_opd { unsigned long long code; };\n\
               struct cg_thread_param\n{ unsigned int tls; };\n\
               static inline u64 timebase(void) { return 0; }\n\
               static unsigned int self_tls(void)\n{ return 0; }\n\
               static u64 sc(u64 num, u64 a, u64 b, u64 c, u64 d) { return num; }\n\
               static unsigned long make_thread_param(struct cg_thread_param *p, const void *fn) { return 0; }\n\
               static void put(unsigned slot, u64 v) { out[slot] = v; }\n";
    assert_eq!(
        shared_copies(src, &names),
        [
            "timebase()",
            "self_tls()",
            "sc()",
            "make_thread_param()",
            "put(unsigned slot, u64 v)",
            "struct elfv1_opd",
            "struct cg_thread_param",
            "#define SYS_TIMER_USLEEP",
        ]
    );
}

#[test]
fn shared_copies_passes_calls_uses_and_other_helpers() {
    let names = BTreeSet::from(["SYS_TIMER_USLEEP"]);
    let src = "#define SYS_SYNC_FIFO 1\n\
               #define SYS_TIMER_USLEEP_TICKS 8\n\
               static struct cg_thread_param child_param;\n\
               static inline unsigned long long sync_timebase(void) { return 0; }\n\
               static void put(unsigned int word, unsigned long long v) { result[word] = v; }\n\
               CGOV_DEFINE_PUT(out)\n\
               int main(void) { if (sc(SYS_TIMER_USLEEP, 1, 0, 0, 0) != 0) { put(0, timebase()); } \
               make_thread_param(&child_param, (const void *)main); return (int)self_tls(); }\n";
    assert_eq!(shared_copies(src, &names), Vec::<String>::new());
}

#[test]
fn a_copy_with_a_function_pointer_parameter_is_a_definition() {
    let src =
        "static unsigned long make_thread_param(struct cg_thread_param *p, void (*fn)(void))\n\
               { return 0; }\n";
    assert_eq!(
        shared_copies(src, &BTreeSet::new()),
        ["make_thread_param()"]
    );
}

#[test]
fn a_header_or_assembly_file_beside_a_probe_is_a_probe_source() {
    for name in ["t/ppu/main.c", "t/ppu/cases.h", "t/ppu/entry_crt0.S"] {
        assert!(is_probe_source(Path::new(name)), "{name}");
    }
    assert!(!is_probe_source(Path::new("t/ppu/Makefile")));
}

#[test]
fn shared_copies_names_the_unsigned_int_spelling_of_put() {
    let src = "static void put(unsigned int slot, u64 v) { out[slot] = v; }\n";
    assert_eq!(
        shared_copies(src, &BTreeSet::new()),
        ["put(unsigned slot, u64 v)"]
    );
}

#[test]
fn shared_copies_reads_crlf_sources_and_a_spaced_define() {
    let names = BTreeSet::from(["SYS_TIMER_USLEEP"]);
    let src = "#  define SYS_TIMER_USLEEP 141\r\n\
               static inline u64 timebase(void)\r\n{ return 0; }\r\n";
    assert_eq!(
        shared_copies(src, &names),
        ["timebase()", "#define SYS_TIMER_USLEEP"]
    );
}
