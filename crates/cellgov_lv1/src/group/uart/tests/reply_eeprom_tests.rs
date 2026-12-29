use super::*;
use crate::group::uart::eeprom::EEPROM_OFFSET_PART;

/// The dispatcher manager's port [OFW-4.93 lv1 a:0x5B7E7C-0x5B7E80].
const PORT: u64 = 10;

/// The authority id that one getter of the 4.93 kernel gives with
/// [`KERNEL_OFFSET`]
/// [OFW-4.93 lv2_kernel a:0x800000000004fadc-0x800000000004fafc].
const KERNEL_AUTHORITY: u64 = 0x1050_0000_0300_0001;

/// The EEPROM offset that the getter asks for
/// [OFW-4.93 lv2_kernel a:0x800000000004fadc-0x800000000004fafc].
const KERNEL_OFFSET: u32 = 0x48C0A;

/// The request that reads a byte.
const READ: u64 = 0x600B;

/// The request that writes a byte.
const WRITE: u64 = 0x600C;

/// A header with tag 2 for service 0x6000, with `request` request bytes
/// and `reply` reply bytes.
fn header(request: u32, reply: u32) -> PendingRequest {
    let mut header = [0, 0, 0, 2, 0, 0, 0x60, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    header[8..12].copy_from_slice(&request.to_be_bytes());
    header[12..].copy_from_slice(&reply.to_be_bytes());
    PendingRequest::empty(PORT).with(&header)
}

/// `bytes` request bytes of request `id` with the authority id
/// `authority` for the EEPROM offset `offset`, with the byte value 0xA5 in
/// each other byte. Each field that ends past `bytes` is cut.
fn body(id: u64, authority: u64, offset: u32, bytes: usize) -> Vec<u8> {
    let mut body = vec![0xA5u8; 0x40];
    body[..8].copy_from_slice(&id.to_be_bytes());
    body[8..16].copy_from_slice(&0x6000u64.to_be_bytes());
    body[32..40].copy_from_slice(&authority.to_be_bytes());
    body[40..44].copy_from_slice(&offset.to_be_bytes());
    body.truncate(bytes);
    body
}

#[test]
fn an_eeprom_request_gets_the_status_at_16_and_the_byte_at_48_over_the_request_bytes() {
    // The kernel reads the status, the offset and the byte at these places
    // [OFW-4.93 lv2_kernel a:0x8000000000212d44-0x8000000000212d6c]
    // [OFW-4.93 lv2_kernel a:0x8000000000221e00-0x8000000000221e34].
    // The dispatcher manager writes the partition's id at +24
    // [OFW-4.93 lv1 a:0x5BDA54-0x5BDA78].
    // The status 0 of a read follows from the console capture
    // `lv2_eeprom_flag_kept`. The byte of a read is the value in a private
    // backup of the reference console. The reply to a write holds the byte of
    // the request [OFW-4.93 lv1 a:0x4FDC18-0x4FDC48].
    // For an offset that is not in lv1's list, both requests get the status 9
    // [OFW-4.93 lv1 a:0x4F2D50-0x4F2D5C] [OFW-4.93 lv1 a:0x4F52AC-0x4F52B8]
    // and the byte of the request [OFW-4.93 lv1 a:0x4FDF08-0x4FDF18].
    // Facts: `lv1.uart.kernel_s_eeprom_request.console_flag`,
    // `lv1.uart.kernel_s_eeprom_request.console_byte`,
    // `lv1.repository.eeprom_flags.hddcopy_byte`,
    // `topic:lv1.uart.eeprom_bytes`.
    let cases = [
        (READ, 0, 9, 0xA5),
        (READ, KERNEL_OFFSET, 0, 0xFF),
        (READ, 0x48C0B, 9, 0xA5),
        (READ, 0x48C17, 9, 0xA5),
        (READ, 0x48C18, 0, 0),
        (READ, 0x48C1B, 0, 1),
        (READ, 0x48C1C, 0, 0),
        (READ, 0x48C1F, 0, 0),
        (READ, 0x48C20, 9, 0xA5),
        (READ, 0x48C42, 0, 0xFF),
        (WRITE, 0x48C0B, 9, 0xA5),
        (WRITE, 0x48C18, 0, 0xA5),
        (WRITE, 0x48C1F, 0, 0xA5),
    ];
    for (id, offset, status, byte) in cases {
        let request = body(id, KERNEL_AUTHORITY, offset, 0x38);
        let mut echoed = request.clone();
        echoed[16..20].copy_from_slice(&[0, 0, 0, status]);
        echoed[24..32].copy_from_slice(&0x1070_0000_0200_0001u64.to_be_bytes());
        echoed[48] = byte;
        let mut expected = vec![0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x38];
        expected.extend_from_slice(&echoed);
        assert_eq!(
            dispatcher_reply("4.93", &header(0x38, 0x38), &request),
            Ok(expected),
            "{id:#x} {offset:#x}"
        );
    }
}

#[test]
fn an_eeprom_request_that_no_source_answers_gets_the_part_that_is_missing() {
    const ID: u64 = KERNEL_AUTHORITY;
    // A request of 0x27 bytes ends inside the authority id, and one of 0x28
    // bytes ends right after it. One of 0x2B bytes ends inside the offset
    // field, and one of 0x30 bytes ends before the byte. A request with a wrong
    // authority id and a wrong offset or count gets the authority part. lv1
    // makes its access check before the service gets the request
    // [OFW-4.93 lv1 a:0x5BDA54-0x5BDB18].
    let cases = [
        (READ, "4.92", ID, KERNEL_OFFSET, 0x38, 0x38, REQUEST_PART),
        (READ, "4.93", 0, 0, 0x38, 0x38, AUTHORITY_PART),
        (READ, "4.93", 0, KERNEL_OFFSET, 0x27, 0x38, SIZE_PART),
        (READ, "4.93", 0, KERNEL_OFFSET, 0x28, 0x38, AUTHORITY_PART),
        (READ, "4.93", 0, KERNEL_OFFSET, 0x38, 0x38, AUTHORITY_PART),
        (READ, "4.93", ID, 0x48C06, 0x38, 0x38, EEPROM_OFFSET_PART),
        (READ, "4.93", ID, KERNEL_OFFSET, 8, 0x38, SIZE_PART),
        (READ, "4.93", ID, KERNEL_OFFSET, 0x2B, 0x38, SIZE_PART),
        (READ, "4.93", ID, KERNEL_OFFSET, 0x38, 0x40, SIZE_PART),
        (READ, "4.93", ID, KERNEL_OFFSET, 0x40, 0x38, SIZE_PART),
        (READ, "4.93", ID, 0x48C0B, 0x30, 0x38, SIZE_PART),
        (READ, "4.93", ID, 0x48C0B, 0x38, 0x40, SIZE_PART),
        (
            READ,
            "4.93",
            ID + 1,
            KERNEL_OFFSET,
            0x38,
            0x38,
            AUTHORITY_PART,
        ),
        (WRITE, "4.92", ID, KERNEL_OFFSET, 0x38, 0x38, REQUEST_PART),
        (WRITE, "4.93", 0, 0x48C42, 0x38, 0x38, AUTHORITY_PART),
        (WRITE, "4.93", ID, 0x48C06, 0x38, 0x38, EEPROM_OFFSET_PART),
        (WRITE, "4.93", ID, 0x48C18, 0x30, 0x38, SIZE_PART),
        (WRITE, "4.93", ID, 0x48C18, 0x38, 0x40, SIZE_PART),
    ];
    assert_eq!(cases.len(), 18);
    for (id, firmware, authority, offset, request, reply, part) in cases {
        let of_offset = part == EEPROM_OFFSET_PART;
        assert_eq!(
            dispatcher_reply(
                firmware,
                &header(request, reply),
                &body(id, authority, offset, request as usize)
            ),
            Err(NoReply::Unsourced(Unsourced {
                service: 0x6000,
                request: Some(id),
                authority: (part == AUTHORITY_PART).then_some(authority),
                eeprom_offset: of_offset.then_some(offset),
                part,
            })),
            "{id:#x} {firmware} {authority:#x} {offset:#x} {request:#x} {reply:#x}"
        );
    }
}
