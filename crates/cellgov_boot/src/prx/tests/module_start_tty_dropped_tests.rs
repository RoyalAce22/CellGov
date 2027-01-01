//! The warning about a `module_start` write whose text CellGov cannot read.

use super::*;
use crate::step_loop::run_support::Log;

#[test]
fn a_write_from_an_unreadable_buffer_gives_one_warning_with_its_buffer_and_the_reason() {
    let mut code = STORE_THEN_WRITE;
    code[3] = 0x6000_0000; // nop
    code[6] = 0x3C80_7FFF; // lis r4, 0x7FFF
    let log: Rc<Log> = Rc::default();
    run_code("tty_probe", &code, |_| {}, log.clone());
    let records = log.records.borrow();
    let failed = records
        .iter()
        .filter(|(_, record)| record.level != Level::Debug && record.level != Level::Info);
    let failed: Vec<_> = failed
        .map(|(stream, record)| (*stream, record.level, record.event.name))
        .collect();
    assert_eq!(failed, [(Stream::Warnings, Level::Warn, "tty_dropped")]);
    let texts = log.texts("tty_dropped");
    let start = "sys_tty_write: dropped 4 bytes at 0x7fff0000: unmapped access at ";
    assert!(texts[0].starts_with(start), "{texts:?}");
}
