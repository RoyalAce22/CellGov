use super::*;
use crate::hw::audio_output::{AudioStep, AO_SPD_STRIDE, AUDIO_PATH};
use crate::lv1::gpu::{gpu_device_real, AUDIO_REGISTER_BASE};

#[test]
fn each_control_register_holds_the_fields_of_the_word_that_lv1_stores_last() {
    // Each row: the offset, the fields of Linux
    // `sound/ppc/snd_ps3_reg.h` in the drawing of the register, and the
    // word that lv1 stores ([OFW-4.93 lv1 a:0x21F5EC-0x21F600]
    // [OFW-4.93 lv1 a:0x436F0C-0x436F94]).
    // The two status registers come last, each with a word of 0. lv1's store
    // to `AX_IS` clears each of its bits ([OFW-4.93 lv1 a:0x436F28-0x436F64]).
    // `INTR_0` is 0 because no store kicked a channel.
    let stored: [(u64, u32, u32); 7] = [
        (0x140, 0x0005_5555, 0x0000_0001),
        (0x4000, 0x0000_E03F, 0x0003_003F),
        (0x6004, 0xF1F0_FD00, 0x0040_0100),
        (0x7200, 0x89F3_0B01, 0x0040_0801),
        (0x7400, 0x89F3_0B01, 0x0040_0801),
        (0x100, 0x0005_5555, 0),
        (0x4018, 0x00CF_0CCF, 0),
    ];
    // The buffer reset of an S/PDIF output reads as 0.
    let reset = |register| u32::from(register >= 0x7200);
    let expected = stored.map(|(register, fields, word)| AudioRegisterStart {
        register,
        fields,
        value: word & fields & !reset(register),
    });
    assert_eq!(AUDIO_REGISTERS_AT_START, expected);
}

#[test]
fn each_load_reads_fields_of_its_register_that_the_census_also_names() {
    assert_eq!(AUDIO_REGISTER_READS.len(), 9);
    for read in AUDIO_REGISTER_READS {
        let start = AUDIO_REGISTERS_AT_START
            .iter()
            .find(|start| start.register == read.register);
        assert!(
            start.is_some() || read.register == dmac(0, DMAC_KICK),
            "a load of another channel register needs the fields of that register: {read:?}"
        );
        let fields = start.map_or(KICK_FIELDS, |start| start.fields);
        assert_ne!(read.kept, 0, "{read:?}");
        assert_eq!(read.kept & !fields, 0, "{read:?}");
        // The census gives the S/PDIF registers at output 0.
        let census = AUDIO_PATH.iter().any(|row| {
            let AudioStep::Register { register, .. } = row.step else {
                return false;
            };
            register == read.register || register + AO_SPD_STRIDE == read.register
        });
        assert!(census, "{read:?}");
    }
}

#[test]
fn the_region_of_gpu_device_2_starts_at_the_first_audio_register() {
    assert_eq!(gpu_device_real(2), Some(AUDIO_REGISTER_BASE + 0x100));
}
