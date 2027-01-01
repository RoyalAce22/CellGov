//! Convention guard: one type for what CellGov does not model.
//!
//! Code reports a part that CellGov does not model as a `cellgov_diag::Gap`,
//! and only `cellgov_log` turns a gap into words, so that a reader can search a
//! log for one text. The evidence behind a value belongs in a doc comment, a
//! fact row or an issue. So no string of shipped code and no command help has
//! one of the wordings in [`REFUSED`].

mod common;

use common::{is_test_file, workspace_root, workspace_rs_files};
use proc_macro2::{Delimiter, Group, TokenStream, TokenTree};

/// The wordings, in lower case.
const REFUSED: [&str; 12] = [
    "cellgov chose",
    "cellgov declares",
    "cellgov does not model",
    "no capture gives",
    "no source gives",
    "no source says",
    "no source shows",
    "not modeled",
    "not modelled",
    "not provided",
    "the model does not cover",
    "unhandled",
];

/// The file that gives the words of a gap, and a file whose strings are no
/// messages, relative to the workspace, each with the reason.
const ALLOWED: [(&str, &str); 2] = [
    (
        "crates/cellgov_log/src/gap.rs",
        "turns a gap into the words of a message",
    ),
    (
        "crates/cellgov_mem/src/scheme.rs",
        "names the surfaces of a hash and gives no message",
    ),
];

/// The derives of `clap` that make the doc comments of a type into command
/// help.
const HELP_DERIVES: [&str; 4] = ["Args", "Parser", "Subcommand", "ValueEnum"];

/// The fewest string literals of the shipped code. A lower count means that the
/// scan no longer finds them.
const MIN_LITERALS: usize = 5_000;

/// The fewest doc comments of command help. A lower count means that the scan
/// no longer finds them.
const MIN_HELP: usize = 200;

/// The texts of a source file that a user can read.
#[derive(Default)]
struct Texts {
    literals: Vec<String>,
    help: Vec<String>,
}

/// The line of a doc comment, or `None` for another group.
fn doc_line(group: &Group) -> Option<String> {
    let mut inner = group.stream().into_iter();
    match (inner.next(), inner.next(), inner.next()) {
        (
            Some(TokenTree::Ident(name)),
            Some(TokenTree::Punct(equals)),
            Some(TokenTree::Literal(line)),
        ) if name == "doc" && equals.as_char() == '=' => {
            syn::parse_str::<syn::LitStr>(&line.to_string())
                .ok()
                .map(|line| line.value())
        }
        _ => None,
    }
}

/// Whether `group` is the inside of a `#[derive(..)]` with one of
/// [`HELP_DERIVES`].
fn derives_help(group: &Group) -> bool {
    let mut inner = group.stream().into_iter();
    match (inner.next(), inner.next()) {
        (Some(TokenTree::Ident(name)), Some(TokenTree::Group(derives))) if name == "derive" => {
            derives.stream().into_iter().any(
                |token| matches!(token, TokenTree::Ident(name) if HELP_DERIVES.iter().any(|d| name == d)),
            )
        }
        _ => false,
    }
}

/// Adds each string literal of `tokens` to `out`, and each doc comment that is
/// command help. `in_help` says that `tokens` is the body of a help type.
fn collect(tokens: TokenStream, in_help: bool, out: &mut Texts) {
    let mut help_type = false;
    let mut doc = String::new();
    let mut of_module = false;
    for token in tokens {
        match token {
            TokenTree::Group(group) => {
                if let Some(line) = doc_line(&group) {
                    if !of_module {
                        doc.push_str(&line);
                    }
                    of_module = false;
                    continue;
                }
                help_type |= derives_help(&group);
                let body = group.delimiter() != Delimiter::Bracket && (in_help || help_type);
                collect(group.stream(), body, out);
                if group.delimiter() == Delimiter::Brace {
                    help_type = false;
                }
            }
            TokenTree::Literal(literal) => {
                if let Ok(text) = syn::parse_str::<syn::LitStr>(&literal.to_string()) {
                    out.literals.push(text.value());
                }
            }
            // The name or the keyword after the attributes ends the doc comment.
            TokenTree::Ident(_) => {
                let doc = std::mem::take(&mut doc);
                if (in_help || help_type) && !doc.is_empty() {
                    out.help.push(doc.trim().to_owned());
                }
            }
            TokenTree::Punct(punct) => {
                of_module = punct.as_char() == '!';
                if punct.as_char() == ';' {
                    help_type = false;
                }
            }
        }
    }
}

fn texts(source: &str) -> Texts {
    let mut found = Texts::default();
    let tokens = source.parse().expect("the source has Rust tokens");
    collect(tokens, false, &mut found);
    found
}

/// Whether `text` has a wording of [`REFUSED`], in any case.
fn is_refused(text: &str) -> bool {
    let text = text.to_lowercase();
    REFUSED.iter().any(|wording| text.contains(wording))
}

#[test]
fn no_text_for_the_user_words_a_missing_model_by_hand() {
    let root = workspace_root();
    let (mut literals, mut help) = (0, 0);
    let mut faults = Vec::new();
    let mut allowed = Vec::new();
    for path in workspace_rs_files(root) {
        let name = path.strip_prefix(root).expect("a file of the workspace");
        if is_test_file(name) {
            continue;
        }
        let name = name.to_string_lossy().replace('\\', "/");
        let source = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {name}: {e}"));
        let found = texts(&source);
        literals += found.literals.len();
        help += found.help.len();
        let all = found.literals.into_iter().chain(found.help);
        for text in all.filter(|text| is_refused(text)) {
            if ALLOWED.iter().any(|(file, _)| *file == name) {
                allowed.push(name.clone());
            } else {
                faults.push(format!("{name}: {text:?}"));
            }
        }
    }
    assert!(literals >= MIN_LITERALS, "only {literals} string literals");
    assert!(help >= MIN_HELP, "only {help} doc comments of command help");
    assert!(
        faults.is_empty(),
        "report a part that CellGov does not model as a `cellgov_diag::Gap`, and put the evidence \
         in a doc comment or a fact row:\n{}",
        faults.join("\n")
    );
    for (file, _) in ALLOWED {
        assert!(allowed.iter().any(|name| name == file), "{file} has none");
    }
}

#[test]
fn the_scan_reads_each_string_and_the_command_help_and_no_other_comment() {
    let source = r##"
        //! No source gives the doc comment of the module.
        /// The boot, whose timer is not
        /// modelled.
        #[derive(Debug, clap::Args)]
        #[command(about = "The keys, which are Not provided")]
        struct Help {
            /// The clock, not modelled.
            #[arg(long)]
            clock: bool,
        }
        /// No source gives the doc comment.
        // CellGov chose the comment.
        #[error("CellGov does not \
                 model {0}")]
        struct A;
        fn f() { log(&format!(r#"No source gives {x}"#), 'c', b"bytes"); }
    "##;
    let found = texts(source);
    assert_eq!(
        found.literals,
        [
            "The keys, which are Not provided",
            "CellGov does not model {0}",
            "No source gives {x}",
        ]
    );
    assert_eq!(
        found.help,
        [
            "The boot, whose timer is not modelled.",
            "The clock, not modelled."
        ]
    );
    let mut all = found.literals.iter().chain(&found.help);
    assert!(all.all(|text| is_refused(text)));
}
