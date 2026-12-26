//! The refusals and the identity of [`SelfSegmentService`]. The decryption
//! itself has its tests in `cellgov_install`, on constructed keys, and in the
//! installed firmware suite.

use std::path::Path;

use cellgov_install::keys::KeyVaultError;

use super::*;

struct Vault(Result<KeyVault, KeyVaultError>);

impl KeyVaultSource for Vault {
    fn vault_for(&self, bytes: &[u8]) -> Result<&KeyVault, &KeyVaultError> {
        assert_eq!(bytes, SCE_MAGIC, "the vault of an encrypted image");
        self.0.as_ref()
    }
}

/// A vault with a keyset for each of `revisions` and `unlabeled` keysets
/// more. The first keyset holds the byte `key`, and each next one the byte
/// after it.
fn vault(revisions: &[u16], unlabeled: usize, key: u8) -> KeyVault {
    let labeled = revisions.iter().map(|r| format!("revision = {r}"));
    let loose = (0..unlabeled).map(|n| format!("label = \"loose {n}\""));
    let toml: String = (key..)
        .zip(labeled.chain(loose))
        .map(|(byte, label)| {
            let byte = format!("{byte:02x}");
            let (erk, riv) = (byte.repeat(32), byte.repeat(16));
            format!("[[app]]\n{label}\nerk = \"{erk}\"\nriv = \"{riv}\"\n")
        })
        .collect();
    KeyVault::parse(Path::new("keys.toml"), toml.as_bytes()).expect("a vault")
}

#[test]
fn a_boot_that_cannot_decrypt_has_no_service_and_says_why() {
    let unreadable = KeyVaultError::EnvEmpty;
    let reason = unreadable.to_string();
    let error = SelfSegmentService::new(&Vault(Err(unreadable))).err();
    let expected = if CAN_DECRYPT {
        SegmentServiceUnavailable::Vault { reason }
    } else {
        SegmentServiceUnavailable::DecryptDisabled
    };
    assert_eq!(error, Some(expected));
    let made = SelfSegmentService::new(&Vault(Ok(KeyVault::empty())));
    assert_eq!(made.is_ok(), CAN_DECRYPT);
}

#[test]
fn the_identity_names_the_revisions_of_a_vault_and_no_key_byte() {
    let base = identity(&vault(&[1, 4], 0, 0x11));
    let rows = [
        ("a keyset with no revision", vault(&[1, 4], 1, 0x11), false),
        ("another revision", vault(&[1, 5], 0, 0x11), false),
        ("no keyset", KeyVault::empty(), false),
        ("one revision fewer", vault(&[1], 0, 0x11), false),
        ("other key bytes", vault(&[1, 4], 0, 0x22), true),
    ];
    for (row, other, same) in rows {
        assert_eq!(identity(&other) == base, same, "{row}");
    }
    let served = SelfSegmentService::new(&Vault(Ok(vault(&[1, 4], 0, 0x11))))
        .ok()
        .map(|service| service.identity());
    assert_eq!(
        served,
        CAN_DECRYPT.then_some(base),
        "a service of the vault"
    );
}

#[test]
fn each_failure_of_the_decryption_has_its_refusal() {
    use SegmentRefusal::{Damaged, NoHostMemory, NoKey, Unsupported};
    let (index, segment, prog_idx) = (0, 0, 0);
    let damaged = |what| Damaged { what };
    let unsupported = |what| Unsupported { what };
    // Sorted by the name of the error's variant.
    let rows = [
        (
            SceError::DebugSelfUnsupported {
                revision_flags: 0x8000,
            },
            unsupported("the program segment request of a debug SELF"),
        ),
        (
            SceError::DecryptFeatureDisabled,
            unsupported("a program segment request in a build without the `decrypt` feature"),
        ),
        (SceError::KeyEnvelopePadding, NoKey),
        (
            SceError::MetadataTooSmall,
            damaged("the headers of the SELF"),
        ),
        (SceError::NoAppKey { revision: 0x1C }, NoKey),
        (
            SceError::NoCandidateOpensEnvelope {
                class: "APP",
                revision: 0x1C,
                tried: 2,
            },
            NoKey,
        ),
        (
            SceError::NotAnApplication { program_type: 5 },
            unsupported("the program segment request of a program that is not an application"),
        ),
        (
            SceError::NpdrmBadLicense { got: 4 },
            unsupported("the program segment request of an NPDRM program"),
        ),
        (
            SceError::NpdrmUnderAppOnlyPolicy {
                content_id: String::new(),
                license: 3,
            },
            unsupported("the program segment request of an NPDRM program"),
        ),
        (
            SceError::SectionInflatesPastSegment {
                index,
                prog_idx,
                p_filesz: 1,
            },
            damaged("the number of plain bytes"),
        ),
        (
            SceError::SectionOutputTooLarge { index, size: 1 },
            NoHostMemory,
        ),
        (
            SceError::SectionSizeMismatch {
                prog_idx,
                got: 1,
                expected: 2,
            },
            damaged("the number of plain bytes"),
        ),
        (
            SceError::SegmentDigest { segment },
            damaged("the digest of the segment"),
        ),
        (
            SceError::SegmentNotHashed { segment },
            unsupported("a program segment with no digest"),
        ),
        (
            SceError::SegmentPayloadSize {
                segment,
                got: 1,
                expected: 2,
            },
            damaged("the number of encrypted bytes"),
        ),
        (
            SceError::UnknownCompressionKind { index, got: 3 },
            unsupported("a program segment with an unknown compression"),
        ),
        (
            SceError::UnknownEncryptionKind { index, got: 2 },
            unsupported("a program segment with an unknown encryption"),
        ),
        (
            SceError::ZlibDecompress {
                index,
                source: std::io::ErrorKind::InvalidData.into(),
            },
            damaged("the compressed bytes"),
        ),
    ];
    for (error, expected) in rows {
        assert_eq!(refusal(&error), expected, "{error}");
    }
}
