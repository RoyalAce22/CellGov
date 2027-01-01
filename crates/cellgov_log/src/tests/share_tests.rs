use std::io::Read as _;

use cellgov_testkit::scratch::scratch_labeled;
use flate2::read::GzDecoder;

use super::*;
use crate::folder::{end_file, GAME_FILE, KERNEL_FILE, LOG_FILE, MEMORY_FILE, TIMELINE_FILE};

const RUN: &str = "20261225T120626.345Z-t-fw1.00-p1";

type Files<'a> = &'a [(&'a str, &'a [u8])];

/// Writes the run [`RUN`] with these `files` in `log_dir`.
fn write_run(log_dir: &Path, files: Files<'_>) {
    let run = log_dir.join(RUN);
    std::fs::create_dir_all(&run).expect("create the run");
    for (name, bytes) in files {
        std::fs::write(run.join(name), bytes).expect("write a file");
    }
}

/// The path and the bytes of each file in the `.tar.gz` file `bundle`.
fn unpacked(bundle: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut tar = Vec::new();
    let mut decoder = GzDecoder::new(bundle);
    decoder.read_to_end(&mut tar).expect("decompress it");
    assert_eq!(tar.len() % BLOCK, 0);
    let mut files = Vec::new();
    let mut rest = &tar[..];
    while rest[0] != 0 {
        let (header, after) = rest.split_at(BLOCK);
        let field = |at: usize, room: usize| {
            let text = header[at..at + room].split(|b| *b == 0).next();
            String::from_utf8(text.expect("a field").to_vec()).expect("text")
        };
        let sum = header.iter().enumerate();
        let sum: u32 = sum
            .map(|(at, byte)| {
                u32::from(if (148..156).contains(&at) {
                    b' '
                } else {
                    *byte
                })
            })
            .sum();
        assert_eq!(field(148, 8), format!("{sum:06o}"));
        assert_eq!(&header[257..265], b"ustar\x0000");
        let size = usize::from_str_radix(&field(124, 12), 8).expect("a size");
        let path = format!("{}/{}", field(345, 155), field(0, 100));
        files.push((path, after[..size].to_vec()));
        rest = &after[size.next_multiple_of(BLOCK)..];
    }
    assert_eq!(rest, [0; 2 * BLOCK]);
    files
}

#[test]
fn a_bundle_has_the_bytes_of_each_log_and_no_dump_of_memory() {
    let scratch = scratch_labeled("boot_log_share");
    let long = vec![0xff; 3 * BLOCK];
    let ends = [KERNEL_FILE, GAME_FILE, LOG_FILE, TIMELINE_FILE].map(|log| end_file(log, 1 << 26));
    let memory_end = end_file(MEMORY_FILE, 1 << 26);
    let packed = format!("{}.gz", ends[1]);
    let shared: Files<'_> = &[
        (&ends[2], b"INFO"),
        (LOG_FILE, b"CellGov log\r\n"),
        (&packed, b"\x1f\x8b"),
        (GAME_FILE, &long),
        (&ends[0], b""),
        ("kernel.tty.gz", b"packed"),
        (&ends[3], b"a"),
        (TIMELINE_FILE, &long[..BLOCK + 1]),
    ];
    let others: Files<'_> = &[
        (MEMORY_FILE, b"dump"),
        (&memory_end, b"dump"),
        ("memory.log.gz", b"dump"),
        ("game.tty.p1.gz.part", b"half"),
        ("debug.log", b"dump"),
        ("notes.txt", b"mine"),
    ];
    write_run(&scratch, &[shared, others].concat());
    let bundle = share(&scratch, None).expect("bundle the run");
    assert_eq!(bundle.run, RUN);
    let expected: Vec<_> = shared
        .iter()
        .map(|(name, bytes)| (format!("{RUN}/{name}"), bytes.to_vec()))
        .collect();
    assert_eq!(unpacked(&bundle.bytes), expected);

    // A boot compresses a log after the list of the files.
    let folder = scratch.join(RUN);
    let read = read(&folder, KERNEL_FILE.to_owned()).expect("read the gzip file");
    assert_eq!(read, ("kernel.tty.gz".to_owned(), b"packed".to_vec()));
}

#[test]
fn a_run_with_no_log_of_this_format_gives_no_bundle() {
    let scratch = scratch_labeled("boot_log_share_refused");
    write_run(&scratch, &[("debug.log", b"a"), ("TTY.log", b"b")]);
    let refused = |log_dir: &Path, run| share(log_dir, run).expect_err("no bundle").to_string();
    let old = format!("the run {RUN} has no log of this format");
    assert_eq!(refused(&scratch, None), old);
    let unknown = refused(&scratch, Some("../boot"));
    assert!(
        unknown.starts_with("no run has the name ../boot in "),
        "{unknown}"
    );
    let none = refused(&scratch.join("none"), None);
    assert!(none.starts_with("no boot has a log in "), "{none}");
}
