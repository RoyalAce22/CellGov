//! What a refusal says about a file whose refused text holds a key.

use std::error::Error;
use std::path::Path;

use super::*;

/// A made-up 16-byte key. No run of its digits is a word of a message.
const MADE_UP: &str = "5a5b5c5d5e5f50515253545556575859";

/// The made-up key as byte pairs with `separator` between them.
fn hex_pairs(separator: &str) -> String {
    MADE_UP
        .as_bytes()
        .chunks(2)
        .map(|pair| std::str::from_utf8(pair).unwrap())
        .collect::<Vec<_>>()
        .join(separator)
}

/// The digits of `text` that a hex key could be read back from.
fn hex_digits(text: &str) -> String {
    text.chars()
        .filter(char::is_ascii_hexdigit)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// Whether `text` holds eight digits in a row of `number`.
fn holds_part_of(text: &str, number: &str) -> bool {
    let text = hex_digits(text);
    let digits = number.as_bytes();
    assert!(digits.len() >= 8, "a number too short to look for");
    digits
        .windows(8)
        .any(|w| text.contains(std::str::from_utf8(w).unwrap()))
}

/// The `Display` and `Debug` text of `err` and of each error under it.
fn every_text(err: &KeyVaultError) -> Vec<String> {
    let mut texts = Vec::new();
    let mut link: Option<&dyn Error> = Some(err);
    while let Some(e) = link {
        texts.extend([e.to_string(), format!("{e:?}")]);
        link = e.source();
    }
    texts
}

fn not_hex(position: usize) -> String {
    format!("character {position} of the value is not a hex digit")
}

/// A `keys.toml` and the refusal's text after the file name.
fn toml_cases() -> Vec<(Vec<u8>, String)> {
    let k = MADE_UP;
    let half = &MADE_UP[..16];
    let spaced = hex_pairs(" ");
    let dotted = hex_pairs(".");
    let escaped = format!("\\x{}", hex_pairs("\\x"));
    let wide = format!("\\u00{}", hex_pairs("\\u00"));
    let halves = format!("erk = \"{k}{k}\"\nriv = \"{k}\"\n");
    let zeros = "00".repeat(16);
    let other_halves = format!("erk = \"{k}{k}\"\nriv = \"{zeros}\"\n");
    let mut not_utf8 = format!("# vault\npkg_aes = \"{k}").into_bytes();
    not_utf8.extend(b"\xff\"\n");

    let keyset = |table: &str| {
        format!(
            "[[{table}]] is an array of tables with string fields `erk` and `riv`; `version` \
             and `label` are strings, `revision` a string or an integer up to 0x7fff"
        )
    };
    let material = "[[material]] is an array of tables whose fields, `kind` included, are strings";
    let large = "holds a number too large to read; quote a hex value";
    let slots = "(slots: pup_hmac, pkg_aes, np_klic_key, np_klic_free, rap_key, rap_pbox, \
                 rap_e1, rap_e2)";
    let fields = "(fields: revision, version, label, erk, riv)";
    let revision = "is not a hex revision (00..7fff)";
    let version = "is not a firmware version (3.55, 3.60-3.61, or 16 hex digits)";
    let twice = "is given twice with different values";

    let placed = |place: &str, message: &str| format!(": not a keys.toml: {place}: {message}");
    let at = |line: usize, message: &str| format!(":{line}: {message}");
    let toml = |line: usize, message: &str| at(line, &format!("not a keys.toml: {message}"));
    let unknown = |line: usize, name: &str| at(line, &format!("unknown field \"{name}\" {slots}"));
    let two = |table: &str, label: &str| {
        format!("[[{table}]]\n{label}\n{halves}\n[[{table}]]\n{label}\n{other_halves}")
    };
    let two_materials = |label: &str| {
        let row = format!("[[material]]\nkind = \"lv1\"\nlabel = \"{label}\"\n");
        format!("{row}{halves}{row}{other_halves}")
    };

    let mut cases = vec![(not_utf8, placed("line 2, column 44", "not UTF-8 text"))];
    let texts = [
        // The parser refuses the line.
        (
            format!("# vault\npkg_aes = \"{k}\n"),
            placed("line 2, column 44", "invalid basic string, expected `\"`"),
        ),
        (
            format!("# vault\npkg_aes = {k}\n"),
            placed("line 2, column 12", "invalid float, expected nothing"),
        ),
        (
            format!("{k} = 1\n{k} = 2\n"),
            placed("line 2, column 1", "duplicate key"),
        ),
        // The value has the wrong type.
        (
            format!("# vault\npkg_aes = 0x{k}\n"),
            placed("line 2, column 11", &format!("field \"pkg_aes\" {large}")),
        ),
        (
            format!("# vault\n{k} = 0x{k}\n"),
            placed("line 2, column 36", &format!("field \"<hex>\" {large}")),
        ),
        (
            format!("# vault\napp = \"{k}\"\n"),
            placed("line 2, column 7", &keyset("app")),
        ),
        (
            format!("# vault\napp = [\"{k}\"]\n"),
            placed("line 2, column 8", &keyset("app")),
        ),
        (
            format!("[[app]]\nerk = \"{k}{k}\"\nriv = 0x{k}\n"),
            placed("line 3, column 7", &keyset("app")),
        ),
        (
            format!("[[app]]\nriv = 0x{half}\n"),
            placed("line 2, column 7", &keyset("app")),
        ),
        (
            format!("# vault\n[[material]]\nkind = \"x\"\npub = 0x{k}\n"),
            placed("line 4, column 7", material),
        ),
        (
            format!("# vault\n[[material]]\nkind = \"x\"\npub = 0x{half}\n"),
            placed("line 4, column 7", material),
        ),
        // A field name holds the key.
        (
            format!("[[app]]\n{halves}{k} = 1\n"),
            placed(
                "line 4, column 1",
                &format!("[[app]] has no field \"<hex>\" {fields}"),
            ),
        ),
        (
            format!("[[app]]\n{halves}\"{escaped}\" = 1\n"),
            placed(
                "line 4, column 1",
                &format!("[[app]] has no field \"<16 characters>\" {fields}"),
            ),
        ),
        (format!("{k} = \"{k}\"\n"), unknown(1, "<hex>")),
        (
            format!("# vault\n\"{spaced}\" = true\n"),
            unknown(2, "<hex>"),
        ),
        (format!("\"{dotted}\" = true\n"), unknown(1, "<hex>")),
        (
            "\"5a5b5c5d.5e5f.5051.5253.545556575859\" = true\n".to_string(),
            unknown(1, "<hex>"),
        ),
        (
            format!("'{escaped}' = true\n"),
            unknown(1, "<64 characters>"),
        ),
        (
            format!("\"{escaped}\" = true\n"),
            unknown(1, "<16 characters>"),
        ),
        (
            format!("\"{wide}\" = \"00\"\n"),
            unknown(1, "<16 characters>"),
        ),
        (
            format!("\"{escaped}\" = 0x{k}\n"),
            placed(
                "line 1, column 70",
                &format!("field \"<16 characters>\" {large}"),
            ),
        ),
        (
            format!("# vault\napp_key_{k} = 1\n"),
            toml(
                2,
                "field \"app_key_<hex>\" must be a hex string or byte array, not integer",
            ),
        ),
        (
            format!("app_key_{k} = [300]\n"),
            toml(
                1,
                "field \"app_key_<hex>\": byte array element 0 is outside 0..=255",
            ),
        ),
        (
            format!("app_key_{k} = [true]\n"),
            toml(
                1,
                "field \"app_key_<hex>\": byte array element 0 is boolean, not an integer",
            ),
        ),
        (
            format!("app_key_{k} = \"{k}\"\n"),
            at(1, "app_key_<hex> is 16 bytes, needs 32"),
        ),
        (
            format!("app_key_{k} = \"zz\"\n"),
            at(1, &format!("app_key_<hex>: {}", not_hex(1))),
        ),
        (
            format!("[[material]]\nkind = \"x\"\n\"{k}!\" = \"00\"\n"),
            toml(
                1,
                "[[material]] component \"<hex>!\" must be an ASCII identifier",
            ),
        ),
        (
            format!("# vault\n[[material]]\nkind = \"x\"\n\"{escaped}\" = \"00\"\n"),
            toml(
                2,
                "[[material]] component \"<16 characters>\" must be an ASCII identifier",
            ),
        ),
        (
            format!("[[material]]\nkind = \"x\"\n{k} = \"zz\"\n"),
            at(1, &format!("<hex>: {}", not_hex(1))),
        ),
        // The value is not hex, or labels a keyset.
        (
            format!("pkg_aes = \"{k}g\"\n"),
            at(1, &format!("pkg_aes: {}", not_hex(33))),
        ),
        // The value spells the key's own bytes, and its first character is
        // the byte 0x5A.
        (
            format!("pkg_aes = \"{escaped}\"\n"),
            at(1, &format!("pkg_aes: {}", not_hex(1))),
        ),
        (
            format!("pkg_aes = \"{k}\"\n\nPKG_AES = \"{zeros}\"\n"),
            format!(": pkg_aes {twice}: keys.toml:1 and keys.toml:3"),
        ),
        (
            format!("[[app]]\n{halves}\n[[app]]\nrevision = \"{k}\"\n{halves}"),
            at(5, &format!("revision \"<32 characters>\" {revision}")),
        ),
        (
            format!("[[app]]\nrevision = 0x{half}\n{halves}"),
            at(1, &format!("revision \"<19 characters>\" {revision}")),
        ),
        (
            format!("[[lv2]]\nversion = \"{k}\"\n{halves}"),
            at(1, &format!("version \"<32 characters>\" {version}")),
        ),
        // An end of the version is a word that half the key spells.
        (
            two("lv2", &format!("version = \"{half}\"")),
            format!(": lv2 versions <hex> {twice}: keys.toml:1 and keys.toml:6"),
        ),
        (
            two("lv2", "version = \"3.55-5a5b5c5d5e5f5051\""),
            format!(": lv2 versions 3.55-<hex> {twice}: keys.toml:1 and keys.toml:6"),
        ),
        (
            two_materials("3.55-0003006000000001"),
            format!(": lv1 versions 3.55-<hex> {twice}: keys.toml:1 and keys.toml:6"),
        ),
    ];
    cases.extend(texts.map(|(text, says)| (text.into_bytes(), says)));
    cases
}

/// A text keyfile and the refusal's text.
fn text_cases() -> [(String, String); 4] {
    let k = MADE_UP;
    let spaced = hex_pairs(" ");
    [
        (
            format!("[app-x]\nself_type=APP\nrevision=0A\nerk={k}Z{k}\nriv={k}\n"),
            format!("keys.txt:4: [app-x] erk: {}", not_hex(33)),
        ),
        (
            format!("[app-x]\nself_type=APP\nrevision={k}\nerk={k}{k}\nriv={k}\n"),
            "keys.txt:3: revision \"<32 characters>\" is not a hex revision (00..7fff)".to_string(),
        ),
        (
            format!("[lv2-x]\nself_type=LV2\nversion={k}\nerk={k}{k}\nriv={k}\n"),
            "keys.txt:3: version \"<32 characters>\" is not a firmware version (3.55, 3.60-3.61, \
             or 16 hex digits)"
                .to_string(),
        ),
        (
            format!("[app {spaced}]\nself_type=APP\n{k}=1\n{k}=2\n"),
            "[app <hex>] <hex> is given twice with different values: keys.txt:3 and keys.txt:4"
                .to_string(),
        ),
    ]
}

/// The text of a refusal: `says` after the file name, or, for a conflict,
/// `says` without its colon.
fn whole_text(says: &str) -> String {
    match says.strip_prefix(": ") {
        Some(conflict) if conflict.contains(" is given twice ") => conflict.to_string(),
        _ => format!("keys.toml{says}"),
    }
}

#[test]
fn a_refusal_says_where_and_what_and_no_text_of_it_holds_the_key() {
    let whole = u128::from_str_radix(MADE_UP, 16).unwrap().to_string();
    let half = u64::from_str_radix(&MADE_UP[..16], 16).unwrap().to_string();
    let toml = toml_cases()
        .into_iter()
        .map(|(text, says)| ("keys.toml", text, whole_text(&says)));
    let text = text_cases()
        .into_iter()
        .map(|(text, says)| ("keys.txt", text.into_bytes(), says));
    for (file, text, says) in toml.chain(text) {
        let shown = String::from_utf8_lossy(&text).into_owned();
        let err = KeyVault::parse(Path::new(file), &text).unwrap_err();
        assert_eq!(err.to_string(), says, "{shown}");
        for said in every_text(&err) {
            for number in [MADE_UP, &whole, &half] {
                assert!(!holds_part_of(&said, number), "{shown}\nsays: {said}");
            }
        }
    }
}

#[test]
fn the_labels_of_a_vault_show_a_version_only_in_its_dotted_form() {
    let text = [
        "3.55",
        "3.60-3.61",
        "3.70-0003007400000001",
        "5a5b5c5d5e5f5051",
    ]
    .map(|version| {
        format!(
            "[[lv2]]\nversion = \"{version}\"\nerk = \"{MADE_UP}{MADE_UP}\"\nriv = \"{MADE_UP}\"\n"
        )
    })
    .concat();
    let vault = KeyVault::parse(Path::new("keys.toml"), text.as_bytes()).unwrap();
    assert_eq!(
        vault.labels(SelfClass::Lv2),
        ["3.55", "3.60-3.61", "3.70-<hex>", "<hex>"]
    );
}

#[test]
fn the_debug_form_of_a_type_with_key_bytes_holds_none_of_them() {
    let text = format!("[[material]]\nkind = \"loader\"\nlabel = \"{MADE_UP}\"\npub = \"5a5b\"\n");
    let vault = KeyVault::parse(Path::new("keys.toml"), text.as_bytes()).unwrap();
    let shown: Vec<_> = vault.material().map(|m| format!("{m:?}")).collect();
    assert_eq!(shown, ["CryptoMaterial { .. }"]);
    let bytes = [0x5A; 16];
    assert_eq!(format!("{:?}", crate::npdrm::Rap(bytes)), "Rap(..)");
    let envelope = crate::sce::MetadataKeyEnvelope {
        aes_key: bytes,
        aes_key_padding: [0; 16],
        aes_iv: bytes,
        aes_iv_padding: [0; 16],
    };
    assert_eq!(format!("{envelope:?}"), "MetadataKeyEnvelope { .. }");
    // Half the key is a version word.
    let versions = [
        ("3.55", "Lv2Versions(3.55)"),
        ("3.55-5a5b5c5d5e5f5051", "Lv2Versions(3.55-<hex>)"),
        ("5a5b5c5d5e5f5051", "Lv2Versions(<hex>)"),
        // The word of all ones ends a range with no last version.
        (
            "3.55-ffffffffffffffff",
            "Lv2Versions(3.55-ffffffffffffffff)",
        ),
    ];
    for (label, shown) in versions {
        let versions = Lv2Versions::parse(label).unwrap();
        assert_eq!(format!("{versions:?}"), shown);
    }
}

#[test]
fn a_placed_refusal_names_the_column_an_editor_shows_and_what_is_wrong_there() {
    // Sixteen digits whose top bit is set: a 64-bit number that no TOML
    // integer holds.
    const LARGE: &str = "0xfa5b5c5d5e5f5051";
    let too_large = "holds a number too large to read; quote a hex value";
    let mut not_utf8 = b"pkg_aes = \"".to_vec();
    not_utf8.push(0xff);
    for (text, want) in [
        (
            format!("pkg_aes = {LARGE}\n").into_bytes(),
            format!("line 1, column 11: field \"pkg_aes\" {too_large}"),
        ),
        (
            format!("\u{feff}pkg_aes = {LARGE}\n").into_bytes(),
            format!("line 1, column 11: field \"pkg_aes\" {too_large}"),
        ),
        (
            format!("\"\u{e9}\" = {LARGE}\n").into_bytes(),
            format!("line 1, column 7: field \"\u{e9}\" {too_large}"),
        ),
        (
            format!("[[app]]\nrevision = {LARGE}\n").into_bytes(),
            "line 2, column 12: [[app]] is an array of tables with string fields `erk` and \
             `riv`; `version` and `label` are strings, `revision` a string or an integer up to \
             0x7fff"
                .to_string(),
        ),
        (not_utf8, "line 1, column 12: not UTF-8 text".to_string()),
    ] {
        let err = KeyVault::parse(Path::new("keys.toml"), &text).unwrap_err();
        assert!(
            matches!(&err, KeyVaultError::Toml { source, .. } if source.to_string() == want),
            "{want}\nrefused as: {err}"
        );
    }
}

#[test]
fn a_short_label_is_shown_as_written_and_a_longer_one_only_by_its_length() {
    for (value, want) in [
        ("03.61-03.60", "03.61-03.60"),
        ("3.61-3.60", "3.61-3.60"),
        ("3.61-3.60xyz", "3.61-3.60xyz"),
        ("3.61-3.60wxyz", "<13 characters>"),
        ("5a 5b 5c 5d", "<hex>"),
    ] {
        let text = format!(
            "[[lv2]]\nversion = \"{value}\"\nerk = \"{MADE_UP}{MADE_UP}\"\nriv = \"{MADE_UP}\"\n"
        );
        let err = KeyVault::parse(Path::new("keys.toml"), text.as_bytes()).unwrap_err();
        assert!(
            matches!(&err, KeyVaultError::BadVersion { value, .. } if value == want),
            "{value}: {err}"
        );
    }
}
