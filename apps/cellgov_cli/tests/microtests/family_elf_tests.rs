//! The family build against the console: each family case's reference
//! ELF and console relink are byte for byte the programs its capture
//! records, so each case's run on the console is the run of its own ELF.
//! Each reference ELF also holds the words of its own row.

use cellgov_compare::console_profile::ConsoleProfiles;
use cellgov_compare::hardware_capture::{self, sha256_hex};
use cellgov_testkit::console_cases::parse_table;

/// The bytes of `path`, or a panic that names the family build.
fn built(path: &std::path::Path) -> Vec<u8> {
    std::fs::read(path).unwrap_or_else(|e| {
        panic!(
            "{}: {e}\nthe microtests feature declares the microtest tree built; build the \
             family with its build.sh",
            path.display()
        )
    })
}

/// Whether `elf` holds `words` back to back, big-endian.
fn holds_words(elf: &[u8], words: &[u32]) -> bool {
    let needle: Vec<u8> = words.iter().flat_map(|w| w.to_be_bytes()).collect();
    elf.windows(needle.len()).any(|window| window == needle)
}

#[test]
fn every_family_case_elf_is_the_program_its_capture_ran() {
    let suite = cellgov_micro_suite::micro_suite!();
    let profiles =
        ConsoleProfiles::load(&suite.profiles_path()).expect("the tracked profiles load");
    let cases: Vec<_> = suite
        .microtests()
        .unwrap_or_else(|e| panic!("{e}"))
        .into_iter()
        .filter(|entry| entry.row.is_some())
        .collect();
    assert!(!cases.is_empty(), "the suite holds no family case");
    let mut problems = Vec::new();
    let mut compared = 0usize;
    for case in &cases {
        let build = case.build_dir();
        let reference = built(&build.join(format!("{}.elf", case.id)));
        let relink = built(&build.join("ps3").join(format!("{}.elf", case.id)));
        let text = case.case_table().unwrap_or_else(|e| panic!("{e}"));
        let table = parse_table(&text).unwrap_or_else(|e| panic!("{}: {e}", case.id));
        if !holds_words(&reference, &table[0].words) {
            problems.push(format!(
                "{}: the ELF does not hold its row's words",
                case.id
            ));
        }
        let Some(capture) = suite
            .reference_capture_dir(&case.id)
            .unwrap_or_else(|e| panic!("{e}"))
        else {
            continue;
        };
        let artifacts = hardware_capture::load(&capture, &profiles)
            .unwrap_or_else(|e| panic!("{}: {e}", capture.display()))
            .provenance
            .artifacts;
        compared += 1;
        if sha256_hex(&reference) != artifacts.reference_elf_sha256 {
            problems.push(format!(
                "{}: the reference ELF is not the captured one",
                case.id
            ));
        }
        if sha256_hex(&relink) != artifacts.ps3_elf_sha256 {
            problems.push(format!(
                "{}: the console relink is not the captured one",
                case.id
            ));
        }
    }
    assert!(compared > 0, "no family case has a capture to compare");
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}
