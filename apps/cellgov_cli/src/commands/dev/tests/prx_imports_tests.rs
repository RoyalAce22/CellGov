//! Name-column formatting, source classification, and stub hints.

use super::*;

// -- fit_name_column ---------------------------------------------------

#[test]
fn fit_name_column_keeps_names_up_to_the_width_and_truncates_longer_ones() {
    let cases = [
        ("a short name", "cellFsOpen".to_string(), false),
        ("an exact-width name", "x".repeat(NAME_COLUMN_WIDTH), false),
        ("width plus one", "x".repeat(NAME_COLUMN_WIDTH + 1), true),
        ("an overlong name", "x".repeat(NAME_COLUMN_WIDTH + 10), true),
    ];
    for (name, input, truncated) in cases {
        let fit = fit_name_column(&input);
        if truncated {
            assert_eq!(fit.chars().count(), NAME_COLUMN_WIDTH, "{name}: {fit:?}");
            assert!(fit.ends_with("..."), "{name}: {fit:?}");
        } else {
            assert_eq!(fit, input, "{name}");
        }
    }
}

// -- classify_source ---------------------------------------------------

fn pad_with_elf_magic(len: usize) -> Vec<u8> {
    let mut v = vec![0u8; len];
    v[0..4].copy_from_slice(&ELF_MAGIC);
    v
}

fn pad_with_sce_magic(len: usize) -> Vec<u8> {
    let mut v = vec![0u8; len];
    v[0..4].copy_from_slice(&cellgov_ps3_abi::format::sce::SCE_MAGIC);
    v
}

#[test]
fn classify_source_routes_each_header_to_its_kind_or_refusal() {
    let header = cellgov_ps3_abi::format::elf::ELF_HEADER_SIZE;
    let mut bad_magic = vec![0u8; header];
    bad_magic[0..4].copy_from_slice(b"BAD!");
    let cases = [
        ("ELF magic", pad_with_elf_magic(header), Ok(SourceKind::Elf)),
        (
            "SCE magic",
            pad_with_sce_magic(header),
            Ok(SourceKind::SceWrapped),
        ),
        (
            "a short file with valid magic",
            ELF_MAGIC.to_vec(),
            Err(LoadError::TooSmall { len: 4 }),
        ),
        (
            "bad magic",
            bad_magic,
            Err(LoadError::BadMagic { magic: *b"BAD!" }),
        ),
    ];
    for (name, buf, expected) in cases {
        assert_eq!(classify_source(&buf), expected, "{name}");
    }
}

// -- nearest_stub_hint -------------------------------------------------

fn module(name: &str, stubs: &[(u32, u32)]) -> cellgov_ppu::prx::ImportedModule {
    cellgov_ppu::prx::ImportedModule {
        name: name.to_string(),
        functions: stubs
            .iter()
            .map(|&(nid, stub)| cellgov_ppu::prx::ImportedFunction {
                nid,
                stub_addr: stub,
            })
            .collect(),
        variables: Vec::new(),
    }
}

#[test]
fn the_nearest_stub_hint_names_the_target_module_stub_and_distance() {
    let mods = [
        module("A", &[(0x1, 0x009b_f000), (0x2, 0x009b_f100)]),
        module("B", &[(0x3, 0x009b_ff00)]),
    ];
    assert_eq!(
        nearest_stub_hint(&mods, 0x009b_ff10).as_deref(),
        Some(
            "no exact match for 0x009bff10; nearest declared stub is \
             B::0x009bff00 (distance 16 byte(s))"
        )
    );
}

#[test]
fn no_declared_stub_gives_no_hint() {
    let mods = [module("X", &[])];
    assert!(nearest_stub_hint(&mods, 0x100).is_none());
}
