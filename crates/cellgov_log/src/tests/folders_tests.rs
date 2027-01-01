use super::*;

fn check(folders: &Folders, rows: &[(&str, &str)]) {
    for (text, expected) in rows {
        assert_eq!(folders.relative(text), *expected, "{text}");
    }
}

/// A Windows host with these folders, and the short forms of three of them.
fn windows(cwd: &str) -> Host<'_> {
    Host {
        cwd,
        is_windows: true,
        real_path: |path| {
            let real = match path.to_lowercase().as_str() {
                r"c:\users\adaexa~1" | "adaexa~1" => r"\\?\C:\Users\Ada Example",
                r"c:\users\adaexa~2" => r"\\?\C:\Users\Ada Example Old",
                r"d:\emulat~1\store" => r"\\?\D:\Emulation\store",
                _ => return None,
            };
            Some(real.to_owned())
        },
    }
}

fn unix(cwd: &str) -> Host<'_> {
    Host {
        cwd,
        is_windows: false,
        real_path: |_| None,
    }
}

#[test]
fn a_windows_path_is_relative_to_the_run_folder_or_to_the_home_folder() {
    let run = [r"D:\Emulation\store\log\run"].map(str::to_owned);
    let home = [r"C:\Users\Ada Example"].map(str::to_owned);
    let from: [(&str, &[(&str, &str)]); 5] = [
        (
            r"c:\",
            &[
                (r"wrote Users\Ada Example\x", r"wrote ~\x"),
                ("--dir=users/ada example/x", "--dir=~/x"),
                (r".\Users\Ada Example\x", r"~\x"),
                (r#""Users\\Ada Example\\x""#, r#""~\\x""#),
                (r"Users\Bob\x", r"Users\Bob\x"),
                (r"Users\Ada Example2\x", r"Users\Ada Example2\x"),
                (r"games\Users\Ada Example\x", r"games\Users\Ada Example\x"),
                (r"E:\Users\Ada Example\x", r"E:\Users\Ada Example\x"),
            ],
        ),
        (
            r"C:\Users",
            &[
                (r"Ada Example\x", r"~\x"),
                (r".\Ada Example", "~"),
                (r"..\Users\Ada Example\x", r"~\x"),
                (r"ADAEXA~1\x", r"~\x"),
                // A word and no path.
                ("Ada Example is gone", "Ada Example is gone"),
            ],
        ),
        (
            r"C:\Users\Bob\work",
            &[
                (r"..\..\Ada Example\x", r"~\x"),
                // A folder below the one of Bob.
                (r"..\Ada Example\x", r"..\Ada Example\x"),
            ],
        ),
        (
            r"C:\Users\Ada Example\games",
            &[(r"..\..\Ada Example\x", r"~\x"), (r"..\x", r"..\x")],
        ),
        (
            r"D:\",
            &[
                (r"Users\Ada Example\x", r"Users\Ada Example\x"),
                (r"Emulation\store\x", r"Emulation\store\x"),
            ],
        ),
    ];
    for (cwd, rows) in from {
        check(&Folders::new(&run, &home, &windows(cwd)), rows);
    }
    check(
        &Folders::new(&run, &home, &windows(r"D:\work")),
        &[
            // The short form of a name.
            (r"C:\Users\ADAEXA~1\x", r"~\x"),
            (r"in c:\users\adaexa~1.", "in ~."),
            (r"D:\EMULAT~1\store\x", r"..\..\x"),
            // The short form of another folder, and one of no folder.
            (r"C:\Users\ADAEXA~2\x", r"C:\Users\ADAEXA~2\x"),
            (r"C:\Users\ADAEXA~3\x", r"C:\Users\ADAEXA~3\x"),
            (
                r"elf: D:\Emulation\store\a b\x.elf",
                r"elf: ..\..\a b\x.elf",
            ),
            (r"D:\Emulation\store\log\run\x", r".\x"),
            (r"D:\Emulation\iso\x (4 bytes)", r"..\..\..\iso\x (4 bytes)"),
            ("wrote d:/emulation/store/x", "wrote ../../x"),
            (r"C:\Users\Ada Example\x.json", r"~\x.json"),
            (r"c:/users/ada example/x.json", "~/x.json"),
            (r"C:\Users\Ada Example is gone", "~ is gone"),
            (r"in C:\Users\Ada Example.", "in ~."),
            (r"\\?\C:\Users\Ada Example\x", r"~\x"),
            (
                r#"{"a":"C:\\Users\\Ada Example\\x","b":"D:\\Emulation\\store\\y"}"#,
                r#"{"a":"~\\x","b":"..\\..\\y"}"#,
            ),
            (r#""\\\\?\\D:\\Emulation\\store\\y""#, r#""..\\..\\y""#),
            // A path on another drive, and one on the drive of the run.
            (r"E:\Users\Ada Example\x", r"E:\Users\Ada Example\x"),
            (r"D:\other\x", r"D:\other\x"),
            // A name that only starts like one of a folder.
            (r"C:\Users\Ada Example2\x", r"C:\Users\Ada Example2\x"),
            (r"C:\Users\Ada Example.old\x", r"C:\Users\Ada Example.old\x"),
            (r"C:\Users\Ada", r"C:\Users\Ada"),
            (r"games\Users\Ada Example", r"games\Users\Ada Example"),
            (r"D:\Emulation (old)\x", r"D:\Emulation (old)\x"),
            (r"D:\Emulation\store log\x", r"..\..\..\store log\x"),
            // A text after a folder.
            (r"D:\Emulation\store is gone", r"..\.. is gone"),
            (
                r"D:\Emulation\store and D:\Emulation\iso",
                r"..\.. and ..\..\..\iso",
            ),
            ("/dev_hdd0/game/X", "/dev_hdd0/game/X"),
        ],
    );
}

#[test]
fn a_path_below_a_home_folder_that_has_the_run_is_relative_to_the_nearer_one() {
    let run = ["/home/ada/cellgov/log/run"].map(str::to_owned);
    let home = ["/home/ada"].map(str::to_owned);
    check(
        &Folders::new(&run, &home, &unix("/home")),
        &[
            ("ada/x: gone", "~/x: gone"),
            ("ada/cellgov/dev_hdd0/x", "../../dev_hdd0/x"),
            ("ada", "ada"),
            ("ADA/x", "ADA/x"),
            ("/home/ada/cellgov/dev_hdd0/x", "../../dev_hdd0/x"),
            ("/home/ada/x.iso: gone", "~/x.iso: gone"),
            ("--dir=/home/ada", "--dir=~"),
            ("/home/ADA/x", "/home/ADA/x"),
            ("/home/ada/cellgov and /home/ada/x", "../.. and ~/x"),
            ("/home/ada/cellgov old/x", "~/cellgov old/x"),
            // A path from `/home` would name the home folder of the user.
            ("/home/bob/x", "/home/bob/x"),
            ("/mnt/home/ada/x", "/mnt/home/ada/x"),
            ("//home/ada/x", "~/x"),
        ],
    );
    // A home folder at the root of a host is no home folder.
    let at_root = Folders::new(&["/runs/run".to_owned()], &["/".to_owned()], &unix("/"));
    check(&at_root, &[("/usr/x and /runs/y", "/usr/x and ../y")]);
}

#[test]
fn a_run_folder_is_known_by_its_absolute_path() {
    let scratch = cellgov_testkit::scratch::scratch_labeled("log_folders");
    let run = scratch.join("log").join("run");
    std::fs::create_dir_all(&run).expect("create the run");
    let folders = Folders::of_run(&run);
    let sep = std::path::MAIN_SEPARATOR;
    let below = scratch.join("a").display().to_string();
    assert_eq!(folders.relative(&below), format!("..{sep}..{sep}a"));
    let home = std::env::home_dir().expect("a home folder").join("a");
    let home = home.display().to_string();
    assert_eq!(folders.relative(&home), format!("~{sep}a"));
}
