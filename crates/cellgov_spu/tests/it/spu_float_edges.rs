//! The `spu_float_edges` microtest's cases run on CellGov's SPU in the gate.
//!
//! `tests/micro/spu/spu_float_edges/cases.tsv` is the one source: each case's
//! instructions, inputs and expected `$3` and FPSCR. This test assembles
//! each case, runs `fscrwr`, the case and `fscrrd` on a fresh SPU state,
//! and compares. Under `CELLGOV_REGENERATE=1`, the drift test of the
//! SPU program the hardware and RPCS3 runs build from writes it, and
//! the capture test fills the expected columns with the console's
//! answers and marks each row `measured`.

use cellgov_event::UnitId;
use cellgov_ps3_abi::hw::spu_isa::{
    row_named, SpuForm, SPU_OPCODE_MAP, TO_FLOAT_SCALE_BIAS, TO_INTEGER_SCALE_BIAS,
};
use cellgov_spu::exec::{execute, SpuStepOutcome};
use cellgov_spu::state::SpuState;

/// The microtest whose cases this file runs.
const PROBE: &str = "spu_float_edges";

/// The case table's file name under the microtest's directory.
const CASES: &str = "cases.tsv";

/// The path of `file` under the microtest's directory.
fn microtest_file(file: &str) -> std::path::PathBuf {
    cellgov_micro_suite::microtest_dir!(PROBE).join(file)
}

/// The register the harness writes the FPSCR from and reads it into.
const FPSCR_IN: u32 = 20;
const FPSCR_OUT: u32 = 21;

struct Case {
    name: String,
    asm: Vec<String>,
    fpscr: u128,
    inputs: [u128; 4],
    expect: Option<(u128, u128)>,
    source: String,
}

fn parse_value(field: &str) -> u128 {
    u128::from_str_radix(&field.replace('_', ""), 16).unwrap_or_else(|e| panic!("{field}: {e}"))
}

fn format_value(value: u128) -> String {
    let hex = format!("{value:032x}");
    [0, 8, 16, 24].map(|i| &hex[i..i + 8]).join("_")
}

fn read_cases(text: &str) -> Vec<Case> {
    text.lines()
        .filter(|line| !line.starts_with('#') && !line.starts_with("case\t") && !line.is_empty())
        .map(|line| {
            let f: Vec<&str> = line.split('\t').collect();
            assert_eq!(f.len(), 10, "{line}");
            let expect = (f[7] != "?").then(|| (parse_value(f[7]), parse_value(f[8])));
            Case {
                name: f[0].to_string(),
                asm: f[1].split(';').map(|s| s.trim().to_string()).collect(),
                fpscr: parse_value(f[2]),
                inputs: [f[3], f[4], f[5], f[6]].map(parse_value),
                expect,
                source: f[9].to_string(),
            }
        })
        .collect()
}

fn register(operand: &str) -> u32 {
    operand
        .strip_prefix('$')
        .and_then(|n| n.parse().ok())
        .filter(|n: &u32| *n < 128)
        .unwrap_or_else(|| panic!("{operand} is not a register"))
}

fn immediate(operand: &str) -> u32 {
    match operand.strip_prefix("0x") {
        Some(hex) => u32::from_str_radix(hex, 16),
        None => operand.parse(),
    }
    .unwrap_or_else(|e| panic!("{operand}: {e}"))
}

/// Encodes one instruction in SPU assembler syntax.
///
/// [SPU-ISA p:28 s:2.3] RR, RRR; [SPU-ISA p:29 s:2.3] RI16; [SPU-ISA p:220 s:9] RI8, whose assembler operand is the scale.
fn assemble(line: &str) -> u32 {
    let (mnemonic, operands) = line.split_once(' ').unwrap_or((line, ""));
    let ops: Vec<&str> = operands
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    let row = &SPU_OPCODE_MAP[row_named(mnemonic).unwrap_or_else(|| panic!("{mnemonic}"))];
    let base = row.canonical_word();
    match (row.form, mnemonic, ops.as_slice()) {
        (SpuForm::Rr, "fscrwr", [ra]) => base | register(ra) << 7,
        (SpuForm::Rr, _, [rt]) => base | register(rt),
        (SpuForm::Rr, _, [rt, ra]) => base | register(ra) << 7 | register(rt),
        (SpuForm::Rr, _, [rt, ra, rb]) => {
            base | register(rb) << 14 | register(ra) << 7 | register(rt)
        }
        (SpuForm::Rrr, _, [rt, ra, rb, rc]) => {
            base | register(rt) << 21 | register(rb) << 14 | register(ra) << 7 | register(rc)
        }
        (SpuForm::Ri8, _, [rt, ra, scale]) => {
            let bias = if mnemonic.starts_with("cf") {
                TO_INTEGER_SCALE_BIAS
            } else {
                TO_FLOAT_SCALE_BIAS
            };
            let scale = immediate(scale);
            // [SPU-ISA p:220 s:9] a scale outside 0 to 127 gives an undefined result.
            assert!(scale <= 127, "{line}: scale {scale} is outside 0..=127");
            let i8 = u32::from(bias) - scale;
            base | i8 << 14 | register(ra) << 7 | register(rt)
        }
        (SpuForm::Ri16, _, [rt, imm]) => {
            let imm = immediate(imm);
            assert!(imm <= 0xFFFF, "{line}: {imm:#x} does not fit I16");
            base | imm << 7 | register(rt)
        }
        _ => panic!("cannot assemble {line}"),
    }
}

fn step(state: &mut SpuState, line: &str) {
    let insn =
        cellgov_spu::decode::decode(assemble(line)).unwrap_or_else(|e| panic!("{line}: {e}"));
    assert_eq!(
        execute(&insn, state, UnitId::new(0)),
        SpuStepOutcome::Continue,
        "{line}"
    );
}

/// Runs one case the way the microtest does: the FPSCR written, the case,
/// the FPSCR read; returns `$3` and the FPSCR read back.
fn run(case: &Case) -> (u128, u128) {
    let mut state = SpuState::new();
    for (register, value) in (3..).zip(case.inputs) {
        state.set_reg(register, value.to_be_bytes());
    }
    state.set_reg(FPSCR_IN as usize, case.fpscr.to_be_bytes());
    step(&mut state, &format!("fscrwr ${FPSCR_IN}"));
    for line in &case.asm {
        step(&mut state, line);
    }
    step(&mut state, &format!("fscrrd ${FPSCR_OUT}"));
    (
        u128::from_be_bytes(state.regs[3]),
        u128::from_be_bytes(state.regs[FPSCR_OUT as usize]),
    )
}

/// CellGov's differences from the measured results, each a CellGov
/// defect with the issue that owns it.
const DEFECTS: &str = "defects.tsv";

/// `defects.tsv`'s rows: CellGov's own value, keyed by case and field.
fn read_defects() -> std::collections::BTreeMap<(String, String), String> {
    let text = std::fs::read_to_string(microtest_file(DEFECTS)).expect("defects.tsv");
    let mut rows = std::collections::BTreeMap::new();
    for line in text
        .lines()
        .filter(|l| !l.starts_with('#') && !l.starts_with("case\t") && !l.is_empty())
    {
        let fields: Vec<&str> = line.split('\t').collect();
        assert_eq!(fields.len(), 6, "{line}");
        assert_eq!(fields[3], "cellgov-defect", "{line}");
        assert!(fields[4].starts_with('#'), "{line} names no issue");
        rows.insert(
            (fields[0].to_string(), fields[1].to_string()),
            fields[2].to_string(),
        );
    }
    rows
}

/// CellGov answers what `cases.tsv` expects, `$3` and the FPSCR both,
/// for every case but those `defects.tsv` lists, and each of those
/// still differs with the value the row records.
#[test]
fn every_case_matches_its_expected_result_or_names_its_defect() {
    let cases = read_cases(&std::fs::read_to_string(microtest_file(CASES)).expect("cases.tsv"));
    assert!(cases.len() >= 20, "{} cases", cases.len());
    let mut found = std::collections::BTreeSet::new();
    for case in &cases {
        let (want_r3, want_fpscr) = case.expect.unwrap_or_else(|| {
            panic!(
                "{} has no expected result; capture it on the console, then run \
                 hardware_capture_agrees_with_every_measured_row under CELLGOV_REGENERATE=1",
                case.name
            )
        });
        let (r3, fpscr) = run(case);
        for (field, got, want) in [("r3", r3, want_r3), ("fpscr", fpscr, want_fpscr)] {
            if got != want {
                found.insert(format!("{}\t{field}\t{}", case.name, format_value(got)));
            }
        }
    }
    let listed: std::collections::BTreeSet<String> = read_defects()
        .into_iter()
        .map(|((case, field), cellgov)| format!("{case}\t{field}\t{cellgov}"))
        .collect();
    let unlisted: Vec<&String> = found.difference(&listed).collect();
    let stale: Vec<&String> = listed.difference(&found).collect();
    assert!(
        unlisted.is_empty() && stale.is_empty(),
        "CellGov differences with no row in defects.tsv:\n{}\n\
         rows that no longer differ:\n{}",
        unlisted
            .iter()
            .map(|s| s.as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        stale
            .iter()
            .map(|s| s.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    );
}

/// The SPU program: per case, the inputs loaded, the FPSCR written, the
/// case run, and `$3` and the FPSCR stored to `results`.
fn program(cases: &[Case]) -> String {
    let mut data = String::new();
    let mut text = String::new();
    for (index, case) in cases.iter().enumerate() {
        let input = index * 80;
        let output = index * 32;
        data.push_str(&format!("\t# {}\n", case.name));
        for value in case.inputs.iter().chain([&case.fpscr]) {
            let words: Vec<String> = (0..4)
                .map(|i| format!("0x{:08x}", (value >> (96 - 32 * i)) as u32))
                .collect();
            data.push_str(&format!("\t.long {}\n", words.join(",")));
        }
        text.push_str(&format!("\t# {}\n", case.name));
        for register in 3..7 {
            text.push_str(&format!(
                "\tlqa ${register},inputs+{}\n",
                input + (register - 3) * 16
            ));
        }
        text.push_str(&format!("\tlqa ${FPSCR_IN},inputs+{}\n", input + 64));
        text.push_str(&format!("\tfscrwr ${FPSCR_IN}\n"));
        for line in &case.asm {
            text.push_str(&format!("\t{line}\n"));
        }
        text.push_str(&format!("\tfscrrd ${FPSCR_OUT}\n"));
        text.push_str(&format!("\tstqa $3,results+{output}\n"));
        text.push_str(&format!("\tstqa ${FPSCR_OUT},results+{}\n", output + 16));
    }
    format!(
        "# Generated from ../cases.tsv by the_generated_program_matches_cases_tsv in\n\
         # crates/cellgov_spu/tests/it/spu_float_edges.rs. Do not edit.\n\
         \t.data\n\t.align 4\ninputs:\n{data}\
         \t.align 4\n\t.global results\nresults:\n\t.space {}\n\
         \t.text\n\t.align 3\n\t.global run_cases\nrun_cases:\n{text}\tbi $0\n",
        cases.len() * 32
    )
}

/// The generated program and header the microtest builds from, by path.
fn generated(cases: &[Case]) -> [(std::path::PathBuf, String); 2] {
    [
        (microtest_file("spu/cases.S"), program(cases)),
        (
            microtest_file("cases.h"),
            format!(
                "/* Generated from cases.tsv. Do not edit. */\n#define CASE_COUNT {}\n#define RESULT_BYTES {}\n",
                cases.len(),
                cases.len() * 32
            ),
        ),
    ]
}

/// `spu/cases.S` and `cases.h` are the rendering of `cases.tsv`.
/// `CELLGOV_REGENERATE=1` writes them instead.
#[test]
fn the_generated_program_matches_cases_tsv() {
    let cases = read_cases(&std::fs::read_to_string(microtest_file(CASES)).expect("cases.tsv"));
    for (path, text) in generated(&cases) {
        if cellgov_testkit::regenerate::write_if_asked(&path, &text) {
            continue;
        }
        let committed = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
            .replace("\r\n", "\n");
        assert!(
            committed == text,
            "{} is stale; run `CELLGOV_REGENERATE=1 cargo test -p cellgov_spu --test it \
             the_generated_program_matches_cases_tsv`",
            path.display()
        );
    }
}

/// The built program, run on CellGov's SPU from `main`, DMAs out exactly
/// the table's expected results.
#[test]
#[cfg_attr(
    not(feature = "spu-microtests"),
    ignore = "needs the built microtest (tests/micro/*/*/build.sh); CI's microtests job runs it with --features spu-microtests"
)]
fn the_built_program_stores_every_expected_result() {
    use cellgov_exec::{ExecutionContext, ExecutionUnit, YieldReason};
    use cellgov_time::Budget;

    let cases = read_cases(&std::fs::read_to_string(microtest_file(CASES)).expect("cases.tsv"));
    let path = microtest_file("build/spu_main.elf");
    let elf = std::fs::read(&path).unwrap_or_else(|e| {
        panic!(
            "{}: {e}; build it with the microtest's build.sh",
            path.display()
        )
    });
    let mut unit = cellgov_spu::SpuExecutionUnit::new(UnitId::new(1));
    cellgov_spu::loader::load_spu_elf(&elf, unit.state_mut()).expect("loads");
    // main(speid, argp, envp): the stack in $1 and the result EA in $4.
    let result_ea: u32 = 0x1_0000;
    unit.state_mut().pc = 0x80;
    unit.state_mut().set_reg_word_splat(1, 0x3FFF0);
    unit.state_mut().set_reg_word_splat(4, result_ea);
    let mem = cellgov_mem::GuestMemory::new(0x2_0000);
    let ctx = ExecutionContext::new(&mem);
    // A direct loop has no DMA queue, so a put completes before the next
    // step and reads its local-store source then.
    let mut payload = None;
    for _ in 0..1_000 {
        let mut step = Vec::new();
        let result = unit.run_until_yield(Budget::new(100_000), &ctx, &mut step);
        for effect in &step {
            if let cellgov_effects::Effect::DmaEnqueue { request, .. } = effect {
                if request.destination().start().raw() == u64::from(result_ea) {
                    let source = request.source();
                    payload = unit
                        .read_local_store(source.start().raw() as u32, source.length() as u32)
                        .ok();
                }
            }
        }
        match result.yield_reason {
            YieldReason::Finished => break,
            YieldReason::DmaSubmitted | YieldReason::BudgetExhausted | YieldReason::DmaWait => {}
            other => panic!("unexpected yield {other:?}: {:?}", result.fault),
        }
    }
    let payload = payload.expect("the results DMA put");
    // A field defects.tsv lists holds CellGov's recorded value, not the
    // console's.
    let defects = read_defects();
    for (index, case) in cases.iter().enumerate() {
        let (want_r3, want_fpscr) = case.expect.expect("expected results");
        let at = |offset: usize| {
            u128::from_be_bytes(payload[offset..offset + 16].try_into().expect("16 bytes"))
        };
        let want = |field: &str, measured: u128| {
            defects
                .get(&(case.name.to_string(), field.to_string()))
                .cloned()
                .unwrap_or_else(|| format_value(measured))
        };
        assert_eq!(
            (
                format_value(at(index * 32)),
                format_value(at(index * 32 + 16))
            ),
            (want("r3", want_r3), want("fpscr", want_fpscr)),
            "{}",
            case.name
        );
    }
}

/// The `source` prefix of a row whose expected columns came from the
/// console capture of the built program, naming the capture directory under
/// the microtest: the reference profile's.
fn measured() -> String {
    let reference = cellgov_micro_suite::micro_suite!()
        .reference_profile()
        .expect("the tracked profiles load");
    format!("measured {}/{reference}", cellgov_micro_suite::CAPTURE_DIR)
}

/// Per case, `$3` and the FPSCR, from a 32-bytes-per-case payload.
fn case_results(payload: &[u8]) -> Vec<(u128, u128)> {
    payload
        .chunks(32)
        .map(|case| {
            let quad =
                |at: usize| u128::from_be_bytes(case[at..at + 16].try_into().expect("16 bytes"));
            (quad(0), quad(16))
        })
        .collect()
}

/// Per case, the console's `$3` and FPSCR from the capture of the built
/// program, a retail PS3's own answer for every case: one entry per row of
/// `cases`. It is `None` when the probe has no capture under the reference
/// profile and `ps3_gaps.tsv` names it as a gap. A probe with neither is a
/// failure.
fn console_results(cases: &[Case]) -> Option<Vec<(u128, u128)>> {
    let Some(path) = cellgov_micro_suite::reference_capture!(PROBE, "observation.json") else {
        let gaps = cellgov_micro_suite::micro_suite!()
            .dir()
            .join("ps3_gaps.tsv");
        let text =
            std::fs::read_to_string(&gaps).unwrap_or_else(|e| panic!("{}: {e}", gaps.display()));
        assert!(
            text.lines()
                .skip(1)
                .any(|row| row.split('\t').next() == Some(PROBE)),
            "{PROBE}: no capture under the reference profile and no row in ps3_gaps.tsv"
        );
        return None;
    };
    let observation = cellgov_compare::baseline::load(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let console = case_results(&observation.memory_regions[0].data);
    assert_eq!(console.len(), cases.len(), "the capture holds every case");
    Some(console)
}

/// Every row is `measured`, now that a capture exists: it holds the
/// console's own answer, `$3` and the FPSCR both, and cites the capture
/// it came from. `CELLGOV_REGENERATE=1` writes those columns from the
/// capture instead.
#[test]
fn hardware_capture_agrees_with_every_measured_row() {
    let text = std::fs::read_to_string(microtest_file(CASES)).expect("cases.tsv");
    let cases = read_cases(&text);
    let Some(console) = console_results(&cases) else {
        return;
    };
    if cellgov_testkit::regenerate::write_if_asked(&microtest_file(CASES), adopted(&text, &console))
    {
        return;
    }
    let measured = measured();
    for (case, &(r3, fpscr)) in cases.iter().zip(&console) {
        assert!(
            case.source.starts_with(&measured),
            "{}: every row is measured on the capture ({measured}): {}",
            case.name,
            case.source
        );
        let (want_r3, want_fpscr) = case.expect.expect("expected results");
        assert_eq!(
            (format_value(r3), format_value(fpscr)),
            (format_value(want_r3), format_value(want_fpscr)),
            "{}: the row says measured, but the capture answers otherwise",
            case.name
        );
    }
}

/// `cases.tsv` with every row's expected columns from the console
/// capture `console` and its source from `documented` to [`measured`], keeping
/// the citation after it. Copying the console's answer is the measurement,
/// so this is how a row leaves `documented`. A row whose value changes
/// is then either a CellGov defect or an implementation-defined choice
/// the console made.
fn adopted(text: &str, console: &[(u128, u128)]) -> String {
    let measured = measured();
    let mut console = console.iter();
    let mut out = String::new();
    for line in text.lines() {
        if line.starts_with('#') || line.starts_with("case\t") || line.is_empty() {
            out.push_str(line);
        } else {
            let &(r3, fpscr) = console.next().expect("a console result per row");
            let mut fields: Vec<String> = line.split('\t').map(str::to_string).collect();
            fields[7] = format_value(r3);
            fields[8] = format_value(fpscr);
            let cited = fields[9]
                .strip_prefix("documented")
                .or_else(|| fields[9].strip_prefix(measured.as_str()))
                .unwrap_or_else(|| panic!("{}: unknown source {}", fields[0], fields[9]));
            fields[9] = format!("{measured}{cited}");
            out.push_str(&fields.join("\t"));
        }
        out.push('\n');
    }
    out
}

const PEER: &str = "peer.tsv";

/// RPCS3's results for one decoder: per case, `$3` and the FPSCR.
fn rpcs3_results(decoder: &str) -> Vec<(u128, u128)> {
    let path = format!("../../tests/scenario_observations/spu_float_edges/rpcs3_{decoder}.json");
    let observation = cellgov_compare::baseline::load(std::path::Path::new(&path))
        .unwrap_or_else(|e| panic!("{path}: {e}"));
    observation.memory_regions[0]
        .data
        .chunks(32)
        .map(|case| {
            let quad =
                |at: usize| u128::from_be_bytes(case[at..at + 16].try_into().expect("16 bytes"));
            (quad(0), quad(16))
        })
        .collect()
}

/// RPCS3 is a differential peer, not the reference: every case where it
/// disagrees with the expected result has a row in peer.tsv with its
/// class, and every row still disagrees.
///
/// [McKeeman1998 p:101 s:Differential Testing] two implementations can differ and both stay within the documents, so a disagreement is classified, not failed on.
#[test]
fn every_rpcs3_disagreement_is_classified() {
    let cases = read_cases(&std::fs::read_to_string(microtest_file(CASES)).expect("cases.tsv"));
    let mut found = std::collections::BTreeSet::new();
    for decoder in ["interpreter", "llvm"] {
        let peer = rpcs3_results(decoder);
        assert_eq!(peer.len(), cases.len(), "{decoder} holds every case");
        for (case, (r3, fpscr)) in cases.iter().zip(peer) {
            let (want_r3, want_fpscr) = case.expect.expect("expected results");
            for (field, got, want) in [("r3", r3, want_r3), ("fpscr", fpscr, want_fpscr)] {
                if got != want {
                    found.insert(format!(
                        "{}\t{decoder}\t{field}\t{}",
                        case.name,
                        format_value(got)
                    ));
                }
            }
        }
    }
    let text = std::fs::read_to_string(microtest_file(PEER)).expect("peer.tsv");
    let mut listed = std::collections::BTreeSet::new();
    for line in text
        .lines()
        .filter(|l| !l.starts_with('#') && !l.starts_with("case\t") && !l.is_empty())
    {
        let fields: Vec<&str> = line.split('\t').collect();
        assert_eq!(fields.len(), 6, "{line}");
        assert!(
            [
                "peer-inaccuracy",
                "cellgov-defect",
                "implementation-defined"
            ]
            .contains(&fields[4]),
            "{line}"
        );
        listed.insert(fields[..4].join("\t"));
    }
    let unlisted: Vec<&String> = found.difference(&listed).collect();
    let stale: Vec<&String> = listed.difference(&found).collect();
    assert!(
        unlisted.is_empty() && stale.is_empty(),
        "unclassified RPCS3 disagreements:\n{}\nlisted but no longer disagreeing:\n{}",
        unlisted
            .iter()
            .map(|s| s.as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        stale
            .iter()
            .map(|s| s.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    );
}
