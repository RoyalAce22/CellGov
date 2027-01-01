//! What each `--log-level` keeps in the log files of one boot from a synthetic
//! store.

use std::path::Path;

use cellgov_ps3_abi::lv2::syscall;

use super::boot_firmware_floor_warning::Store;
use super::boot_log::boot_log_messages::{messages, run_folders, take_end, take_guest_lines};
use super::boot_log::{program, system_call, EBOOT, TEXT};

/// The text that the guest prints.
const PRINTED: &[u8; 8] = b"one\ntwo\n";

/// A PPU executable whose boot with `--trace` has a message at each level. It
/// prints [`PRINTED`], and then:
///
/// - it writes text from unmapped memory, which gives a warning;
/// - it calls the HLE function 0, which gives an error;
/// - it makes a hypercall, which ends the run.
fn program_with_each_level() -> Vec<u8> {
    const UNMAPPED: u32 = 0x7fff_0000;
    let data = [&PRINTED[..], &[0; 4]].concat();
    let code = |data_at: u32| {
        let length = PRINTED.len() as u32;
        let write = |buffer| system_call(syscall::TTY_WRITE, &[0, buffer, length, data_at + 8]);
        let mut code = [write(data_at), write(UNMAPPED)].concat();
        code.extend([
            // [PPC-Book1 p:51 s:3.3.8] addis D-form: r11 = 1 << 16.
            0x3d60_0001,
            // [PPC-Book1 p:26 s:2.4.2] sc SC-form: LEV 0.
            0x4400_0002,
            // [PPC-Book1 p:26 s:2.4.2] sc SC-form: LEV 1.
            0x4400_0022,
        ]);
        code
    };
    let bytes = 4 * code(TEXT).len() as u32;
    program(&code(TEXT + bytes), &data)
}

#[test]
fn each_log_level_drops_only_the_messages_below_it_and_no_text_of_the_guest() {
    // From the lowest level up, with the name of each in a log.
    const LEVELS: [(&str, &str); 6] = [
        ("trace", "TRACE"),
        ("debug", "DEBUG"),
        ("info", "INFO"),
        ("warn", "WARN"),
        ("error", "ERROR"),
        ("fatal", "FATAL"),
    ];
    let store = Store::new("boot_log_each_level", None);
    std::fs::write(store.root.join(EBOOT), program_with_each_level())
        .expect("write the executable");
    let mut all: Option<Vec<(String, String)>> = None;
    let mut streams = None;
    for (index, (flag, lowest)) in LEVELS.into_iter().enumerate() {
        let boot = store.boot_in(
            &["--trace", "--max-steps", "4096", "--log-level", flag],
            &[("CELLGOV_NO_FIRMWARE_DIR", Path::new("1"))],
        );
        assert_eq!(boot.0, 10, "{}", boot.2);
        // The option does not change the terminal.
        assert_eq!(&boot, streams.get_or_insert_with(|| boot.clone()), "{flag}");

        let run = run_folders(&store.root.join("log")).pop().expect("a run");
        let read = |name| std::fs::read(run.join(name)).expect("read a file");
        assert_eq!(read("game.tty"), PRINTED, "{flag}");
        assert_eq!(read("kernel.tty"), b"", "{flag}");
        let text = |name| String::from_utf8(read(name)).expect("text");
        let mut timeline = messages(&text("timeline.log"));
        let guest = take_guest_lines(&mut timeline);
        let lines = [
            "game, process 0x1000500: one",
            "game, process 0x1000500: two",
        ];
        assert_eq!(guest, lines, "{flag}");
        let report = text("cellgov.log");
        let mut kept = messages(&report);
        assert_eq!(timeline, kept, "{flag}");
        let end = take_end(&mut kept);
        assert!(end.starts_with("exit 10, guest fault, "), "{flag}: {end}");

        // The first boot has the messages of every level.
        let all = all.get_or_insert_with(|| kept.clone());
        let passes = |level: &str| LEVELS[index..].iter().any(|(_, name)| *name == level);
        let expected: Vec<_> = { all.iter() }
            .filter(|(level, _)| passes(level))
            .cloned()
            .collect();
        assert_eq!(kept, expected, "{flag}");
        assert!(kept.iter().any(|(level, _)| level == lowest), "{report}");
        let (_, failure) = { kept.iter() }
            .find(|(level, _)| level == "FATAL")
            .expect("the failure");
        assert!(
            failure.contains("\nrecent calls:\n  lv2: sys_tty_write "),
            "{flag}: {failure}"
        );
    }
}
