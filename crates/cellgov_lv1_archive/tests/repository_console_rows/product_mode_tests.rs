//! The product mode row, against the frame of the syscall probe and the
//! committed list walk.
//!
//! The test reads only committed files.

use cellgov_ps3_abi::lv1::partition::LPAR_ID_PME;
use cellgov_ps3_abi::lv1::repository::{
    lookup, NodeSource, RepositoryKey, SecondValue, LIST_CAPTURE, PRODUCT_MODE_CAPTURE,
};

use super::captured_firmware;

#[test]
fn the_product_mode_row_is_the_byte_that_the_kernel_gave_the_probe() {
    // The kernel builds the key words with immediates
    // [OFW-4.93 lv2_kernel a:0x8000000000226464-0x8000000000226498].
    let key = RepositoryKey {
        lpar: LPAR_ID_PME,
        n1: 0x0000_0000_7373_0000,
        n2: 0x7061_7261_6d00_0000,
        n3: 0x7072_6f64_7563_7400,
        n4: 0x6d6f_6465_0000_0000,
    };
    assert_eq!(key.path(), "ss.param.product.mode");
    let firmware = captured_firmware(PRODUCT_MODE_CAPTURE);
    let node = lookup(&key, &firmware).expect("a row for ss.param.product.mode");
    assert_eq!(node.firmware, [firmware.as_str()]);
    let NodeSource::SyscallCapture { capture, offset } = node.source else {
        panic!("{} has the source {:?}", node.key, node.source);
    };
    assert_eq!(capture, PRODUCT_MODE_CAPTURE);

    let path = cellgov_micro_suite::required_capture!(capture, "cgov_frame.bin");
    let payload = cellgov_micro_suite::frame_payload(&path);
    assert_eq!(payload.len(), 16, "{}: the two words", path.display());
    let (status, buffer) = payload.split_at(8);
    assert_eq!(status, [0; 8], "the return code");
    // The kernel copies one byte, so the probe's fill stays in the rest.
    assert_eq!(buffer[1..], [0xEE; 7], "the bytes after the product mode");
    let at = usize::try_from(offset).expect("a payload offset");
    // lv1 writes a zero-extended byte as v1 and 0 as v2
    // [OFW-4.93 lv1 a:0x57C9F4-0x57CA54].
    assert_eq!(node.v1, u64::from(payload[at]));
    assert_eq!(node.v2, SecondValue::Given(0));

    // A failed read answers 0xFF too, so the list walk must hold the node.
    let list = cellgov_micro_suite::required_peek!(LIST_CAPTURE, "list.tsv");
    let text = std::fs::read_to_string(&list).unwrap_or_else(|e| panic!("{}: {e}", list.display()));
    let words = format!(
        "{firmware}\t1\t{:#018x}\t{:#018x}\t{:#018x}\t{:#018x}\t",
        key.n1, key.n2, key.n3, key.n4
    );
    let listed = text.lines().filter(|line| line.starts_with(&words));
    assert_eq!(listed.count(), 1, "{} in {}", key, list.display());
}
