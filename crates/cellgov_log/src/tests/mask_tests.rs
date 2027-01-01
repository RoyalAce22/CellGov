use super::*;

const IDENTITY_VALUE: &str = "132,0x8,02:00:00:00:00:AB";
/// The same identity as the boot prints it.
const PRINTED_IDENTITY: &str = "0x84,0x8,02:00:00:00:00:ab";

/// A Windows host. The store is below the working directory, which is below
/// the home directory.
pub(super) fn windows() -> Mask {
    let identities = [IDENTITY_VALUE, PRINTED_IDENTITY].map(str::to_string);
    // A shorter directory is first, so the first match is not the longest one.
    let roots = [
        ("<cwd>", r"C:\Users\Ada Example\work"),
        ("<vfs>", r"C:\Users\Ada Example\work\store"),
        ("<tmp>", r"C:\Users\Ada Example\AppData\Local\Temp"),
        ("<home>", r"\\?\C:\Users\Ada Example"),
        ("<home>", r"\\files\homes\ada.example"),
        (PROGRAM, r"D:\apps\bin\cellgov.exe"),
        ("<drive>", r"F:\"),
        ("<share>", r"\\?\UNC\nas\media"),
    ];
    let roots = roots.map(|(label, path)| (label, path.to_string()));
    let given = [
        r"E:\dev_hdd0\game\X\EBOOT.BIN",
        r"\\dev_nas\media\my a=b\x.iso",
        r"C:old\store\dev_hdd0",
        r"old\store\dev_hdd0",
    ];
    let given = host_paths(given.iter().map(|path| path.to_string()));
    let users = ["Ada Example", "adaex"].map(str::to_string);
    Mask::new(&roots, &identities, &given, &users, true)
}

/// A Unix host. The working directory is above the home directory.
fn unix() -> Mask {
    let roots = [
        ("<vfs>", "/home/ada/store"),
        ("<cwd>", "/"),
        ("<tmp>", "/tmp"),
        ("<home>", "/home/ada"),
        ("<home>", "home/ada"),
        ("<tools>", "/(opt)/ada"),
        (PROGRAM, "/usr/local/bin/cellgov"),
    ];
    let roots = roots.map(|(label, path)| (label, path.to_string()));
    let args = [
        "--title-manifest=/srv/Zelda: Link/title.toml",
        "/srv/Bob' s/x.iso",
        r#"/srv/Bob" s/x.iso"#,
        "../Zelda: Link/x.iso",
        "dev_old/../../Halo: Two/x.iso",
        "store/../Zelda: Link/x.iso",
        "/Zelda: Link/x.iso",
        "/srv/Halo:/x.iso",
        "/srv/My Saves /x.iso",
        "/[old] games/x.iso",
        "/dev_hdd0/game/X/a",
    ];
    let given = host_paths(args.iter().map(|arg| arg.to_string()));
    Mask::new(&roots, &[], &given, &["ada".to_string()], false)
}

/// A host whose working directory is the parent of the home directory, and
/// whose user has the name `user`.
fn above_home(user: &str, windows: bool) -> Mask {
    let roots = [("<home>", user.to_string())];
    Mask::new(&roots, &[], &[], &[user.to_string()], windows)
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
        (r"\\\\dev_box\\media\\a", "<path>/a"),
        ("//files/homes/other/a", "<path>/a"),
        (r"\\.\pipe\a", "<path>/a"),
        (r"in \\dev_nas\media\my a=b\y.iso", "in <path>/y.iso"),
        // Another path, and a name that only starts like a known one.
        (
            r"E:\Ada Example\My Games\x y.iso: gone",
            "<path>/x y.iso: gone",
        ),
        (r"E:\Games (old)\a -> E:\b\c", "<path>/a -> <path>/c"),
        (
            r"E:\Games\x.iso size=4 dir=a/b",
            "<path>/x.iso size=4 dir=a/b",
        ),
        (
            r"read 'E:\Bob's games\x.iso': gone",
            "read '<path>/x.iso': gone",
        ),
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
            r"read C:old\store\sub\a.toml: gone",
            "read <path>/a.toml: gone",
        ),
        (
            r"read old\store\sub\a.toml: gone",
            r"read old\store\sub\a.toml: gone",
        ),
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
            r"E:\dev_hdd0\game\X\a has /dev_hdd0/game/X/a",
            "<path>/a has /dev_hdd0/game/X/a",
        ),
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
        (r"text \Users\bob", r"text \Users\bob"),
        ("eboot=home/ada/a b/x.iso n=1", "eboot=<home>/a b/x.iso n=1"),
        ("in home/ada: gone", "in <home>: gone"),
        ("home/ada2/x.iso", "home/ada2/x.iso"),
        ("home/ada/../bob/x.iso", "home/<user>/../bob/x.iso"),
        ("/srv/Zelda: Link/x.iso: gone", "<path>/x.iso: gone"),
        ("in /srv/Zelda: Link: gone", "in <path>/Zelda: Link: gone"),
        ("/srv/Zelda: Link/a/b.iso", "<path>/b.iso"),
        ("/srv/Zelda: Link2/x.iso", "<path>/Zelda: Link2/x.iso"),
        ("in '/srv/Bob' s/x.iso' n=a/b", "in '<path>/x.iso' n=a/b"),
        (
            r#"in "/srv/Bob\" s/x.iso" n=a/b"#,
            r#"in "<path>/x.iso" n=a/b"#,
        ),
        ("../Zelda: Link/b.iso: gone", "<path>/b.iso: gone"),
        ("/Zelda: Link/b.iso: gone", "<path>/b.iso: gone"),
        ("/srv/Halo:/x.iso: gone", "<path>/x.iso: gone"),
        ("/srv/My Saves /b.iso: gone", "<path>/b.iso: gone"),
        ("read /[old] games/x.iso: gone", "read <path>/x.iso: gone"),
        ("read /[old] games/b.iso: gone", "read <path>/b.iso: gone"),
        ("/(opt)/ada/a and /(a)/b", "<tools>/a and /(a)/b"),
        ("/(opt)/ada/../bob/a", "<path>/a"),
        ("/Zelda", "/Zelda"),
        ("store/../Zelda: Link/x.iso", "store/../Zelda: Link/x.iso"),
        // A relative path is no guest path, whatever its first name is.
        ("dev_old/../../Halo: Two/b.iso: gone", "<path>/b.iso: gone"),
        ("/dev_hdd0/game/X/b", "/dev_hdd0/game/X/b"),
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
    let marked = |mac| format!("{mac} {} adaex", guest_bytes(17, mac));
    let (dumped, masked) = (marked("02:11:22:33:44:55"), marked("<mac>"));
    let masked = masked.replace("adaex", USER);
    let rows = [
        (dumped.as_str(), masked.as_str()),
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
            "cellgov <home> <path>/<user> x/y",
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
        let args: Vec<String> = args.iter().map(|arg| arg.to_string()).collect();
        assert_eq!(windows().command(&args), masked);
    }
}

#[test]
fn a_line_masks_the_name_of_the_user_as_a_whole_word_whatever_is_around_it() {
    let psid = "0123456789abcdef".repeat(2);
    let labeled = format!("PSID {}{psid}", "u ".repeat(95));
    let labeled_masked = format!("PSID {}<id>", "<user> ".repeat(95));
    let rows = [
        ("Ada Example", "Ada Example/EBOOT.BIN", "<home>/EBOOT.BIN"),
        (
            "Ada Example",
            r"m=ada example\a b.x n=1",
            "m=<home>/a b.x n=1",
        ),
        (
            "Ada Example",
            "in Ada Example/../../Bob/x.iso",
            "in <path>/x.iso",
        ),
        (
            "Ada Example",
            "in my-Ada Example/../../Bob/x.iso",
            "in my-<path>/x.iso",
        ),
        ("Ada Example", "my-Ada Example/x", "my-<user>/x"),
        ("Ada Example", "./Ada Example/x", "./<user>/x"),
        ("Ada Example", "Ada Example: hi", "<user>: hi"),
        ("Ada Example", r"in E:\ADA EXAMPLE", "in <path>/<user>"),
        ("Ada Example", r"in E:\x\ADAEXA~1", "in <path>/<user>"),
        ("Ada Example", "Ada, Example", "Ada, Example"),
        ("ada", "ada-ada.ADA", "<user>-<user>.<user>"),
        (
            "ada",
            "adam nada ada2 ada_1 _ada",
            "adam nada ada2 ada_1 _ada",
        ),
        ("(ada)", "a(ada)b", "a<user>b"),
        ("boot", "boot: boot_id=1 of 2", "<user>: boot_id=1 of 2"),
        ("dev", "/dev_hdd0/a in dev", "/dev_hdd0/a in <user>"),
        ("home", r"E:\home\home in <home>", "<path>/<user> in <home>"),
        ("path", r"path E:\a\b", "<user> <path>/b"),
        ("mac", "mac 02:11:22:33:44:55", "<user> <mac>"),
        (
            "id",
            "id PSID 0123456789abcdef0123456789abcdef",
            "<user> PSID <id>",
        ),
        ("u", &labeled, &labeled_masked),
        ("", "a  b", "a  b"),
    ];
    for (user, line, masked) in rows {
        assert_eq!(above_home(user, true).line(line), masked, "{user}: {line}");
    }
    let unix = above_home("ada", false);
    assert_eq!(unix.line("Ada and ADA~1"), "<user> and <user>~1");
    // A longer name that starts with a shorter one, added after it.
    let mut both = above_home("ada", true);
    both.also_hide(&["Ada Example".to_string()]);
    assert_eq!(both.line("Ada Example: hi"), "<user>: hi");
}

#[test]
fn the_name_of_a_home_directory_is_its_last_name() {
    let rows = [
        ("/home/ada", Some("ada")),
        ("/home/ada/", Some("ada")),
        ("//files/ada", Some("ada")),
        ("H:/", None),
        ("/", None),
        ("/home/ada/..", None),
        (".", None),
        ("", None),
    ];
    for (path, name) in rows {
        assert_eq!(last_name(path).as_deref(), name, "{path}");
    }
}

#[test]
fn a_home_below_the_working_directory_is_also_known_by_its_path_from_there() {
    // `Mask::of_process` cannot show this: the home directory of a test run is
    // not below its working directory.
    let cwd = std::path::absolute("mask cwd").expect("a working directory");
    let home = cwd.join("people").join("me");
    let roots = directory_roots(&cwd.join("store"), Some(&home), Some(&cwd));
    let below = Path::new("people").join("me").display().to_string();
    assert!(roots.contains(&(HOME, below)), "{roots:?}");
}

#[test]
fn a_host_path_never_stays_absolute() {
    let rows = [
        ("/", "<path>/"),
        ("/discs", "<path>/discs"),
        ("/dev_disk/my discs", "<path>/my discs"),
        ("/home/ada/store", "<vfs>"),
        ("/home/ada/store/a b/keys.toml", "<vfs>/a b/keys.toml"),
        ("/srv/my discs", "<path>/my discs"),
        ("/srv/ada", "<path>/<user>"),
        ("dumps/my discs", "dumps/my discs"),
        ("../my discs", "<path>/my discs"),
    ];
    let mask = unix();
    for (path, masked) in rows {
        assert_eq!(mask.host_path(path), masked, "{path}");
    }
    let windows_rows = [
        ("//dev_nas/my discs", "<path>/my discs"),
        ("C:", "<path>/"),
        (r"C:\", "<path>/"),
        ("C:my discs", "<path>/my discs"),
        (r"C:old\my discs", "<path>/my discs"),
        (r"\discs", "<path>/discs"),
    ];
    let mask = windows();
    for (path, masked) in windows_rows.into_iter().filter(|_| cfg!(windows)) {
        assert_eq!(mask.host_path(path), masked, "{path}");
    }
}

#[test]
fn the_mask_of_this_process_knows_its_directories_and_its_program() {
    let cwd = std::env::current_dir().expect("a directory");
    let store = cwd.join("a store");
    let climbing = cwd.join("other").join("..").join("my store");
    let paths = ["/no/games a=b/x/a.iso", "/dev_hdd0/my a=b/x.iso"].map(PathBuf::from);
    let mask = Mask::of_process(&store, &paths, &CommandLine::default());
    let below = |path: &Path| path.join("a").display().to_string();
    assert_eq!(
        Mask::of_process(&climbing, &[], &CommandLine::default()).line(&below(&climbing)),
        "<vfs>/a"
    );
    let guest = "in /dev_hdd0/my store/a";
    assert_eq!(
        Mask::of_process(
            Path::new("/dev_hdd0/my store"),
            &[],
            &CommandLine::default()
        )
        .line(guest),
        if cfg!(windows) { guest } else { "in <vfs>/a" }
    );
    let share = "//dev_nas/media/other/../my store";
    assert_eq!(spelled_store(Path::new(share)).as_deref(), Some(share));
    let scratch = cellgov_testkit::scratch::scratch_labeled("boot_log_mask");
    let rows = [
        (below(&store), "<vfs>/a"),
        (below(&cwd), "<cwd>/a"),
        (below(&std::env::home_dir().expect("a home")), "<home>/a"),
        (below(scratch.parent().expect("a parent")), "<tmp>/a"),
        (
            std::env::current_exe()
                .expect("a program")
                .display()
                .to_string(),
            PROGRAM,
        ),
        ("in /no/games a=b/x/b.iso".to_string(), "in <path>/b.iso"),
        // A guest path stays as it is, also when `paths` has it.
        (
            "in /dev_hdd0/my a=b/x.iso".to_string(),
            "in /dev_hdd0/my a=b/x.iso",
        ),
    ];
    for (line, masked) in rows {
        assert_eq!(mask.line(&line), masked);
    }
}
