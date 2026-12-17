use super::*;
use crate::lv1::call::lookup;
use crate::lv1::table::{table_entry, TableEntry};

/// The LV2 census of the 4.93 kernel's syscall table.
const LV2_CENSUS_493: &str = include_str!("../../../../../docs/reference/lv2/census/fw-4.93.tsv");

/// The hypercall site census: the PUP, the number and the kernel offsets
/// of its `sc` sites.
const HYPERCALL_SITES: &str =
    include_str!("../../../../../docs/reference/lv1/tables/hypercall_site.tsv");

/// The SHA-256 of the 4.93 PUP (`docs/reference/lv2/tables/pup.tsv`).
const PUP_493: &str = "158471fd834f8ea8036136b6aab43cd86c7ba73d79ca30e0af3c0fe0001cf365";

/// The effective address of the kernel's first byte.
const KERNEL_BASE: u64 = 0x8000_0000_0000_0000;

/// The census rows that `keep` selects.
fn rows(keep: impl Fn(&AudioPathRow) -> bool) -> Vec<&'static AudioPathRow> {
    AUDIO_PATH.iter().filter(|r| keep(r)).collect()
}

#[test]
fn each_syscall_handler_is_the_entry_of_the_kernels_syscall_table() {
    let syscalls = rows(|r| matches!(r.step, AudioStep::Syscall { .. }));
    assert_eq!(syscalls.len(), 12);
    let mut numbers = Vec::new();
    for row in syscalls {
        let AudioStep::Syscall { number, handler } = row.step else {
            unreachable!()
        };
        let line = format!("4.93\t{number}\timplemented\t0x{handler:016x}\tflat");
        assert!(
            LV2_CENSUS_493.lines().any(|l| l == line),
            "{row:?} is not in the census"
        );
        numbers.push(number);
    }
    numbers.sort_unstable();
    let expected: Vec<u32> = [368, 369].into_iter().chain(650..=659).collect();
    assert_eq!(numbers, expected);
}

#[test]
fn each_hypercall_site_is_a_census_site_of_its_number_with_an_lv1_handler() {
    // The names of `lv1call.h` for the numbers that the comments of the
    // rows name.
    let names = [
        (12, "connect_irq_plug_ext"),
        (15, "put_iopte"),
        (17, "disconnect_irq_plug_ext"),
        (116, "allocate_io_segment"),
        (117, "release_io_segment"),
        (162, "read_virtual_uart"),
        (163, "write_virtual_uart"),
        (212, "gpu_device_map"),
        (213, "gpu_device_unmap"),
        (228, "gpu_attribute"),
    ];
    let calls = rows(|r| matches!(r.step, AudioStep::Hypercall { .. }));
    assert_eq!(calls.len(), names.len());
    for (number, name) in names {
        let named = calls
            .iter()
            .filter(|r| matches!(r.step, AudioStep::Hypercall { number: n, .. } if n == number))
            .count();
        assert!(named >= 1, "no row for hypercall {number} {name}");
    }
    for row in calls {
        let AudioStep::Hypercall { number, site } = row.step else {
            unreachable!()
        };
        let name = names
            .iter()
            .find(|(n, _)| *n == number)
            .map(|(_, name)| *name)
            .unwrap_or_else(|| panic!("no name for {row:?}"));
        assert_eq!(lookup(number).map(|c| c.name), Some(name), "{row:?}");
        let prefix = format!("{PUP_493}\t{number}\t");
        let sites = HYPERCALL_SITES
            .lines()
            .find_map(|l| l.strip_prefix(&prefix))
            .unwrap_or_else(|| panic!("no 4.93 sites of {number}"));
        let offset = (site - KERNEL_BASE).to_string();
        assert!(sites.split(',').any(|s| s == offset), "{row:?}: {sites}");
        assert!(
            matches!(
                table_entry(row.firmware, number),
                Some(TableEntry::Handler(_))
            ),
            "{row:?}: no handler in the live table"
        );
    }
}

#[test]
fn each_register_access_is_a_register_at_its_linux_offset_and_each_register_is_accessed() {
    // The offsets of Linux `sound/ppc/snd_ps3_reg.h`: PS3_AUDIO_INTR_0,
    // INTR_EN_0, the KICK, SOURCE, DEST and DMASIZE of DMA channel 0,
    // AX_MCTRL, AX_ISBP, AX_AOBP, AX_IS, AO_3WMCTRL, and the AO_SPDCTRL
    // and AO_SPDCS of S/PDIF output 0.
    let linux_offsets: &[u64] = &[
        0x100, 0x140, 0x210, 0x214, 0x218, 0x21C, 0x4000, 0x4004, 0x4008, 0x4018, 0x6004, 0x7200,
        0x7234,
    ];
    assert_eq!(AUDIO_REGISTERS, linux_offsets);
    // The strides of the channels and of the S/PDIF outputs.
    assert_eq!(dmac(1, DMAC_KICK), 0x230);
    assert_eq!(
        dmac(DMAC_CHANNELS - 1, DMAC_DMASIZE),
        0x210 + 9 * 0x20 + 0xC
    );
    assert_eq!(ao_spd(1, AO_SPDCS), 0x7434);
    let accesses = rows(|r| matches!(r.step, AudioStep::Register { .. }));
    assert_eq!(accesses.len(), 22);
    for row in &accesses {
        let AudioStep::Register { register, .. } = row.step else {
            unreachable!()
        };
        assert!(AUDIO_REGISTERS.contains(&register), "{row:?}");
    }
    for register in AUDIO_REGISTERS {
        assert!(
            accesses.iter().any(
                |r| matches!(r.step, AudioStep::Register { register: x, .. } if x == *register)
            ),
            "no access to 0x{register:x}"
        );
    }
}

#[test]
fn the_start_enables_the_interrupt_of_each_ports_interrupt_channel_only() {
    assert_eq!(AUDIO_PORTS.len(), 3);
    let enabled = AUDIO_PORTS
        .iter()
        .fold(0, |bits, p| bits | channel_interrupt(p.interrupt_channel));
    assert_eq!(enabled, START_INTERRUPT_ENABLE);
    let mut channels: Vec<u64> = AUDIO_PORTS
        .iter()
        .flat_map(|p| {
            [
                p.interrupt_channel,
                p.start_channels[0],
                p.start_channels[1],
            ]
        })
        .collect();
    channels.sort_unstable();
    assert_eq!(channels, (0..9).collect::<Vec<u64>>());
    assert!(channels.iter().all(|c| *c < DMAC_CHANNELS));
}

#[test]
fn the_start_block_is_4096_bytes_on_port_0_and_1024_on_ports_1_and_2() {
    // Bits 6 to 0 hold the number of 128-byte blocks minus 1.
    assert_eq!(dma_bytes(0), 128);
    assert_eq!(dma_bytes(0x7F), 16384);
    assert_eq!(dma_bytes(0x80), 128);
    let blocks: Vec<(u32, u32)> = AUDIO_PORTS
        .iter()
        .map(|p| (p.port, dma_bytes(p.start_dmasize)))
        .collect();
    assert_eq!(blocks, [(0, 4096), (1, 1024), (2, 1024)]);
}
