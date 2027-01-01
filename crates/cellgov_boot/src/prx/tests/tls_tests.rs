//! What TLS pre-init refuses, and what the reservation holds after it.

use super::*;

use cellgov_ps3_abi::format::elf::{
    ELF_EI_CLASS, ELF_EI_DATA, ELF_MAGIC, ELF_PHENTSIZE, ELF_PHENTSIZE_OFFSET, ELF_PHNUM_OFFSET,
    ELF_PHOFF_OFFSET, PHDR_P_FILESZ_OFFSET, PHDR_P_MEMSZ_OFFSET, PHDR_P_VADDR_OFFSET, PT_TLS,
};

use crate::NullSink;

/// Big-endian ELF64 header carrying exactly one PT_TLS program header.
fn elf_with_pt_tls(vaddr: u64, filesz: u64, memsz: u64) -> Vec<u8> {
    let phoff = cellgov_ps3_abi::format::elf::ELF_HEADER_SIZE;
    let mut buf = vec![0u8; phoff + ELF_PHENTSIZE];
    buf[0..ELF_MAGIC.len()].copy_from_slice(&ELF_MAGIC);
    buf[ELF_EI_CLASS] = 2; // ELFCLASS64
    buf[ELF_EI_DATA] = 2; // ELFDATA2MSB
    buf[ELF_PHOFF_OFFSET..ELF_PHOFF_OFFSET + 8].copy_from_slice(&(phoff as u64).to_be_bytes());
    buf[ELF_PHENTSIZE_OFFSET..ELF_PHENTSIZE_OFFSET + 2]
        .copy_from_slice(&(ELF_PHENTSIZE as u16).to_be_bytes());
    buf[ELF_PHNUM_OFFSET..ELF_PHNUM_OFFSET + 2].copy_from_slice(&1u16.to_be_bytes());
    let pv = phoff + PHDR_P_VADDR_OFFSET;
    let pf = phoff + PHDR_P_FILESZ_OFFSET;
    let pm = phoff + PHDR_P_MEMSZ_OFFSET;
    buf[phoff..phoff + 4].copy_from_slice(&PT_TLS.to_be_bytes());
    buf[pv..pv + 8].copy_from_slice(&vaddr.to_be_bytes());
    buf[pf..pf + 8].copy_from_slice(&filesz.to_be_bytes());
    buf[pm..pm + 8].copy_from_slice(&memsz.to_be_bytes());
    buf
}

/// An area on the first page past the 0x1000-byte memory the refusal
/// cases run in, so a template that passes every other check reaches
/// the memory bound.
fn area_past_memory() -> TlsArea {
    TlsArea::above(0x1_0000).expect("in range")
}

fn tls_refusal(vaddr: u64, filesz: u64, memsz: u64) -> Result<(), TlsError> {
    let elf = elf_with_pt_tls(vaddr, filesz, memsz);
    let mut mem = GuestMemory::new(0x1000);
    pre_init_tls(&elf, &mut mem, area_past_memory(), Place::START, &NullSink)
}

fn place(mem: &mut GuestMemory, addr: u64, bytes: &[u8]) {
    let range = ByteRange::new(GuestAddr::new(addr), bytes.len() as u64).expect("in-range");
    mem.apply_commit(range, bytes).expect("commit");
}

/// The reservation is 64 KB and the OPD owns its last 16 bytes. So the
/// first memsz whose 0x30-offset template touches the slot is
/// 0x10000 - 0x10 - 0x30 + 1.
const FIRST_OPD_REACHING_MEMSZ: u64 = 0xFFF0 - 0x30 + 1;

/// `(case, vaddr, filesz, memsz, the refusal it must name)`.
type RefusalCase = (&'static str, u64, u64, u64, fn(&TlsError) -> bool);

const REFUSAL_CASES: &[RefusalCase] = &[
    (
        "filesz past memsz is named, not indexed past the staging buffer",
        0,
        0x40,
        0x10,
        |e| {
            matches!(
                e,
                TlsError::TemplateLongerThanImage {
                    filesz: 0x40,
                    memsz: 0x10
                }
            )
        },
    ),
    (
        "a memsz that overflows the reservation offset arithmetic is named",
        0,
        0,
        u64::MAX,
        |e| matches!(e, TlsError::DestOverflow { .. }),
    ),
    (
        "a template reaching the kernel-context OPD slot is named, not silently clipped",
        0,
        0,
        FIRST_OPD_REACHING_MEMSZ,
        |e| {
            matches!(
                e,
                TlsError::TemplateOverlapsOpd {
                    opd_offset: 0xFFF0,
                    ..
                }
            )
        },
    ),
    (
        "one byte less clears the OPD slot and reaches the memory bound",
        0,
        0,
        FIRST_OPD_REACHING_MEMSZ - 1,
        |e| matches!(e, TlsError::DestOutOfRange { .. }),
    ),
    (
        "a template head sourced past the end of guest memory is named",
        0x1000,
        0x10,
        0x10,
        |e| {
            matches!(
                e,
                TlsError::SourceOutOfRange {
                    mem_len: 0x1000,
                    ..
                }
            )
        },
    ),
    (
        "filesz == memsz is well formed and passes to the guest memory bound",
        0,
        0x10,
        0x10,
        |e| matches!(e, TlsError::DestOutOfRange { .. }),
    ),
    (
        "the zero-memsz skip does not absorb a header that declares file bytes",
        0,
        0x10,
        0,
        |e| {
            matches!(
                e,
                TlsError::TemplateLongerThanImage {
                    filesz: 0x10,
                    memsz: 0
                }
            )
        },
    ),
];

#[test]
fn pre_init_tls_names_each_malformed_or_unplaceable_pt_tls() {
    assert_eq!(REFUSAL_CASES.len(), 7);
    for &(case, vaddr, filesz, memsz, is_expected) in REFUSAL_CASES {
        let got = tls_refusal(vaddr, filesz, memsz);
        assert!(
            got.as_ref().is_err_and(is_expected),
            "{case}: PT_TLS vaddr 0x{vaddr:x}, filesz 0x{filesz:x}, memsz 0x{memsz:x} \
             gave {got:?}",
        );
    }
}

#[test]
fn a_zero_memsz_pt_tls_initializes_nothing() {
    let elf = elf_with_pt_tls(0, 0, 0);
    let mut mem = GuestMemory::new(0x1000);
    assert!(pre_init_tls(&elf, &mut mem, area_past_memory(), Place::START, &NullSink).is_ok());
}

#[test]
fn pre_init_zeroes_the_header_gap_and_the_bss_tail_with_the_template() {
    const VADDR: u64 = 0x1000;
    let elf = elf_with_pt_tls(VADDR, 8, 0x10);
    let area = TlsArea::above(0x2_0000).expect("in range");
    let mut mem = GuestMemory::new(area.base() as usize + 0x40);
    place(&mut mem, VADDR, &[0x11u8; 8]);
    place(&mut mem, area.base(), &[0xAAu8; 0x30]);

    pre_init_tls(&elf, &mut mem, area, Place::START, &NullSink)
        .expect("a well-formed PT_TLS initializes");

    let base = area.base() as usize;
    let bytes = mem.as_bytes();
    assert!(
        bytes[base..base + 0x30].iter().all(|b| *b == 0),
        "the per-thread header gap must not carry pre-boot bytes"
    );
    assert_eq!(
        &bytes[base + 0x30..base + 0x38],
        &[0x11u8; 8],
        "the template head lands 0x30 above the reservation base"
    );
    assert!(
        bytes[base + 0x38..base + 0x40].iter().all(|b| *b == 0),
        "the BSS tail past filesz must be zero"
    );
}
