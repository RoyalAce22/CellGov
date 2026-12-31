//! Convention guard: one wording for what CellGov does not model.
//!
//! A message for the user says `not modelled: <the thing>`, so that a reader
//! can search a log for one text. The evidence behind a value belongs in a doc
//! comment, a fact row or an issue. So no string of shipped code has one of
//! the wordings in [`REFUSED`].

mod common;

use common::{is_test_file, workspace_root, workspace_rs_files};
use proc_macro2::{TokenStream, TokenTree};

/// The wordings, in lower case.
const REFUSED: [&str; 8] = [
    "cellgov chose",
    "cellgov declares",
    "cellgov does not model",
    "no capture gives",
    "no source gives",
    "no source says",
    "no source shows",
    "the model does not cover",
];

/// Files whose strings can have such a wording, relative to the workspace, each
/// with the reason.
const ALLOWED: [(&str, &str); 1] = [(
    "crates/cellgov_mem/src/scheme.rs",
    "names the surfaces of a hash and gives no message",
)];

/// The fewest string literals of the shipped code. A lower count means that the
/// scan no longer finds them.
const MIN_LITERALS: usize = 5_000;

/// Adds each string literal of `tokens` to `out`, without the doc comments.
fn collect(tokens: TokenStream, out: &mut Vec<String>) {
    for token in tokens {
        match token {
            TokenTree::Group(group) => {
                let mut inner = group.stream().into_iter();
                let is_doc = matches!(inner.next(), Some(TokenTree::Ident(name)) if name == "doc")
                    && matches!(inner.next(), Some(TokenTree::Punct(p)) if p.as_char() == '=');
                if !is_doc {
                    collect(group.stream(), out);
                }
            }
            TokenTree::Literal(literal) => {
                if let Ok(text) = syn::parse_str::<syn::LitStr>(&literal.to_string()) {
                    out.push(text.value());
                }
            }
            TokenTree::Ident(_) | TokenTree::Punct(_) => {}
        }
    }
}

fn literals(source: &str) -> Vec<String> {
    let mut found = Vec::new();
    let tokens = source.parse().expect("the source has Rust tokens");
    collect(tokens, &mut found);
    found
}

/// Whether `text` has a wording of [`REFUSED`], in any case.
fn is_refused(text: &str) -> bool {
    let text = text.to_lowercase();
    REFUSED.iter().any(|wording| text.contains(wording))
}

#[test]
fn no_message_words_a_missing_model_in_its_own_way() {
    let root = workspace_root();
    let mut count = 0;
    let mut faults = Vec::new();
    let mut allowed = Vec::new();
    for path in workspace_rs_files(root) {
        let name = path.strip_prefix(root).expect("a file of the workspace");
        if is_test_file(name) {
            continue;
        }
        let name = name.to_string_lossy().replace('\\', "/");
        let source = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {name}: {e}"));
        let literals = literals(&source);
        count += literals.len();
        for text in literals.into_iter().filter(|text| is_refused(text)) {
            if ALLOWED.iter().any(|(file, _)| *file == name) {
                allowed.push(name.clone());
            } else {
                faults.push(format!("{name}: {text:?}"));
            }
        }
    }
    assert!(count >= MIN_LITERALS, "only {count} string literals");
    assert!(
        faults.is_empty(),
        "write `not modelled: <the thing>` in a message, and put the evidence in a doc comment or \
         a fact row:\n{}",
        faults.join("\n")
    );
    for (file, _) in ALLOWED {
        assert!(allowed.iter().any(|name| name == file), "{file} has none");
    }
}

#[test]
fn the_scan_reads_each_string_and_no_comment() {
    let source = r##"
        /// No source gives the doc comment.
        // CellGov chose the comment.
        #[error("CellGov does not \
                 model {0}")]
        struct A;
        fn f() { log(&format!(r#"No source gives {x}"#), 'c', b"bytes"); }
    "##;
    let found = literals(source);
    assert_eq!(found, ["CellGov does not model {0}", "No source gives {x}"]);
    assert!(found.iter().all(|text| is_refused(text)));
    assert!(!is_refused("not modelled: the method"));
}
