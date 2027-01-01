//! Holds the wrappers to the source of `cellgov_ps3_abi`: a table, a constant
//! or a second name that needs an edit of `names.rs` or of a list here fails.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use cellgov_testkit::paths::workspace_root;
use proc_macro2::{Delimiter, TokenStream, TokenTree};

use super::*;

const NAMES: &str = "crates/cellgov_log/src/names.rs";
const THIS: &str = "crates/cellgov_log/src/tests/names_cover_tests.rs";
const ABI: &str = "crates/cellgov_ps3_abi/src";

/// The tables and functions of names that a wrapper shows. The macro
/// `lv2_syscalls!` declares `$syscalls`.
const CONNECTED: &[&str] = &[
    "lv1/call/mod.rs LV1_CALLS",
    "lv1/call/mod.rs UNLISTED_ALIASES",
    "lv1/call/mod.rs lookup",
    "lv2/errno.rs ENTRIES",
    "lv2/errno.rs lookup",
    "lv2/syscall.rs $syscalls",
    "lv2/syscall.rs lookup",
];

/// The tables and functions of names that no wrapper shows, and why.
const NOT_CONNECTED: &[(&str, &str)] = &[
    ("format/dev_flash.rs parse_version_txt", FIRMWARE),
    ("format/pup.rs parse_pup_version_txt", FIRMWARE),
    ("hw/ppu_spr.rs PPU_SPR_MAP", NOT_LOGGED),
    ("hw/ppu_spr.rs spr_row", NOT_LOGGED),
    ("hw/rsx_method.rs memory_method", "a refusal has the words"),
    (
        "hw/spu_area.rs SPU_IMPLEMENTATION_REGISTERS",
        "a refusal has the name",
    ),
    ("hw/spu_isa.rs SPU_OPCODE_MAP", NOT_LOGGED),
    ("hw/spu_isa.rs row_for", NOT_LOGGED),
    (
        "hw/spu_mfc.rs MFC_COMMANDS",
        "a refusal has the opcode alone",
    ),
    ("lv1/address_space.rs GAME_OS_BOOT_VAS_ID", FIRMWARE),
    ("lv1/memory.rs ALLOCATE_MEMORY_WORKERS", FIRMWARE),
    ("lv1/memory.rs GAME_OS_REGION_COUNTER_AT_BOOT", FIRMWARE),
    ("lv1/repository.rs citation", SOURCE),
    ("lv1/repository.rs class", SOURCE),
    (
        "lv1/repository.rs path",
        "a key is four numbers, and a refusal has its path",
    ),
    ("lv1/repository.rs section", SOURCE),
    ("lv1/storage_registration.rs capture", SOURCE),
    ("nid/macros.rs DECLARED_NIDS", NID),
    ("nid/mod.rs lookup", NID),
    ("nid/modules.rs CURATED", NID),
];
const FIRMWARE: &str = "the text is a firmware version";
const NID: &str = "a message about an import has its name";
const NOT_LOGGED: &str = "no message has the number";
const SOURCE: &str = "the text is the source of a value";

/// The error constants that no wrapper shows, and why.
const OTHER_KINDS: &[(&str, &str)] = &[
    ("hw/ppu_interrupt.rs VECTOR_SYSTEM_ERROR", "a vector"),
    ("hw/spu_privilege_1.rs INT_STAT_MFC_ERROR", "a register bit"),
    (
        "lv1/spe/authenticate.rs SPE_COMPLETION_ERROR_OFFSET",
        "an offset",
    ),
    ("lv1/status.rs LV1_ALIGNMENT_ERROR", LV1_STATUS),
    ("lv1/status.rs LV1_HARDWARE_ERROR", LV1_STATUS),
    ("lv1/status.rs LV1_INTERNAL_ERROR", LV1_STATUS),
    ("lv1/uart/av_manager.rs AV_ERROR_COMMAND_MASK", "a mask"),
    (
        "lv1/uart/service.rs SYSTEM_MANAGER_REQUEST_ERROR_INDEX",
        "an index",
    ),
    (
        "lv2/errno.rs $name",
        "each_constant_of_a_connected_table_shows_its_name checks these",
    ),
    ("lv2/spu.rs CLASS_ERROR", "an interrupt class"),
    ("lv2/spu.rs INT_STAT_SPU_ERROR", "a register bit"),
    ("lv2/uart.rs PS3AV_CID_EVENT_HDCP_ERROR", "a command"),
    (
        "lv2/uart.rs PS3AV_STATUS_RECEIVE_VUART_ERROR",
        "a status of the AV manager",
    ),
];
const LV1_STATUS: &str = "a status of LV1, which is no LV2 code";

/// The text fields that say where a row is from or what it means.
const NOT_NAMES: &[&str] = &["capture", "description", "firmware", "what"];

const INTEGERS: [&str; 10] = [
    "u8", "u16", "u32", "u64", "usize", "i8", "i16", "i32", "i64", "isize",
];

/// What a file declares as public.
#[derive(Debug, PartialEq, Eq)]
enum Item {
    Constant,
    Function,
    Struct,
}

/// A public item: its name, and the words of its type, its return type or its
/// fields.
struct Declared {
    item: Item,
    name: String,
    words: Vec<String>,
}

fn push_words(out: &mut Vec<String>, stream: TokenStream) {
    for token in stream {
        let TokenTree::Group(group) = token else {
            out.push(token.to_string());
            continue;
        };
        let (open, close) = match group.delimiter() {
            Delimiter::Parenthesis => ("(", ")"),
            Delimiter::Brace => ("{", "}"),
            Delimiter::Bracket => ("[", "]"),
            Delimiter::None => ("", ""),
        };
        out.push(open.to_string());
        push_words(out, group.stream());
        out.push(close.to_string());
    }
}

/// The words before the first of `ends` that is in no bracket.
fn until<'a>(words: &'a [String], ends: &[&str]) -> &'a [String] {
    let mut depth = 0_usize;
    for (at, word) in words.iter().enumerate() {
        if depth == 0 && ends.contains(&word.as_str()) {
            return &words[..at];
        }
        match word.as_str() {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    words
}

/// The name at the start of `words`, with the `$` of a macro, and the rest.
fn name_of(words: &[String]) -> (String, &[String]) {
    let len = if words[0] == "$" { 2 } else { 1 };
    (words[..len].concat(), &words[len..])
}

/// The public items in `words`, which include the bodies of macros.
fn declared(words: &[String]) -> Vec<Declared> {
    let mut found = Vec::new();
    for at in (0..words.len()).filter(|at| words[*at] == "pub") {
        let mut rest = &words[at + 1..];
        if matches!(rest, [a, b, ..] if a == "const" && b == "fn") {
            rest = &rest[1..];
        }
        let Some((kind, rest)) = rest.split_first() else {
            continue;
        };
        let (item, name, words) = match kind.as_str() {
            "const" | "static" => {
                let (name, rest) = name_of(rest);
                (Item::Constant, name, until(rest, &["="]))
            }
            "fn" => {
                let (name, rest) = name_of(rest);
                let head = until(rest, &["{", "where"]);
                let arrow = head.windows(2).rposition(|w| w == ["-", ">"]);
                (Item::Function, name, &head[arrow.unwrap_or(head.len())..])
            }
            "struct" => {
                let (name, rest) = name_of(rest);
                let head = until(rest, &["{", ";"]);
                let body = rest.get(head.len() + 1..).unwrap_or_default();
                // The fields of a tuple struct are before its semicolon.
                let tuple = head.iter().any(|word| word == "(");
                let fields = if tuple { head } else { until(body, &["}"]) };
                (Item::Struct, name, fields)
            }
            _ => continue,
        };
        found.push(Declared {
            item,
            name,
            words: words.to_vec(),
        });
    }
    found
}

/// Whether `words` has a text that lasts for the whole run.
fn has_text(words: &[String]) -> bool {
    words.windows(3).any(|w| w == ["'", "static", "str"])
}

/// Whether the fields `words` of a struct have a name in them.
fn has_a_name(mut words: &[String]) -> bool {
    while !words.is_empty() {
        let field = until(words, &[","]);
        let colon = field.iter().position(|word| word == ":");
        // A field of a tuple struct has no colon.
        if has_text(field) && colon.is_none_or(|at| !NOT_NAMES.contains(&field[at - 1].as_str())) {
            return true;
        }
        words = words.get(field.len() + 1..).unwrap_or_default();
    }
    false
}

/// The words of each source file of the ABI crate, by its path in the crate.
fn abi_files() -> BTreeMap<String, Vec<String>> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<String>>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                if path.file_name().unwrap() != "tests" {
                    walk(root, &path, out);
                }
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                let mut words = Vec::new();
                push_words(
                    &mut words,
                    std::fs::read_to_string(&path).unwrap().parse().unwrap(),
                );
                let name = path.strip_prefix(root).unwrap().to_str().unwrap();
                out.insert(name.replace('\\', "/"), words);
            }
        }
    }
    let root = workspace_root().join(ABI);
    let mut files = BTreeMap::new();
    walk(&root, &root, &mut files);
    files
}

/// Fails with each of `found` that `listed` does not have, and each of
/// `listed` that is gone.
fn assert_listed(found: &BTreeSet<String>, listed: &BTreeSet<String>, remedy: &str) {
    let new: Vec<_> = found.difference(listed).collect();
    let gone: Vec<_> = listed.difference(found).collect();
    assert!(new.is_empty(), "{new:#?} in {ABI}: {remedy}");
    assert!(gone.is_empty(), "{gone:#?}: not in {ABI}. Edit {THIS}");
}

#[test]
fn each_table_of_names_has_a_wrapper_or_a_reason() {
    let files = abi_files();
    let items: Vec<(&String, Declared)> = files
        .iter()
        .flat_map(|(file, words)| declared(words).into_iter().map(move |item| (file, item)))
        .collect();
    let named: BTreeSet<&str> = items
        .iter()
        .filter(|(_, item)| item.item == Item::Struct && has_a_name(&item.words))
        .map(|(_, item)| item.name.as_str())
        .collect();
    let gives_names = |item: &Declared| {
        let has = |wanted: &str| item.words.iter().any(|word| word == wanted);
        let row = item.words.iter().any(|word| named.contains(word.as_str()));
        match item.item {
            // A list of texts with no number names nothing.
            Item::Constant => has("[") && (row || has("str") && INTEGERS.iter().any(|n| has(n))),
            Item::Function => row || has("String") || has_text(&item.words),
            Item::Struct => false,
        }
    };
    let found = items
        .iter()
        .filter(|(_, item)| gives_names(item))
        .map(|(file, item)| format!("{file} {}", item.name))
        .collect();
    let listed = NOT_CONNECTED
        .iter()
        .map(|row| row.0)
        .chain(CONNECTED.iter().copied());
    assert_listed(
        &found,
        &listed.map(str::to_string).collect(),
        &format!("show it with a wrapper in {NAMES}, or list it in {THIS} with the reason"),
    );
}

/// Each name of an error code that the ABI crate gives in a table, and each
/// that `names.rs` adds.
fn errors() -> Vec<Row<u32>> {
    let table = errno::ENTRIES.iter().map(|row| (row.code, row.symbol));
    let other = OTHER_ERRORS.iter().chain(PRX_ERRORS).copied();
    table.chain(other).collect()
}

fn system_calls() -> Vec<&'static syscall::Lv2Syscall> {
    let lists = [
        syscall::ALL_LV2_SYSCALLS,
        syscall::ALL_LV2_UNSUPPORTED_ROUTED_SYSCALLS,
    ];
    lists.into_iter().flatten().collect()
}

#[test]
fn each_error_constant_has_a_name_or_a_reason() {
    let shown: BTreeSet<&str> = errors().iter().map(|row| row.1).collect();
    let mut found = BTreeSet::new();
    for (file, words) in abi_files() {
        for item in declared(&words) {
            // The type is one name, with or without its path.
            let of = match item.words.as_slice() {
                [_, path @ .., of] if !path.iter().any(|word| "[(&<".contains(word)) => of,
                _ => continue,
            };
            let named = || {
                item.name
                    .split('_')
                    .any(|w| ["ERR", "ERRNO", "ERROR"].contains(&w))
            };
            let error = of == "Lv2ErrCode" || INTEGERS.contains(&of.as_str()) && named();
            if item.item == Item::Constant && error && !shown.contains(item.name.as_str()) {
                found.insert(format!("{file} {}", item.name));
            }
        }
    }
    assert_listed(
        &found,
        &OTHER_KINDS.iter().map(|row| row.0.to_string()).collect(),
        &format!("add it to a list of errors in {NAMES}, or list it in {THIS} with the reason"),
    );
}

/// The constants that the calls of the macro `name` in `words` declare.
fn constants_of(words: &[String], name: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    for at in 0..words.len().saturating_sub(3) {
        if words[at..at + 3] == [name, "!", "{"] {
            let body = until(&words[at + 3..], &["}"]);
            let constants = body
                .windows(3)
                .filter(|w| w[1] == "=" && w[2] != ">" && w[0] != "doc");
            found.extend(constants.map(|w| w[0].clone()));
        }
    }
    found
}

#[test]
fn each_constant_of_a_connected_table_shows_its_name() {
    let files = abi_files();
    let rows = [
        (
            constants_of(&files["lv2/errno.rs"], "errno_table"),
            errno::ENTRIES
                .iter()
                .filter(|row| {
                    let picked = name_in(PREFERRED_ERRORS, &row.code);
                    CellError(row.code).name() == Some(picked.unwrap_or(row.symbol))
                })
                .map(|row| row.symbol.to_string())
                .collect::<BTreeSet<_>>(),
        ),
        (
            constants_of(&files["lv2/syscall.rs"], "lv2_syscalls"),
            system_calls()
                .into_iter()
                .filter(|row| {
                    let own = row.name.unwrap_or(row.constant);
                    let picked = name_in(PREFERRED_SYSTEM_CALLS, &row.number);
                    SystemCall(row.number).name() == Some(picked.unwrap_or(own))
                })
                .map(|row| row.constant.to_string())
                .collect(),
        ),
    ];
    for (declared, shown) in rows {
        assert!(!declared.is_empty());
        let missing: Vec<_> = declared.difference(&shown).collect();
        assert!(missing.is_empty(), "{missing:#?}: no name. Edit {NAMES}");
    }
    for row in call::LV1_CALLS {
        let shown = Hypercall(row.number.into()).name();
        let picked = name_in(PREFERRED_HYPERCALLS, &row.number.into());
        let own = picked.unwrap_or(row.name);
        assert_eq!(shown, Some(own), "no name or another name: edit {NAMES}");
    }
}

/// What is wrong with the names `rows` of one kind and the list `preferred` of
/// that kind.
fn doubles(rows: &[Row<u64>], preferred: &[Row<u64>]) -> Vec<String> {
    let mut names: BTreeMap<u64, Vec<&str>> = BTreeMap::new();
    for (number, name) in rows {
        names.entry(*number).or_default().push(name);
    }
    let mut wrong = Vec::new();
    for (number, names) in &names {
        let picked = preferred.iter().filter(|row| row.0 == *number).count();
        if names.len() > 1 && picked != 1 {
            wrong.push(format!("{number:#x} has the names {names:?}: prefer one"));
        }
    }
    for (number, name) in preferred {
        let names = names.get(number).map_or(&[][..], Vec::as_slice);
        if names.len() < 2 || !names.contains(name) {
            wrong.push(format!("{number:#x} {name}: remove it"));
        }
    }
    wrong
}

#[test]
fn a_number_with_two_names_has_a_preferred_one() {
    let wide = |rows: &[Row<u32>]| rows.iter().map(|r| (r.0.into(), r.1)).collect::<Vec<_>>();
    let calls = system_calls()
        .into_iter()
        .map(|row| (row.number, row.name.unwrap_or(row.constant)));
    let listed = call::LV1_CALLS
        .iter()
        .map(|row| (row.number.into(), row.name));
    let unlisted = call::UNLISTED_ALIASES
        .iter()
        .map(|row| (row.0.into(), row.1.name));
    let kinds: [(Vec<_>, Vec<_>); 3] = [
        (wide(&errors()), wide(PREFERRED_ERRORS)),
        (calls.collect(), PREFERRED_SYSTEM_CALLS.to_vec()),
        (
            listed.chain(unlisted).collect(),
            PREFERRED_HYPERCALLS.to_vec(),
        ),
    ];
    for (rows, preferred) in kinds {
        let wrong = doubles(&rows, &preferred);
        assert!(
            wrong.is_empty(),
            "{wrong:#?}: edit the PREFERRED list in {NAMES}"
        );
    }
}

#[test]
fn a_preferred_name_must_pick_one_of_two() {
    let rows = [(1, "a"), (2, "b"), (2, "c")];
    let cases: [(&[Row<u64>], &[&str]); 5] = [
        (&[(2, "c")], &[]),
        (&[], &[r#"0x2 has the names ["b", "c"]: prefer one"#]),
        (
            &[(2, "b"), (2, "c")],
            &[r#"0x2 has the names ["b", "c"]: prefer one"#],
        ),
        (&[(2, "c"), (1, "a")], &["0x1 a: remove it"]),
        (&[(2, "d")], &["0x2 d: remove it"]),
    ];
    for (preferred, wrong) in cases {
        assert_eq!(doubles(&rows, preferred), wrong, "{preferred:?}");
    }
}
