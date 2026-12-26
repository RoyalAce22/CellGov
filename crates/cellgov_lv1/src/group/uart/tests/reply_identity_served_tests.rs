use super::*;
use crate::identity::SYNTHETIC_CONSOLE_IDENTITY;

/// The dispatcher manager's port [OFW-4.93 lv1 a:0x5B7E7C-0x5B7E80].
const PORT: u64 = 10;

/// Each identity request of service 0x19000, with the counts of the
/// kernel's class for it at 4.93
/// [OFW-4.93 lv2_kernel a:0x8000000000229a74]
/// [OFW-4.93 lv2_kernel a:0x8000000000229f34].
const REQUESTS: [(u64, usize); 2] = [(0x19003, 0x38), (0x19004, 0x30)];

const TAG: u32 = 3;

const BODY: usize = DISPATCHER_HEADER_BYTES as usize;

/// A complete request `id` of service 0x19000 with `bytes` request and
/// reply bytes, and its request bytes.
///
/// Each request byte but the two ids and the kernel's authority id is
/// 0xA5, so a reply byte that the service writes differs from the byte
/// that it echoes.
fn identity_request(id: u64, bytes: usize) -> (PendingRequest, Vec<u8>) {
    let mut header = [0u8; 16];
    header[..4].copy_from_slice(&TAG.to_be_bytes());
    header[4..8].copy_from_slice(&0x19000u32.to_be_bytes());
    header[8..12].copy_from_slice(&(bytes as u32).to_be_bytes());
    header[12..].copy_from_slice(&(bytes as u32).to_be_bytes());
    let mut body = vec![0xA5u8; bytes];
    body[..8].copy_from_slice(&id.to_be_bytes());
    body[8..16].copy_from_slice(&0x19000u64.to_be_bytes());
    body[32..40].copy_from_slice(&0x1050_0000_0300_0001u64.to_be_bytes());
    (PendingRequest::empty(PORT).with(&header), body)
}

/// The data bytes of `identity` that the reply to request `id` holds.
fn identity_data(identity: &ConsoleIdentity, id: u64) -> Vec<u8> {
    match id {
        0x19003 => identity.device_id().to_vec(),
        0x19004 => identity.dispatcher_data().to_vec(),
        _ => panic!("{id:#x} is not an identity request"),
    }
}

fn data_of(reply: &[u8]) -> &[u8] {
    &reply[BODY + DISPATCHER_REPLY_DATA_OFFSET..]
}

#[test]
fn an_identity_request_gets_status_0_and_the_data_bytes_of_the_synthetic_identity() {
    for (id, bytes) in REQUESTS {
        let (pending, body) = identity_request(id, bytes);
        let mut expected = body.clone();
        expected[DISPATCHER_REPLY_STATUS_OFFSET..DISPATCHER_REPLY_STATUS_OFFSET + 4]
            .copy_from_slice(&0u32.to_be_bytes());
        // The dispatcher manager writes the partition's id
        // [OFW-4.93 lv1 a:0x5BDA54-0x5BDA78].
        expected[24..32].copy_from_slice(&0x1070_0000_0200_0001u64.to_be_bytes());
        expected[DISPATCHER_REPLY_DATA_OFFSET..]
            .copy_from_slice(&identity_data(&SYNTHETIC_CONSOLE_IDENTITY, id));
        let expected = [&dispatcher_reply_header(TAG, bytes as u32)[..], &expected].concat();
        assert_eq!(
            dispatcher_reply("4.93", &pending, &body),
            Ok(expected),
            "{id:#x}"
        );
    }
}

#[test]
fn a_changed_identity_changes_only_the_answered_data_bytes() {
    let other = ConsoleIdentity {
        product_code: 0x85,
        product_sub_code: 3,
        ..SYNTHETIC_CONSOLE_IDENTITY
    };
    for (id, bytes) in REQUESTS {
        let (pending, body) = identity_request(id, bytes);
        let synthetic =
            dispatcher_reply_with("4.93", &SYNTHETIC_CONSOLE_IDENTITY, &pending, &body).unwrap();
        let changed = dispatcher_reply_with("4.93", &other, &pending, &body).unwrap();
        assert_eq!(
            data_of(&synthetic),
            identity_data(&SYNTHETIC_CONSOLE_IDENTITY, id),
            "{id:#x}"
        );
        assert_eq!(data_of(&changed), identity_data(&other, id), "{id:#x}");
        assert_ne!(data_of(&synthetic), data_of(&changed), "{id:#x}");
        let data = BODY + DISPATCHER_REPLY_DATA_OFFSET;
        assert_eq!(synthetic.len(), changed.len(), "{id:#x}");
        assert_eq!(synthetic[..data], changed[..data], "{id:#x}");
    }
}
