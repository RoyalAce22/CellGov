//! The 4.93 hypervisor's answers to the kernel's `construct_io_irq_outlet`
//! calls, held to the `lv1_io_irq_outlet_ids` capture of the outlets that
//! lv1 bound to device interrupts on the reference console.

use super::tests::{boot_ports, boot_spes, table};
use super::*;
use crate::group::spe::SpeChange;
use crate::Hypervisor;
use cellgov_event::UnitId;
use cellgov_ps3_abi::lv1::io_irq_outlet::{IO_IRQ_OUTLET_CAPTURE, PORT_SETUP_SC};
use cellgov_time::GuestTicks;

/// The global that holds the io irq table T
/// [OFW-4.93 lv1 a:0x2C06AC-0x2C06B8] [OFW-4.93 lv1 a:0x357718-0x35771C].
const TABLE_GLOBAL: u64 = 0x37_40E0;

/// The offset in T of the outlet of interrupt id 0. Interrupt id `id` is
/// 24 x `id` higher [OFW-4.93 lv1 a:0x2C03F8-0x2C0424]
/// [OFW-4.93 lv1 a:0x2BEDD4].
const ENTRY_OFFSET: u64 = 40;

/// The offset in an object of its id in the partition's object table
/// [OFW-4.93 lv1 a:0x2CC6DC-0x2CC6EC].
const ID_OFFSET: u64 = 72;

/// The doubleword at `address` in the file `name` of the peek capture
/// directory `dir`. Panics
/// unless the file holds a row for it and both reads of it agree.
fn captured(dir: &std::path::Path, name: &str, address: u64) -> u64 {
    let path = dir.join(name);
    let file = path.display().to_string();
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{file}: {e}"));
    let mut lines = text.lines();
    assert_eq!(
        lines.next(),
        Some("address\treads\tagree\tdoubleword"),
        "{file}: header"
    );
    let hex = |cell: &str| {
        let digits = cell
            .strip_prefix("0x")
            .unwrap_or_else(|| panic!("{file}: {cell} is not 0x hex"));
        u64::from_str_radix(digits, 16).unwrap_or_else(|e| panic!("{file}: {cell}: {e}"))
    };
    let row: Vec<&str> = lines
        .map(|line| line.split('\t').collect::<Vec<_>>())
        .find(|row| row.first().map(|cell| hex(cell)) == Some(address))
        .unwrap_or_else(|| panic!("{file}: no row for {address:#x}"));
    assert_eq!(row.len(), 4, "{file}: {address:#x} columns");
    assert_eq!(row[1..3], ["2", "yes"], "{file}: {address:#x}");
    hex(row[3])
}

/// Each interrupt id whose console table entry holds an outlet, with that
/// outlet's id, in interrupt id order, or `None` when the capture is absent
/// under the reference profile.
fn console_outlet_ids() -> Option<Vec<(u64, u64)>> {
    let dir = cellgov_micro_suite::reference_peek_dir!(IO_IRQ_OUTLET_CAPTURE)?;
    let table = captured(&dir, "table.tsv", TABLE_GLOBAL);
    let outlets = (0..=IO_IRQ_INTERRUPT_ID_MAX)
        .map(|id| {
            (
                id,
                captured(&dir, "entries.tsv", table + ENTRY_OFFSET + 24 * id),
            )
        })
        .filter(|&(_, outlet)| outlet != 0)
        .map(|(id, outlet)| (id, captured(&dir, "outlets.tsv", outlet + ID_OFFSET)))
        .collect();
    Some(outlets)
}

fn kernel_call(interrupt: u64) -> HypercallRequest {
    let mut inputs = [0; 8];
    inputs[0] = interrupt;
    HypercallRequest {
        unit: UnitId::new(1),
        number: CONSTRUCT_IO_IRQ_OUTLET,
        inputs,
        pc: PORT_SETUP_SC,
        lr: 0,
        thread: Some(1),
        problem_state: false,
        tick: GuestTicks::new(0),
    }
}

#[test]
fn the_kernels_calls_for_the_console_bound_interrupt_ids_get_the_console_outlet_ids() {
    let Some(console) = console_outlet_ids() else {
        return;
    };
    assert_eq!(console.len(), 4);
    let mut ports = boot_ports();
    let spes = boot_spes();
    for &(interrupt, id) in &console {
        let disposition =
            construct_outlet(&kernel_call(interrupt), Some("4.93"), table(&ports, &spes));
        let HypercallDisposition::Answered(answer) = disposition else {
            panic!("interrupt {interrupt}: refused");
        };
        assert_eq!(answer.r3, 0, "interrupt {interrupt}");
        assert_eq!(
            answer.outputs(),
            Some([id, 0, 0, 0, 0, 0, 0]),
            "interrupt {interrupt}"
        );
        ports.construct_outlet(EventReceivePort::new(id));
    }
}

#[test]
fn the_kernels_calls_sent_through_the_hypervisor_bind_each_console_interrupt_id_to_its_console_outlet(
) {
    let Some(console) = console_outlet_ids() else {
        return;
    };
    assert_eq!(console.len(), 4);
    let mut hv = Hypervisor::new();
    hv.hold_boot_address_space();
    hv.set_firmware("4.93");
    let boot = boot_ports();
    for port in boot.ports().values() {
        hv.apply_change_unchecked(InterruptChange::PortConstructed(*port).into());
    }
    for outlet in boot.outlets().values() {
        hv.apply_change_unchecked(InterruptChange::OutletConstructed(*outlet).into());
    }
    for spe in boot_spes().spes().values() {
        hv.apply_change_unchecked(SpeChange::Constructed(*spe).into());
    }
    for &(interrupt, id) in &console {
        let HypercallDisposition::Answered(answer) = hv.dispatch(&kernel_call(interrupt)) else {
            panic!("interrupt {interrupt}: refused: {:?}", hv.refusal());
        };
        assert_eq!(
            answer.outputs(),
            Some([id, 0, 0, 0, 0, 0, 0]),
            "interrupt {interrupt}"
        );
        assert!(
            hv.event_receive_ports().outlet(id).is_some(),
            "interrupt {interrupt}: outlet {id} kept"
        );
    }
    let bound: Vec<(u64, u64)> = hv
        .groups()
        .interrupt()
        .bindings()
        .outlets()
        .iter()
        .map(|(&interrupt, &outlet)| (interrupt, outlet))
        .collect();
    assert_eq!(bound, console);
}
