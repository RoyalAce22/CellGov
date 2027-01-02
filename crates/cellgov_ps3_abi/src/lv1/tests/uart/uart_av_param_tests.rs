use super::*;

const VIDEO_PART: [u32; 12] = [
    0x0205_002C,
    0x0100_0002,
    0,
    0,
    5,
    0x2D0,
    0x1E0,
    0xC00,
    0,
    0,
    0,
    0,
];

fn av_part(port: u32, mode: u32) -> [u32; 6] {
    [0x0205_0014, 0x0001_0001, port << 16 | mode, 0, 1, 0]
}

/// An `AVB_PARAM` command with the counts `video`, `av` and `audio`, and the
/// words `parts` after them. Its own length is 0, which no function here
/// reads.
fn command(video: u32, av: u32, audio: u32, parts: &[&[u32]]) -> Vec<u8> {
    let mut words = vec![0x0205_0000, 0x0400_0001, video << 16, av << 16 | audio];
    words.extend(parts.concat());
    words.into_iter().flat_map(u32::to_be_bytes).collect()
}

#[test]
fn the_length_counts_each_part_and_a_command_with_too_many_parts_gets_0xffff() {
    // [OFW-4.93 lv1 a:0x43EAAC-0x43EB98]
    let part = av_part(0, 1);
    let av = [&part[..]; 9];
    for (counts, parts, bytes) in [
        ((0, 0, 0), &[][..], Some(16)),
        ((1, 1, 0), &[&VIDEO_PART[..], &part], Some(88)),
        ((2, 0, 1), &[&VIDEO_PART, &VIDEO_PART, &part], Some(136)),
        ((0, 4, 4), &av[..8], Some(208)),
        ((0, 1, 1), &[&part, &[0x0205_FFD4]], Some(0)),
        ((0, 1, 0), &av[..2], Some(40)),
        ((3, 0, 0), &av[..3], Some(0xFFFF)),
        ((0, 5, 0), &av[..5], Some(0xFFFF)),
        ((0, 0, 5), &av[..5], Some(0xFFFF)),
        ((0, 2, 0), &av[..1], None),
    ] {
        let (video, av, audio) = counts;
        let read = command(video, av, audio, parts);
        assert_eq!(av_param_bytes(&read), bytes, "{counts:?}");
    }
    assert_eq!(av_param_bytes(&command(0, 0, 0, &[])[..15]), None);
}

#[test]
fn an_av_part_is_valid_only_for_the_ports_and_the_video_modes_that_lv1_accepts() {
    // [OFW-4.93 lv1 a:0x4416FC-0x441750] [OFW-4.93 lv1 a:0x441830-0x441874]
    let outcome = |port, mode| av_param(&command(1, 1, 0, &[&VIDEO_PART, &av_part(port, mode)]));
    let accepted = |port| {
        (0..=0x20)
            .filter(|&mode| outcome(port, mode) != AvParam::InvalidAvPart)
            .collect::<Vec<_>>()
    };
    let every: Vec<u32> = (0..=0x17).collect();
    // The modes whose code in the table is one that the function looks for
    // [OFW-4.93 lv1 a:0x441220-0x44133C] [OFW-4.93 lv1 a:0x47213C-0x472198].
    let analog: Vec<u32> = (0..=0xC).chain([0x12]).collect();
    for (port, modes) in [
        (0, &every),
        (1, &every),
        (2, &Vec::new()),
        (0xF, &Vec::new()),
        (0x10, &analog),
        (0x11, &analog),
        (0x12, &Vec::new()),
        (0x100, &Vec::new()),
    ] {
        assert_eq!(accepted(port), *modes, "port {port:#x}");
    }
    for (port, expected) in [
        (0, AvParam::Sent),
        (1, AvParam::OtherOutput),
        (0x10, AvParam::Sent),
        (0x11, AvParam::OtherOutput),
    ] {
        assert_eq!(outcome(port, 0), expected, "port {port:#x}");
    }
}

#[test]
fn an_av_param_with_other_parts_is_told_apart() {
    let (hdmi, multi, bad) = (av_part(0, 1), av_part(0x10, 0), av_part(2, 0));
    let mut formatted = VIDEO_PART;
    formatted[8] = 1;
    let mut old = VIDEO_PART;
    old[0] = 0x0204_002C;
    let mut one_byte_short = VIDEO_PART;
    one_byte_short[0] = 0x0204_002B;
    let short = |version: u32| [version << 16 | 0x14, 0x0100_0002, 0, 0, 0, 0];
    let zero = av_part(0, 0);
    let flagged = |port, flags: u32| {
        let mut part = av_part(port, 1);
        part[5] = flags << 16;
        part
    };
    for (counts, parts, expected) in [
        ((0, 2, 0), &[&hdmi[..], &multi][..], AvParam::Sent),
        ((0, 2, 0), &[&hdmi, &bad], AvParam::InvalidAvPart),
        ((0, 3, 0), &[&hdmi, &multi, &hdmi], AvParam::OtherOutput),
        ((0, 1, 1), &[&hdmi, &bad], AvParam::Sent),
        ((1, 0, 0), &[&VIDEO_PART], AvParam::NoAvPart),
        // [OFW-4.93 lv1 a:0x43F754-0x43F784]
        ((1, 1, 0), &[&old, &hdmi], AvParam::Sent),
        ((1, 1, 0), &[&short(0x204), &zero], AvParam::ChangedBytes),
        ((1, 1, 0), &[&short(0x205), &zero], AvParam::Sent),
        ((1, 1, 0), &[&one_byte_short, &zero], AvParam::ChangedBytes),
        ((1, 1, 0), &[&formatted, &hdmi], AvParam::OutputFormat),
        ((2, 1, 0), &[&VIDEO_PART, &formatted], AvParam::OutputFormat),
        ((1, 1, 0), &[&VIDEO_PART], AvParam::Split),
        // [OFW-4.93 lv1 a:0x441918-0x441A08] [OFW-4.93 lv1 a:0x43DFB0-0x43E060]
        ((0, 1, 0), &[&av_part(0, 0x12)], AvParam::Sent),
        ((0, 1, 0), &[&av_part(0, 0x13)], AvParam::LaterMessages),
        ((0, 1, 0), &[&av_part(0, 0x17)], AvParam::LaterMessages),
        ((0, 1, 0), &[&av_part(1, 0x13)], AvParam::LaterMessages),
        ((0, 1, 0), &[&flagged(0, 0xF9)], AvParam::Sent),
        ((0, 1, 0), &[&flagged(0, 2)], AvParam::LaterMessages),
        ((0, 1, 0), &[&flagged(0, 4)], AvParam::LaterMessages),
        ((0, 1, 0), &[&flagged(0x10, 6)], AvParam::Sent),
        ((0, 2, 0), &[&flagged(0, 2), &bad], AvParam::LaterMessages),
    ] {
        let (video, av, audio) = counts;
        let read = command(video, av, audio, parts);
        assert_eq!(av_param(&read), expected, "{counts:?} {read:02x?}");
    }
}
