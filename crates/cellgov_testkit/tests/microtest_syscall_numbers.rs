//! Drift check: each LV2 system call number in the microtests' shared
//! header, `support/common/cgov_lv2_syscalls.h`, agrees with the Rust tables.
//!
//! The comment above each define names the call and cites the 4.93
//! dispatch-table slot that the number selects. The check requires:
//!
//! - a comment of that form above each define, and no repeated name or
//!   number;
//! - the name that `cellgov_ps3_abi::lv2::syscall` gives the number,
//!   where it holds the number, and otherwise a name that the LV2
//!   archive's name table records at the number;
//! - a cited slot at the 4.93 table base plus eight bytes per number;
//! - a number that the 4.93 census does not classify as absent.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use cellgov_ps3_abi::lv2::census::{lookup, PupCensusClass};
use cellgov_ps3_abi::lv2::syscall::{
    Lv2Syscall, ALL_LV2_SYSCALLS, ALL_LV2_UNSUPPORTED_ROUTED_SYSCALLS,
};

/// The header of system call numbers, relative to the suite directory.
const SYSCALL_HEADER: &str = "support/common/cgov_lv2_syscalls.h";

/// The firmware whose dispatch table the header cites.
const FIRMWARE: &str = "4.93";

/// The firmware tag of each slot citation, after its opening bracket.
const TAG_KEY: &str = "OFW-4.93 lv2_kernel a:";

/// The name the header writes for a number that no source names.
const UNNAMED: &str = "unnamed";

/// Bytes per dispatch-table entry.
const ENTRY_BYTES: u64 = 8;

/// Floor on the defines the check reads. A header that yields fewer is
/// broken.
const MIN_ENTRIES: usize = 100;

/// One define of the header with the facts its comment gives.
#[derive(Debug, PartialEq, Eq)]
struct Entry {
    macro_name: String,
    number: u64,
    lv2_name: String,
    slot: u64,
}

fn parse_hex(text: &str) -> Option<u64> {
    u64::from_str_radix(text.strip_prefix("0x")?, 16).ok()
}

/// Reads the comment above a define, the name and then the slot
/// citation, into the name and the slot.
fn parse_comment(line: &str) -> Option<(String, u64)> {
    let body = line.strip_prefix("/* ")?.strip_suffix(" */")?;
    let (name, citation) = body.split_once(' ')?;
    let slot = citation
        .strip_prefix('[')?
        .strip_prefix(TAG_KEY)?
        .strip_suffix(']')?;
    Some((name.to_string(), parse_hex(slot)?))
}

/// Whether `line` is a `#define` in any spelling the C preprocessor
/// accepts: space before or after the `#`, or a tab after `define`.
fn is_define_directive(line: &str) -> bool {
    line.trim_start()
        .strip_prefix('#')
        .is_some_and(|rest| rest.trim_start().starts_with("define"))
}

/// Reads each `#define <name> <number>` of `src` with the comment on the
/// line above it. The include guard is the one define with no value. The
/// reader refuses a define in another spelling, so no define skips the
/// check.
fn parse_header(src: &str) -> Result<Vec<Entry>, String> {
    let lines: Vec<&str> = src.lines().collect();
    let mut entries = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        let Some(rest) = line.strip_prefix("#define ") else {
            if is_define_directive(line) {
                return Err(format!(
                    "line {}: a define not written as `#define <name> <number>`",
                    index + 1
                ));
            }
            continue;
        };
        let mut words = rest.split_whitespace();
        let macro_name = words.next().unwrap_or_default();
        let Some(value) = words.next() else {
            continue;
        };
        let number = value
            .parse::<u64>()
            .map_err(|_| format!("line {}: {macro_name} has value {value}", index + 1))?;
        let comment = index.checked_sub(1).map_or("", |above| lines[above]);
        let (lv2_name, slot) = parse_comment(comment).ok_or_else(|| {
            format!(
                "line {}: {macro_name} has no name and {TAG_KEY} slot citation above it",
                index + 1
            )
        })?;
        entries.push(Entry {
            macro_name: macro_name.to_string(),
            number,
            lv2_name,
            slot,
        });
    }
    Ok(entries)
}

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("testkit manifest dir is two levels under the workspace root")
        .to_path_buf()
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
}

/// The rows of a TSV table after its header, split into fields.
fn tsv_rows(src: &str) -> Vec<Vec<&str>> {
    src.lines()
        .skip(1)
        .filter(|line| !line.is_empty())
        .map(|line| line.split('\t').collect())
        .collect()
}

/// The source PUP digest of `FIRMWARE`, from the archive's PUP table.
fn firmware_pup(root: &Path) -> String {
    let pup = read(&root.join("docs/lv2/tables/pup.tsv"));
    let rows: Vec<String> = tsv_rows(&pup)
        .into_iter()
        .filter(|row| row.get(1) == Some(&FIRMWARE))
        .map(|row| row[0].to_string())
        .collect();
    assert_eq!(rows.len(), 1, "pup.tsv rows for firmware {FIRMWARE}");
    rows[0].clone()
}

/// The dispatch-table base of the kernel in `pup`, from the archive's
/// kernel table.
fn table_base(root: &Path, pup: &str) -> u64 {
    let kernel = read(&root.join("docs/lv2/tables/kernel.tsv"));
    let bases: Vec<u64> = tsv_rows(&kernel)
        .into_iter()
        .filter(|row| row.first() == Some(&pup))
        .map(|row| parse_hex(row[2]).expect("kernel.tsv table_base is 0x hexadecimal"))
        .collect();
    assert_eq!(bases.len(), 1, "kernel.tsv rows for PUP {pup}");
    bases[0]
}

fn digest(hex: &str) -> [u8; 32] {
    let mut out = [0u8; 32];
    assert_eq!(hex.len(), 64, "PUP digest {hex}");
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).expect("PUP digest is hexadecimal");
    }
    out
}

/// The `cellgov_ps3_abi` entry for `number`, from either syscall list.
fn abi_entry(number: u64) -> Option<&'static Lv2Syscall> {
    ALL_LV2_SYSCALLS
        .iter()
        .chain(ALL_LV2_UNSUPPORTED_ROUTED_SYSCALLS)
        .find(|entry| entry.number == number)
}

/// The archive facts of `FIRMWARE` that the check compares each define with.
struct Tables {
    /// The dispatch-table base of the kernel.
    base: u64,
    /// The source PUP digest, the key of the census.
    pup_digest: [u8; 32],
    /// Every `(number, name)` pair of the archive's name table.
    archive_names: BTreeSet<(u64, String)>,
}

fn load_tables(root: &Path) -> Tables {
    let pup = firmware_pup(root);
    let names = read(&root.join("docs/lv2/tables/name.tsv"));
    Tables {
        base: table_base(root, &pup),
        pup_digest: digest(&pup),
        archive_names: tsv_rows(&names)
            .into_iter()
            .map(|row| {
                (
                    row[0].parse().expect("name.tsv ordinal"),
                    row[2].to_string(),
                )
            })
            .collect(),
    }
}

/// The disagreements between `entries` and the LV2 tables.
fn entry_problems(entries: &[Entry], tables: &Tables) -> Vec<String> {
    let mut macros = BTreeSet::new();
    let mut numbers = BTreeSet::new();
    let mut problems = Vec::new();
    for entry in entries {
        let at = format!("{} {}", entry.macro_name, entry.number);
        if !macros.insert(entry.macro_name.as_str()) {
            problems.push(format!("{at}: the name repeats"));
        }
        if !numbers.insert(entry.number) {
            problems.push(format!("{at}: the number repeats"));
        }
        let expected_name = match abi_entry(entry.number) {
            Some(abi) => abi.name.unwrap_or(UNNAMED).to_string(),
            None if tables
                .archive_names
                .contains(&(entry.number, entry.lv2_name.clone())) =>
            {
                entry.lv2_name.clone()
            }
            None => format!("a name.tsv name at {}", entry.number),
        };
        if entry.lv2_name != expected_name {
            problems.push(format!(
                "{at}: named {}, expected {expected_name}",
                entry.lv2_name
            ));
        }
        let slot = tables.base + ENTRY_BYTES * entry.number;
        if entry.slot != slot {
            problems.push(format!("{at}: cites {:#X}, expected {slot:#X}", entry.slot));
        }
        let class = lookup(
            &tables.pup_digest,
            usize::try_from(entry.number).expect("number fits usize"),
        );
        if !matches!(class, PupCensusClass::Implemented | PupCensusClass::Stub) {
            problems.push(format!("{at}: the {FIRMWARE} census class is {class:?}"));
        }
    }
    problems
}

#[test]
fn every_shared_syscall_number_matches_the_lv2_tables() {
    let suite = cellgov_micro_suite::micro_suite!();
    let entries = parse_header(&read(&suite.dir().join(SYSCALL_HEADER)))
        .unwrap_or_else(|e| panic!("{SYSCALL_HEADER}: {e}"));
    assert!(
        entries.len() >= MIN_ENTRIES,
        "only {} defines found in {SYSCALL_HEADER}",
        entries.len()
    );
    let problems = entry_problems(&entries, &load_tables(&workspace_root()));
    assert!(
        problems.is_empty(),
        "{SYSCALL_HEADER} disagrees with the LV2 tables:\n  {}",
        problems.join("\n  ")
    );
}

/// The define of `sys_timer_usleep` as the header writes it: number 141
/// at the 4.93 dispatch slot `0x8000000000364048`.
fn usleep_entry() -> Entry {
    Entry {
        macro_name: "SYS_TIMER_USLEEP".to_string(),
        number: 141,
        lv2_name: "sys_timer_usleep".to_string(),
        slot: 0x8000_0000_0036_4048,
    }
}

#[test]
fn entry_problems_passes_a_define_that_agrees_with_the_tables() {
    let tables = load_tables(&workspace_root());
    assert_eq!(
        entry_problems(&[usleep_entry()], &tables),
        Vec::<String>::new()
    );
}

#[test]
fn entry_problems_reports_a_repeated_name_and_a_repeated_number() {
    let tables = load_tables(&workspace_root());
    assert_eq!(
        entry_problems(&[usleep_entry(), usleep_entry()], &tables),
        [
            "SYS_TIMER_USLEEP 141: the name repeats",
            "SYS_TIMER_USLEEP 141: the number repeats",
        ]
    );
}

#[test]
fn entry_problems_reports_a_name_the_tables_do_not_give_the_number() {
    let tables = load_tables(&workspace_root());
    let wrong = Entry {
        lv2_name: "sys_timer_sleep".to_string(),
        ..usleep_entry()
    };
    assert_eq!(
        entry_problems(&[wrong], &tables),
        ["SYS_TIMER_USLEEP 141: named sys_timer_sleep, expected sys_timer_usleep"]
    );
    let number = (0..1024)
        .find(|&n| abi_entry(n).is_none())
        .expect("some number is outside the cellgov_ps3_abi lists");
    let invented = Entry {
        macro_name: "SYS_INVENTED".to_string(),
        number,
        lv2_name: "sys_invented_call".to_string(),
        slot: tables.base + ENTRY_BYTES * number,
    };
    assert!(entry_problems(&[invented], &tables).contains(&format!(
        "SYS_INVENTED {number}: named sys_invented_call, expected a name.tsv name at {number}"
    )));
}

#[test]
fn entry_problems_reports_a_slot_one_entry_off() {
    let tables = load_tables(&workspace_root());
    let off = Entry {
        slot: 0x8000_0000_0036_4050,
        ..usleep_entry()
    };
    assert_eq!(
        entry_problems(&[off], &tables),
        ["SYS_TIMER_USLEEP 141: cites 0x8000000000364050, expected 0x8000000000364048"]
    );
}

#[test]
fn entry_problems_reports_a_number_the_census_does_not_call_implemented_or_stub() {
    let tables = load_tables(&workspace_root());
    let (number, class) = (0..4096u64)
        .map(|n| {
            let at = usize::try_from(n).expect("number fits usize");
            (n, lookup(&tables.pup_digest, at))
        })
        .find(|(_, class)| !matches!(class, PupCensusClass::Implemented | PupCensusClass::Stub))
        .expect("the 4.93 census leaves some ordinal neither implemented nor a stub");
    let unclassified = Entry {
        macro_name: "SYS_UNCLASSIFIED".to_string(),
        number,
        lv2_name: UNNAMED.to_string(),
        slot: tables.base + ENTRY_BYTES * number,
    };
    assert!(entry_problems(&[unclassified], &tables).contains(&format!(
        "SYS_UNCLASSIFIED {number}: the {FIRMWARE} census class is {class:?}"
    )));
}

#[test]
fn parse_header_reads_a_define_with_its_cited_name() {
    let src = "#ifndef CGOV_LV2_SYSCALLS_H\n#define CGOV_LV2_SYSCALLS_H\n\
               /* sys_timer_usleep [OFW-4.93 lv2_kernel a:0x8000000000364048] */\n\
               #define SYS_TIMER_USLEEP 141\n#endif\n";
    assert_eq!(
        parse_header(src),
        Ok(vec![Entry {
            macro_name: "SYS_TIMER_USLEEP".to_string(),
            number: 141,
            lv2_name: "sys_timer_usleep".to_string(),
            slot: 0x8000_0000_0036_4048,
        }])
    );
}

#[test]
fn parse_header_refuses_a_define_in_another_spelling() {
    for line in [
        "  #define SYS_TIMER_USLEEP 141",
        "# define SYS_TIMER_USLEEP 141",
        "#define\tSYS_TIMER_USLEEP 141",
    ] {
        let src =
            format!("/* sys_timer_usleep [OFW-4.93 lv2_kernel a:0x8000000000364048] */\n{line}\n");
        assert_eq!(
            parse_header(&src),
            Err("line 2: a define not written as `#define <name> <number>`".to_string()),
            "{line:?}"
        );
    }
}

#[test]
fn parse_header_refuses_a_define_without_its_citation() {
    let src = "/* sys_timer_usleep */\n#define SYS_TIMER_USLEEP 141\n";
    assert_eq!(
        parse_header(src),
        Err(format!(
            "line 2: SYS_TIMER_USLEEP has no name and {TAG_KEY} slot citation above it"
        ))
    );
}

#[test]
fn parse_header_refuses_a_citation_of_another_firmware() {
    let src = "/* sys_timer_usleep [OFW-4.92 lv2_kernel a:0x8000000000364048] */\n\
               #define SYS_TIMER_USLEEP 141\n";
    assert_eq!(
        parse_header(src),
        Err(format!(
            "line 2: SYS_TIMER_USLEEP has no name and {TAG_KEY} slot citation above it"
        ))
    );
}

#[test]
fn parse_header_refuses_a_define_on_the_first_line_and_a_value_that_is_no_number() {
    assert_eq!(
        parse_header("#define SYS_TIMER_USLEEP 141\n"),
        Err(format!(
            "line 1: SYS_TIMER_USLEEP has no name and {TAG_KEY} slot citation above it"
        ))
    );
    let src = "/* sys_timer_usleep [OFW-4.93 lv2_kernel a:0x8000000000364048] */\n\
               #define SYS_TIMER_USLEEP 0x8d\n";
    assert_eq!(
        parse_header(src),
        Err("line 2: SYS_TIMER_USLEEP has value 0x8d".to_string())
    );
}
