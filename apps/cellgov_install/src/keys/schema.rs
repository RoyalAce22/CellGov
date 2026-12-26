//! Reads and writes the normalized `keys.toml` format.

use std::collections::BTreeMap;
use std::ops::Range;

use serde::de::DeserializeOwned;
use serde::Deserialize;
use toml::de::{DeString, DeTable, DeValue};
use toml::Spanned;

use super::hex::hex;
use super::loader::{
    decode_named_hex, length_only, redacted_label, redacted_name, Loader, PendingHalf,
};
use super::names::{classify_name, parse_revision, Kind, NameClass};
use super::{
    CryptoMaterial, KeyVault, KeyVaultError, Lv2Versions, Provenance, SelfClass, SelfKey, Slot,
    TomlRefusal,
};

/// One `[[app]]` / `[[npdrm]]` / `[[lv2]]` / `[[lv1]]` / `[[scepkg]]`
/// table.
///
/// `revision` labels an APP or NPDRM keyset and `version` (a
/// [`Lv2Versions`] label) an LV2 or LV1 one; the loader refuses the
/// other field on each.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TomlSelfKey {
    revision: Option<TomlRevision>,
    version: Option<String>,
    label: Option<String>,
    erk: String,
    riv: String,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum TomlRevision {
    Int(i64),
    Text(String),
}

struct TomlVault {
    scepkg: Vec<PlacedKeyset>,
    app: Vec<PlacedKeyset>,
    npdrm: Vec<PlacedKeyset>,
    lv2: Vec<PlacedKeyset>,
    lv1: Vec<PlacedKeyset>,
    material: Vec<PlacedMaterial>,
    scalars: Vec<TomlScalar>,
}

/// A keyset table and its 1-based line.
type PlacedKeyset = (usize, TomlSelfKey);

/// A `[[material]]` table, its 1-based line, and each of its field names
/// with the name's [`shown_field`].
type PlacedMaterial = (usize, BTreeMap<String, String>, TomlMaterial);

/// A top-level value that is not one of the table arrays.
struct TomlScalar {
    name: String,
    /// The name's [`shown_field`].
    shown: String,
    /// The 1-based line of the name.
    line: usize,
    value: toml::Value,
}

/// A top-level value, with its name's [`shown_field`] and the 1-based line
/// of the name.
struct NamedValue<'t> {
    shown: String,
    line: usize,
    value: Spanned<DeValue<'t>>,
}

/// The top-level values of a `keys.toml`, by name.
type NamedValues<'t> = BTreeMap<String, NamedValue<'t>>;

/// The fields of [`TomlSelfKey`].
const KEYSET_FIELDS: [&str; 5] = ["revision", "version", "label", "erk", "riv"];

impl TomlVault {
    /// Separates known table arrays before the remaining top-level values
    /// become scalar candidates.
    fn parse(text: &str) -> Result<Self, TomlRefusal> {
        // The parser words its messages from fixed text and TOML type
        // names. A serde message can quote a value, so `converted` drops it.
        let document = DeTable::parse(text)
            .map_err(|e| refusal_at(text, e.span(), e.message().to_string()))?;
        let mut values: NamedValues<'_> = document
            .into_inner()
            .into_iter()
            .map(|(name, value)| {
                let named = NamedValue {
                    shown: shown_field(text, &name),
                    line: line_of(text, &name.span()),
                    value,
                };
                (name.into_inner().into_owned(), named)
            })
            .collect();
        let scepkg = take_keysets(text, &mut values, "scepkg")?;
        let app = take_keysets(text, &mut values, "app")?;
        let npdrm = take_keysets(text, &mut values, "npdrm")?;
        let lv2 = take_keysets(text, &mut values, "lv2")?;
        let lv1 = take_keysets(text, &mut values, "lv1")?;
        let material = take_materials(text, &mut values)?;
        let mut scalars = values
            .into_iter()
            .map(|(name, NamedValue { shown, line, value })| {
                let value = converted(text, value, || {
                    format!("field {shown:?} holds a number too large to read; quote a hex value")
                })?;
                Ok(TomlScalar {
                    name,
                    shown,
                    line,
                    value,
                })
            })
            .collect::<Result<Vec<_>, TomlRefusal>>()?;
        // The map holds the names in alphabetical order, and a conflict of
        // two of them names the earlier line first.
        scalars.sort_by_key(|scalar| scalar.line);
        Ok(Self {
            scepkg,
            app,
            npdrm,
            lv2,
            lv1,
            material,
            scalars,
        })
    }
}

/// The field name `name` of `text` as a refusal shows it: its
/// [`redacted_name`], or only its length when the file writes it with a
/// backslash. An escape such as `\x5a` spells a byte of a key, and the name
/// then holds that byte as a character.
fn shown_field(text: &str, name: &Spanned<DeString<'_>>) -> String {
    let written = text.get(name.span());
    if written.is_some_and(|written| !written.contains('\\')) {
        redacted_name(name.get_ref())
    } else {
        length_only(name.get_ref())
    }
}

/// The tables under `name`, before a conversion takes them.
fn tables<'v, 't>(
    values: &'v NamedValues<'t>,
    name: &str,
) -> impl Iterator<Item = &'v DeTable<'t>> {
    let rows = values
        .get(name)
        .and_then(|named| named.value.get_ref().as_array());
    rows.into_iter()
        .flat_map(|rows| rows.iter())
        .filter_map(|row| row.get_ref().as_table())
}

/// Takes the `[[material]]` tables.
fn take_materials(
    text: &str,
    values: &mut NamedValues<'_>,
) -> Result<Vec<PlacedMaterial>, TomlRefusal> {
    let shape = || {
        "[[material]] is an array of tables whose fields, `kind` included, are strings".to_string()
    };
    // A flattened field loses its place, and the conversion would then name
    // the line of the table.
    let not_text = tables(values, "material")
        .flat_map(|row| row.values())
        .find(|value| !value.get_ref().is_str());
    if let Some(value) = not_text {
        return Err(refusal_at(text, Some(value.span()), shape()));
    }
    let shown: Vec<BTreeMap<String, String>> = tables(values, "material")
        .map(|row| {
            row.keys()
                .map(|name| (name.get_ref().to_string(), shown_field(text, name)))
                .collect()
        })
        .collect();
    let rows: Vec<Spanned<TomlMaterial>> = take_table_array(text, values, "material", shape)?;
    // A row that is not a table fails the conversion, so each row has its names.
    Ok(rows
        .into_iter()
        .zip(shown)
        .map(|(row, shown)| (line_of(text, &row.span()), shown, row.into_inner()))
        .collect())
}

/// Takes the keyset tables under `name`, naming a field they do not have.
fn take_keysets(
    text: &str,
    values: &mut NamedValues<'_>,
    name: &str,
) -> Result<Vec<PlacedKeyset>, TomlRefusal> {
    let unknown = tables(values, name)
        .flat_map(|row| row.keys())
        .find(|field| !KEYSET_FIELDS.contains(&field.get_ref().as_ref()));
    if let Some(field) = unknown {
        return Err(refusal_at(
            text,
            Some(field.span()),
            format!(
                "[[{name}]] has no field {:?} (fields: {})",
                shown_field(text, field),
                KEYSET_FIELDS.join(", ")
            ),
        ));
    }
    let rows: Vec<Spanned<TomlSelfKey>> = take_table_array(text, values, name, || {
        format!(
            "[[{name}]] is an array of tables with string fields `erk` and `riv`; \
             `version` and `label` are strings, `revision` a string or an integer up to 0x7fff"
        )
    })?;
    Ok(rows
        .into_iter()
        .map(|row| (line_of(text, &row.span()), row.into_inner()))
        .collect())
}

fn take_table_array<T: DeserializeOwned>(
    text: &str,
    values: &mut NamedValues<'_>,
    name: &str,
    shape: impl FnOnce() -> String,
) -> Result<Vec<T>, TomlRefusal> {
    values
        .remove(name)
        .map(|rows| converted(text, rows.value, shape))
        .transpose()
        .map(|rows| rows.unwrap_or_default())
}

/// `value` as a `T`, or a refusal at its place that says `shape`.
fn converted<T: DeserializeOwned>(
    text: &str,
    value: Spanned<DeValue<'_>>,
    shape: impl FnOnce() -> String,
) -> Result<T, TomlRefusal> {
    T::deserialize(toml::de::ValueDeserializer::from(value))
        .map_err(|e| refusal_at(text, e.span(), shape()))
}

/// The refusal `message` at the start of `span` in `text`.
fn refusal_at(text: &str, span: Option<Range<usize>>, message: String) -> TomlRefusal {
    let Some(before) = span.and_then(|span| text.get(..span.start)) else {
        return TomlRefusal::Unplaced { message };
    };
    let line_start = before.rfind('\n').map_or(0, |newline| newline + 1);
    // An editor gives a byte order mark no column.
    let in_line = before[line_start..].trim_start_matches('\u{feff}');
    TomlRefusal::At {
        line: line_after(before),
        column: in_line.chars().count() + 1,
        message,
    }
}

/// The 1-based line of `text` that `span` starts on.
fn line_of(text: &str, span: &Range<usize>) -> usize {
    line_after(text.get(..span.start).unwrap_or_default())
}

/// The 1-based line of the text that follows `before`.
fn line_after(before: &str) -> usize {
    before.matches('\n').count() + 1
}

/// A lossless record for key material with no current decrypt-path consumer.
#[derive(Deserialize)]
struct TomlMaterial {
    kind: String,
    #[serde(default)]
    label: String,
    #[serde(flatten)]
    components: BTreeMap<String, String>,
}

impl Loader {
    pub(super) fn ingest_toml(
        &mut self,
        at: Provenance,
        bytes: &[u8],
    ) -> Result<(), KeyVaultError> {
        let parsed = utf8_text(bytes)
            .and_then(TomlVault::parse)
            .map_err(|source| KeyVaultError::Toml {
                at: at.clone(),
                source,
            })?;
        for scalar in parsed.scalars {
            let at = Provenance::at(&at.path, scalar.line);
            let (name, shown) = (scalar.name, scalar.shown);
            let raw = toml_scalar_bytes(&at, &name, &shown, scalar.value)?;
            match classify_name(&name, Some(raw.len())) {
                NameClass::Scalar(slot) => self.add_scalar(slot, raw, &shown, at)?,
                NameClass::Half { kind, part, label } => self.add_half(
                    kind,
                    part,
                    label,
                    PendingHalf {
                        bytes: raw,
                        what: shown,
                        at,
                    },
                    true,
                )?,
                NameClass::Unknown => {
                    return Err(KeyVaultError::UnknownName { at, name: shown });
                }
            }
        }
        for (kind, entries) in [
            (Kind::Scepkg, parsed.scepkg),
            (Kind::Class(SelfClass::App), parsed.app),
            (Kind::Class(SelfClass::Npdrm), parsed.npdrm),
            (Kind::Class(SelfClass::Lv2), parsed.lv2),
            (Kind::Class(SelfClass::Lv1), parsed.lv1),
        ] {
            for (line, entry) in entries {
                let at = Provenance::at(&at.path, line);
                let key = SelfKey {
                    erk: fixed(&at, &format!("[[{kind}]] erk"), &entry.erk)?,
                    riv: fixed(&at, &format!("[[{kind}]] riv"), &entry.riv)?,
                };
                let label = keyset_label(&at, kind, entry)?;
                self.add_keyset(kind, Some(&label), key, at)?;
            }
        }
        for (line, shown, entry) in parsed.material {
            self.ingest_material(&Provenance::at(&at.path, line), &shown, entry)?;
        }
        Ok(())
    }

    /// Validate one `[[material]]` table and add it to the vault. `shown`
    /// gives the [`shown_field`] of each of its field names.
    fn ingest_material(
        &mut self,
        at: &Provenance,
        shown: &BTreeMap<String, String>,
        entry: TomlMaterial,
    ) -> Result<(), KeyVaultError> {
        if entry.kind.trim().is_empty() || !is_ascii_ident(&entry.kind) {
            return Err(toml_refusal(
                at,
                "[[material]] kind must be an ASCII identifier".to_string(),
            ));
        }
        let mut components = Vec::new();
        for (name, value) in entry.components {
            if name == "kind" || name == "label" {
                continue;
            }
            let shown = shown
                .get(&name)
                .map_or_else(|| length_only(&name), String::clone);
            if !is_ascii_ident(&name) {
                return Err(toml_refusal(
                    at,
                    format!("[[material]] component {shown:?} must be an ASCII identifier"),
                ));
            }
            components.push((name, decode_named_hex(at, &shown, &value)?));
        }
        if components.is_empty() {
            return Err(toml_refusal(
                at,
                "[[material]] needs at least one component".to_string(),
            ));
        }
        if let Some(key) = lv1_material_key(&entry.kind, &entry.label, &components) {
            self.add_keyset(
                Kind::Class(SelfClass::Lv1),
                Some(&entry.label),
                key,
                at.clone(),
            )?;
        }
        self.vault.material.push((
            CryptoMaterial {
                kind: entry.kind,
                label: entry.label,
                components,
            },
            at.clone(),
        ));
        Ok(())
    }
}

/// The LV1 keyset a preserved `[[material]]` row of kind `lv1` holds.
///
/// Every row remains in the material list.
fn lv1_material_key(kind: &str, label: &str, components: &[(String, Vec<u8>)]) -> Option<SelfKey> {
    if kind != "lv1" {
        return None;
    }
    Lv2Versions::parse(label)?;
    let component = |name: &str| {
        components
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, bytes)| bytes.as_slice())
    };
    Some(SelfKey {
        erk: component("erk")?.try_into().ok()?,
        riv: component("riv")?.try_into().ok()?,
    })
}

/// The bytes of a top-level scalar: a hex string or a byte array. `shown`
/// is the [`shown_field`] of its name.
fn toml_scalar_bytes(
    at: &Provenance,
    name: &str,
    shown: &str,
    value: toml::Value,
) -> Result<Vec<u8>, KeyVaultError> {
    match value {
        toml::Value::String(s) => decode_named_hex(at, shown, &s),
        toml::Value::Array(items) => toml_byte_array(at, shown, &items),
        _ if classify_name(name, None) == NameClass::Unknown => Err(KeyVaultError::UnknownName {
            at: at.clone(),
            name: shown.to_string(),
        }),
        other => Err(toml_refusal(
            at,
            format!(
                "field {shown:?} must be a hex string or byte array, not {}",
                other.type_str()
            ),
        )),
    }
}

/// A byte array of integers in `0..=255`; `shown` is the field's
/// [`shown_field`].
fn toml_byte_array(
    at: &Provenance,
    shown: &str,
    items: &[toml::Value],
) -> Result<Vec<u8>, KeyVaultError> {
    let mut raw = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        match item {
            toml::Value::Integer(i) if (0..=255).contains(i) => raw.push(*i as u8),
            toml::Value::Integer(_) => {
                return Err(toml_refusal(
                    at,
                    format!("field {shown:?}: byte array element {index} is outside 0..=255"),
                ))
            }
            other => {
                return Err(toml_refusal(
                    at,
                    format!(
                        "field {shown:?}: byte array element {index} is {}, not an integer",
                        other.type_str()
                    ),
                ))
            }
        }
    }
    Ok(raw)
}

/// The label a keyset table names: an LV2 `version`, an APP or NPDRM
/// `revision`, or else its free `label`.
fn keyset_label(at: &Provenance, kind: Kind, entry: TomlSelfKey) -> Result<String, KeyVaultError> {
    // The `[[scepkg]]` schema has no `version`, so the loader refuses one
    // the way the parser refuses a field it does not know.
    let wrong_label = |expected, found| match kind {
        Kind::Class(class) => KeyVaultError::WrongLabelKind {
            at: at.clone(),
            class,
            expected,
            found,
        },
        Kind::Scepkg => toml_refusal(
            at,
            format!("[[scepkg]] takes no {found}; the field applies to [[lv2]] and [[lv1]] only"),
        ),
    };
    match (kind, entry.revision, entry.version) {
        (Kind::Class(class), Some(_), _) if class.is_version_labeled() => {
            Err(wrong_label("version", "revision"))
        }
        (Kind::Class(class), None, Some(v)) if class.is_version_labeled() => {
            if Lv2Versions::parse(&v).is_none() {
                return Err(KeyVaultError::BadVersion {
                    at: at.clone(),
                    value: redacted_label(&v),
                });
            }
            Ok(v)
        }
        (_, _, Some(_)) => Err(wrong_label("revision", "version")),
        (_, Some(TomlRevision::Int(i)), None) => {
            let revision = u16::try_from(i)
                .ok()
                .filter(|r| *r <= 0x7FFF)
                .ok_or_else(|| KeyVaultError::BadRevision {
                    at: at.clone(),
                    value: redacted_label(&i.to_string()),
                })?;
            Ok(format!("0x{revision:04x}"))
        }
        (_, Some(TomlRevision::Text(s)), None) => {
            if parse_revision(&s).is_none() {
                return Err(KeyVaultError::BadRevision {
                    at: at.clone(),
                    value: redacted_label(&s),
                });
            }
            Ok(s)
        }
        (_, None, None) => Ok(entry.label.unwrap_or_default()),
    }
}

/// Whether every byte of `s` is an ASCII letter, digit or underscore.
fn is_ascii_ident(s: &str) -> bool {
    s.bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

/// A `keys.toml` refusal the parser itself would not raise.
fn toml_refusal(at: &Provenance, message: String) -> KeyVaultError {
    KeyVaultError::Toml {
        at: at.clone(),
        source: TomlRefusal::Unplaced { message },
    }
}

/// `bytes` as text, or a refusal at the first byte that is not UTF-8.
fn utf8_text(bytes: &[u8]) -> Result<&str, TomlRefusal> {
    std::str::from_utf8(bytes).map_err(|e| {
        let end = e.valid_up_to();
        let valid = String::from_utf8_lossy(&bytes[..end]);
        refusal_at(&valid, Some(end..end), "not UTF-8 text".to_string())
    })
}

fn fixed<const N: usize>(
    at: &Provenance,
    what: &str,
    text: &str,
) -> Result<[u8; N], KeyVaultError> {
    let bytes = decode_named_hex(at, what, text)?;
    bytes
        .as_slice()
        .try_into()
        .map_err(|_| KeyVaultError::WrongLength {
            at: at.clone(),
            what: what.to_string(),
            got: bytes.len(),
            want: N,
        })
}

impl KeyVault {
    /// The vault as a `keys.toml`, the form `keys import` writes.
    #[must_use]
    pub fn to_toml(&self) -> String {
        let mut out = String::new();
        out.push_str("# CellGov key vault. Hex values; edit or re-import to change.\n\n");
        for slot in Slot::ALL {
            if let Some((bytes, _)) = self.scalars.get(&slot) {
                out.push_str(&format!("{} = \"{}\"\n", slot.name(), hex(bytes)));
            }
        }
        for entry in &self.scepkg {
            out.push_str("\n[[scepkg]]\n");
            push_self_key_body(&mut out, &entry.key);
        }
        for (class, table) in [(SelfClass::App, &self.app), (SelfClass::Npdrm, &self.npdrm)] {
            for (revision, entry) in &table.labeled {
                out.push_str(&format!("\n[[{class}]]\nrevision = 0x{revision:04x}\n"));
                push_self_key_body(&mut out, &entry.key);
            }
            for entry in &table.unlabeled {
                out.push_str(&format!(
                    "\n[[{class}]]\nlabel = {}\n",
                    toml_string(&entry.label)
                ));
                push_self_key_body(&mut out, &entry.key);
            }
        }
        for (class, table) in [(SelfClass::Lv2, &self.lv2), (SelfClass::Lv1, &self.lv1)] {
            for (versions, entry) in &table.labeled {
                out.push_str(&format!("\n[[{class}]]\nversion = \"{versions}\"\n"));
                push_self_key_body(&mut out, &entry.key);
            }
            for entry in &table.unlabeled {
                out.push_str(&format!(
                    "\n[[{class}]]\nlabel = {}\n",
                    toml_string(&entry.label)
                ));
                push_self_key_body(&mut out, &entry.key);
            }
        }
        for (material, _) in &self.material {
            out.push_str(&format!(
                "\n[[material]]\nkind = {}\nlabel = {}\n",
                toml_string(&material.kind),
                toml_string(&material.label)
            ));
            for (name, bytes) in &material.components {
                out.push_str(&format!("{name} = \"{}\"\n", hex(bytes)));
            }
        }
        out
    }
}

fn push_self_key_body(out: &mut String, key: &SelfKey) {
    out.push_str(&format!(
        "erk = \"{}\"\nriv = \"{}\"\n",
        hex(&key.erk),
        hex(&key.riv)
    ));
}

fn toml_string(s: &str) -> String {
    let escaped: String = s
        .chars()
        .flat_map(|c| match c {
            '"' => vec!['\\', '"'],
            '\\' => vec!['\\', '\\'],
            c if c.is_control() => format!("\\u{:04X}", c as u32).chars().collect(),
            c => vec![c],
        })
        .collect();
    format!("\"{escaped}\"")
}
