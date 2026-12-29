use super::*;

/// The dispatcher manager's port [OFW-4.93 lv1 a:0x5B7E7C-0x5B7E80].
const PORT: u64 = 10;

/// The authority id of the kernel's own requests to service 0x19000
/// [OFW-4.93 lv2_kernel a:0x8000000000051f1c-0x8000000000051f34].
const KERNEL: u64 = 0x1050_0000_0300_0001;

/// The authority id of the kernel's request 0x5003
/// [OFW-4.93 lv2_kernel a:0x800000000022839c-0x80000000002283b4].
const RANDOM: u64 = 0x1070_0000_3100_0001;

/// A complete request `id` of service `service` with `bytes` request and
/// reply bytes and the authority id `authority`, and its request bytes.
/// A request of service 0x6000 names the EEPROM offset 0x48C0A.
fn request(service: u32, id: u64, bytes: u32, authority: u64) -> (PendingRequest, Vec<u8>) {
    let mut header = [0u8; 16];
    header[4..8].copy_from_slice(&service.to_be_bytes());
    header[8..12].copy_from_slice(&bytes.to_be_bytes());
    header[12..].copy_from_slice(&bytes.to_be_bytes());
    let mut body = vec![0u8; bytes as usize];
    body[..8].copy_from_slice(&id.to_be_bytes());
    body[8..16].copy_from_slice(&u64::from(service).to_be_bytes());
    body[32..40].copy_from_slice(&authority.to_be_bytes());
    if service == 0x6000 {
        body[40..44].copy_from_slice(&0x48C0Au32.to_be_bytes());
    }
    (PendingRequest::empty(PORT).with(&header), body)
}

#[test]
fn a_request_is_answered_for_each_authority_id_that_an_internal_rule_permits() {
    // lv1 makes its access check with the id before a service gets the
    // request [OFW-4.93 lv1 a:0x5BDA54-0x5BDB18]. The internal rules
    // permit these ids:
    // - each id for 0x19002 and 0x19004
    //   [OFW-4.93 lv1 a:0x5C5D00-0x5C5D0C] [OFW-4.93 lv1 a:0x5C5D24-0x5C5D30];
    // - two ids and one masked id for 0x19003
    //   [OFW-4.93 lv1 a:0x5C5CB4-0x5C5D14];
    // - one id for 0x5003 [OFW-4.93 lv1 a:0x5C5550-0x5C55B4];
    // - four ids and two masked ids for 0x600B
    //   [OFW-4.93 lv1 a:0x5C580C-0x5C5828] [OFW-4.93 lv1 a:0x5C58DC-0x5C58E8]
    //   [OFW-4.93 lv1 a:0x5C59A8-0x5C5A8C];
    // - the same ids for 0x600C
    //   [OFW-4.93 lv1 a:0x5C582C-0x5C5850] [OFW-4.93 lv1 a:0x5C58F4-0x5C5900]
    //   [OFW-4.93 lv1 a:0x5C59B8-0x5C5A90].
    let cases = [
        (0x5000, 0x5003, 0x40, 0, false),
        (0x5000, 0x5003, 0x40, KERNEL, false),
        (0x5000, 0x5003, 0x40, RANDOM, true),
        (0x5000, 0x5003, 0x40, RANDOM + 1, false),
        (0x6000, 0x600B, 0x38, 0, false),
        (0x6000, 0x600B, 0x38, KERNEL, true),
        (0x6000, 0x600B, 0x38, RANDOM, false),
        (0x6000, 0x600B, 0x38, 0x1070_0003_0000_0001, true),
        (0x6000, 0x600B, 0x38, 0x1070_0003_FC00_0001, true),
        (0x6000, 0x600B, 0x38, 0x1070_0003_FD00_0001, true),
        (0x6000, 0x600B, 0x38, 0x1070_0003_FE00_0001, false),
        (0x6000, 0x600B, 0x38, 0x1070_0003_FF00_0001, true),
        (0x6000, 0x600B, 0x38, 0x1070_0005_0100_0001, true),
        (0x6000, 0x600B, 0x38, 0x1070_0005_FF00_0001, true),
        (0x6000, 0x600C, 0x38, 0, false),
        (0x6000, 0x600C, 0x38, KERNEL, true),
        (0x6000, 0x600C, 0x38, 0x1070_0003_0000_0001, true),
        (0x6000, 0x600C, 0x38, 0x1070_0003_FC00_0001, true),
        (0x6000, 0x600C, 0x38, 0x1070_0003_FD00_0001, true),
        (0x6000, 0x600C, 0x38, 0x1070_0003_FE00_0001, false),
        (0x6000, 0x600C, 0x38, 0x1070_0003_FF00_0001, true),
        (0x6000, 0x600C, 0x38, 0x1070_0005_0100_0001, true),
        (0x6000, 0x600C, 0x38, 0x1070_0005_FF00_0001, true),
        (0x19000, 0x19002, 0x38, 0, true),
        (0x19000, 0x19002, 0x38, KERNEL, true),
        (0x19000, 0x19002, 0x38, u64::MAX, true),
        (0x19000, 0x19003, 0x38, 0, false),
        (0x19000, 0x19003, 0x38, KERNEL, true),
        (0x19000, 0x19003, 0x38, KERNEL + 1, false),
        (0x19000, 0x19003, 0x38, RANDOM, false),
        (0x19000, 0x19003, 0x38, 0x1070_0003_FF00_0001, true),
        (0x19000, 0x19003, 0x38, 0x1070_0003_FC00_0001, false),
        (0x19000, 0x19003, 0x38, 0x1070_0005_FC00_0001, true),
        (0x19000, 0x19003, 0x38, 0x107F_0005_FF00_0001, true),
        (0x19000, 0x19003, 0x38, 0x1070_0005_F800_0001, false),
        (0x19000, 0x19003, 0x38, 0x1080_0005_FC00_0001, false),
        (0x19000, 0x19004, 0x30, 0, true),
        (0x19000, 0x19004, 0x30, KERNEL, true),
        (0x19000, 0x19004, 0x30, u64::MAX, true),
    ];
    assert_eq!(cases.len(), 39);
    for (service, id, bytes, authority, answered) in cases {
        let (pending, body) = request(service, id, bytes, authority);
        let refusal = NoReply::Unsourced(Unsourced {
            service,
            request: Some(id),
            authority: Some(authority),
            eeprom_offset: None,
            part: AUTHORITY_PART,
        });
        assert_eq!(
            dispatcher_reply("4.93", &pending, &body).err(),
            (!answered).then_some(refusal),
            "{id:#x} {authority:#x}"
        );
    }
}
