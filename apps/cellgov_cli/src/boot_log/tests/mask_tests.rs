use super::*;

const IDENTITY_VALUE: &str = "132,0x8,02:00:00:00:00:AB";

/// A Windows host. The store is below the working directory, which is below
/// the home directory.
fn windows() -> Mask {
    let args = ["cellgov", "--console-identity", IDENTITY_VALUE].map(str::to_string);
    let roots = [
        ("<vfs>", r"C:\Users\Ada Example\work\store"),
        ("<cwd>", r"C:\Users\Ada Example\work"),
        ("<tmp>", r"C:\Users\Ada Example\AppData\Local\Temp"),
        ("<home>", r"\\?\C:\Users\Ada Example"),
        ("<home>", r"\\files\homes\ada.example"),
        (PROGRAM, r"D:\apps\bin\cellgov.exe"),
        ("<other>", r"relative\path"),
        ("<drive>", r"F:\"),
        ("<share>", r"\\?\UNC\nas\media"),
    ];
    let roots = roots.map(|(label, path)| (label, path.to_string()));
    Mask::new(&roots, &args, true)
}

fn unix() -> Mask {
    let roots = [
        ("<vfs>", "/home/ada/store"),
        ("<cwd>", "/"),
        ("<tmp>", "/tmp"),
        ("<home>", "/home/ada"),
        (PROGRAM, "/usr/local/bin/cellgov"),
    ];
    let roots = roots.map(|(label, path)| (label, path.to_string()));
    Mask::new(&roots, &[], false)
}

fn check(mask: &Mask, rows: &[(&str, &str)]) {
    for (line, masked) in rows {
        assert_eq!(mask.line(line), *masked, "{line}");
    }
}

#[test]
fn a_line_of_a_windows_host_keeps_only_the_part_below_a_known_directory() {
    let rows = [
        // Each directory, and the longest one of several.
        (
            r"eboot=C:\Users\Ada Example\work\store\dev_hdd0\game\X\EBOOT.BIN size=4 dir=a/b",
            "eboot=<vfs>/dev_hdd0/game/X/EBOOT.BIN size=4 dir=a/b",
        ),
        (
            r"wrote 4 bytes to C:\Users\Ada Example\work\a.json",
            "wrote 4 bytes to <cwd>/a.json",
        ),
        (
            r"C:\Users\Ada Example\AppData\Local\Temp\t: gone",
            "<tmp>/t: gone",
        ),
        (r"C:\Users\Ada Example\AppData\x", "<home>/AppData/x"),
        (r"D:\apps\bin\cellgov.exe: no", "cellgov: no"),
        (r"D:\apps\bin\cellgov.exe.bak", "<path>/cellgov.exe.bak"),
        // A directory by itself.
        (
            r"C:\Users\Ada Example is gone, see a.md",
            "<home> is gone, see a.md",
        ),
        (r"(C:\Users\Ada Example\)", "(<home>/)"),
        (r"in C:\Users\Ada Example.", "in <home>."),
        // The spellings of a path.
        ("C:/Users/Ada Example/a/b", "<home>/a/b"),
        (r"C:/Users\Ada Example/a\b", "<home>/a/b"),
        (r"c:\USERS\ada example\a", "<home>/a"),
        (
            r#"{"path":"C:\\Users\\Ada Example\\a b\\c, d.txt","n":1}"#,
            r#"{"path":"<home>/a b/c, d.txt","n":1}"#,
        ),
        (r"\\?\C:\Users\Ada Example\a", "<home>/a"),
        (r"\\\\?\\C:\\Users\\Ada Example\\a", "<home>/a"),
        (r"//?/C:/Users/Ada Example/a", "<home>/a"),
        (r"\Users\Ada Example\a", "<home>/a"),
        ("file:///C:/Users/Ada Example/a", "file:///<home>/a"),
        // The 8.3 short form, also with the hash of a fifth equal name.
        (r"C:\Users\ADAEXA~1\a", "<home>/a"),
        (r"C:\Users\ADAEXA~1 is gone", "<home> is gone"),
        (r"C:\Users\AD3F0B~1\a", "<home>/a"),
        (r"\\files\homes\ADA~1.EXA\a", "<home>/a"),
        (r"C:\Users\BOBEXA~1\a", "<path>/a"),
        // Network shares.
        (r"\\files\homes\ada.example\a", "<home>/a"),
        (r"\\?\UNC\files\homes\ada.example\a", "<home>/a"),
        (r"\\\\files\\homes\\other\\a", "<path>/a"),
        ("//files/homes/other/a", "<path>/a"),
        (r"\\.\pipe\a", "<path>/a"),
        // Another path, and a name that only starts like a known one.
        (
            r"E:\Ada Example\My Games\x y.iso: gone",
            "<path>/x y.iso: gone",
        ),
        (r"E:\Games (old)\a -> E:\b\c", "<path>/a -> <path>/c"),
        (r"(E:\a\b) and docs/c.md", "(<path>/b) and docs/c.md"),
        (r"C:\Users\Ada Example2\a", "<path>/a"),
        (r"C:\Users\Ada Example2", "<path>/Ada Example2"),
        (r"E:\Users\Ada Example\a", "<path>/a"),
        (r"C:\Users\Ada Example Jr\a", "<path>/a"),
        (r"C:\Users\Ada Example.old\a", "<path>/a"),
        (r"C:\Users\Ada Example(old)\a", "<path>/a"),
        (r"C:\Users\Ada Example's old files\a", "<path>/a"),
        (r"C:\Users\Ada Example Jr the second\a", "<path>/a"),
        ("C:/Users/Ada Example Jr the second/a", "<path>/a"),
        (r"C:\Users\Ada Example. old\a", "<path>/a"),
        (r"to \Users\Bob Example\a", "to <path>/a"),
        (r"\temp\bob\a", "<path>/a"),
        (r"C:\a\b;\\files\homes\ada.example\c", "<path>/b;<home>/c"),
        (r#""C:\Users\Ada Example is gone""#, r#""<home> is gone""#),
        ("C:\\Users\\Ada Example\nnew\\line", "<home>\nnew\\line"),
        (
            r"read E:\Smith, John\My; games' a\x.iso: gone",
            "read <path>/x.iso: gone",
        ),
        (r"E:\Games (old and new) 2\a", "<path>/a"),
        (r"C:\Users\Ada Example\..\Bob\a", "<path>/a"),
        (r"\Users\Ada Example\..\Bob\a", "<path>/a"),
        (r"C:\a\b;C:\c\d", "<path>/b;<path>/d"),
        (r"E:\", "<path>/"),
        (r"E:\a\", "<path>/a/"),
        // A directory that is the root of a drive or of a share.
        (r"F:\Users\Bob\x.iso", "<path>/x.iso"),
        (r"\\nas\media\Bob\x.iso", "<path>/x.iso"),
        // A relative path that leaves the working directory.
        (
            r"read ..\..\Bob Example\games\x y.iso: gone",
            "read <path>/x y.iso: gone",
        ),
        (r"elf=a\.\..\../Bob/x.iso n=1", "elf=<path>/x.iso n=1"),
        (r#""a b\\..\\..\\Bob\\x.iso""#, r#""<path>/x.iso""#),
        (r"C:..\Bob\a", "C:<path>/a"),
        (
            r"C:\Users\Ada Example\a.txt to ..\Bob\x",
            "<home>/a.txt to <path>/x",
        ),
        (r"E:\a\b,..\Bob\x", "<path>/b,<path>/x"),
        // Text that is no host path.
        (
            "loaded /dev_hdd0/game/X, /app_home/a/b and /host_root/a/b",
            "loaded /dev_hdd0/game/X, /app_home/a/b and /host_root/a/b",
        ),
        (r#""//dev_flash/sys/a.sprx""#, r#""//dev_flash/sys/a.sprx""#),
        (
            r"store\dev_hdd0/game a\..\b/c 3/4 a / b /c",
            r"store\dev_hdd0/game a\..\b/c 3/4 a / b /c",
        ),
        ("0x10..0x20/4 .. .../a", "0x10..0x20/4 .. .../a"),
        ("/app_home/../../a", "/app_home/../../a"),
        (r"text \x1b\r\n", r"text \x1b\r\n"),
        (r#""\n/dev_hdd0/a""#, r#""\n/dev_hdd0/a""#),
        ("https://example.com/a/b", "https://example.com/a/b"),
    ];
    check(&windows(), &rows);
}

#[test]
fn a_line_of_a_unix_host_keeps_only_the_part_below_a_known_directory() {
    let rows = [
        (
            "wrote /home/ada/store/dev_hdd0/a: 4",
            "wrote <vfs>/dev_hdd0/a: 4",
        ),
        ("/home/ada/b and /tmp/c", "<home>/b and <tmp>/c"),
        ("/tmp/c (/home/ada/b)", "<tmp>/c (<home>/b)"),
        ("/tmp/c '/home/ada/b'", "<tmp>/c '<home>/b'"),
        ("/tmp/run:/home/ada/b", "<tmp>/run:<home>/b"),
        ("\"/tmp/c /home/ada/b\"", "\"<tmp>/c <home>/b\""),
        ("/tmp/c https://a.example/b", "<tmp>/c https://a.example/b"),
        ("'/home/ada'", "'<home>'"),
        (r"text \Users\ada", r"text \Users\ada"),
        ("a/../../bob/x.iso", "<path>/x.iso"),
        (r"a\b/../../bob/x.iso", "<path>/x.iso"),
        ("./a/../b", "./a/../b"),
        (r"text ..\n", r"text ..\n"),
        ("/home/Ada/b", "<path>/b"),
        ("/home/ADA~1/b", "<path>/b"),
        ("/srv/My Games/a.iso", "<path>/a.iso"),
        ("/dev_hdd0/game/X", "/dev_hdd0/game/X"),
        ("/PARAM.SFO", "/PARAM.SFO"),
    ];
    check(&unix(), &rows);
}

#[test]
fn a_line_masks_the_console_identity_a_mac_and_a_labeled_identifier() {
    let psid = "0123456789abcdef".repeat(2);
    let labeled = format!("PSID {psid}");
    let rows = [
        (
            "override console_identity=0x84,0x8,02:00:00:00:00:ab",
            "override console_identity=<console-identity>",
        ),
        (
            r#"RUN_IDENTITY {"console_identity":"0x84,0x8,02:00:00:00:00:ab"}"#,
            r#"RUN_IDENTITY {"console_identity":"<console-identity>"}"#,
        ),
        ("mac 02:11:22:33:44:55", "mac <mac>"),
        (labeled.as_str(), "PSID <id>"),
        // A mask of host addresses would take the first of these.
        (
            "version 4.93.0.1, 1,2,3,4,5,6",
            "version 4.93.0.1, 1,2,3,4,5,6",
        ),
        (psid.as_str(), psid.as_str()),
    ];
    check(&windows(), &rows);
}

#[test]
fn a_command_line_masks_each_argument_by_itself() {
    let long = format!("--console-identity={IDENTITY_VALUE}");
    let rows: [(&[&str], &str); 5] = [
        (
            &[
                r"bin\cellgov",
                "boot",
                r"--log-dir=E:\Ada Example\x, y\z",
                r"a\b",
            ],
            r"cellgov boot --log-dir=<path>/z a\b",
        ),
        (
            &["cellgov", r"C:\Users\Ada Example", r"E:\Ada Example", "x/y"],
            "cellgov <home> <path>/Ada Example x/y",
        ),
        (
            &[
                "cellgov",
                "--elf-path",
                r"..\Bob Example\x, y z",
                "--title-manifest=My Games/../../Bob Example/a b",
            ],
            "cellgov --elf-path <path>/x, y z --title-manifest=<path>/a b",
        ),
        (
            &["cellgov", "store/My Games/../../a b"],
            "cellgov store/My Games/../../a b",
        ),
        (
            &[
                "cellgov",
                "--console-identity",
                IDENTITY_VALUE,
                long.as_str(),
            ],
            "cellgov --console-identity <console-identity> --console-identity=<console-identity>",
        ),
    ];
    for (args, masked) in rows {
        let args = args.iter().map(|arg| arg.to_string());
        assert_eq!(windows().command(args), masked);
    }
    let joined = ["cellgov".to_string(), long.clone()];
    let mask = Mask::new(&[], &joined, false);
    assert_eq!(mask.line(IDENTITY_VALUE), IDENTITY);
}

#[test]
fn the_mask_of_this_process_knows_its_directories_and_its_program() {
    let store = std::env::current_dir()
        .expect("a directory")
        .join("a store");
    let mask = Mask::of_process(&store);
    let below = |path: &Path| path.join("a").display().to_string();
    let scratch = cellgov_testkit::scratch::scratch_labeled("boot_log_mask");
    let rows = [
        (below(&store), "<vfs>/a"),
        (
            below(&std::env::current_dir().expect("a directory")),
            "<cwd>/a",
        ),
        (below(&std::env::home_dir().expect("a home")), "<home>/a"),
        (below(scratch.parent().expect("a parent")), "<tmp>/a"),
        (
            std::env::current_exe()
                .expect("a program")
                .display()
                .to_string(),
            PROGRAM,
        ),
    ];
    for (line, masked) in rows {
        assert_eq!(mask.line(&line), masked);
    }
}
