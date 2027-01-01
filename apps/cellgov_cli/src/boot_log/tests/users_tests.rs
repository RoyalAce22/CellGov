use cellgov_testkit::scratch::scratch_labeled;

use super::*;

#[test]
fn each_user_with_a_name_file_gives_its_name_without_control_characters() {
    let scratch = scratch_labeled("boot_log_users");
    let vfs = scratch.join("dev_hdd0");
    assert_eq!(console_users(&vfs).expect("no home"), Vec::<String>::new());
    let home = vfs.join("home");
    for (user, name) in [
        ("00000001", "Example Player"),
        ("00000002", "example_two\0\n"),
    ] {
        std::fs::create_dir_all(home.join(user)).expect("create the user");
        std::fs::write(home.join(user).join("localusername"), name).expect("write the name");
    }
    std::fs::create_dir(home.join("00000003")).expect("create a user with no name");
    std::fs::write(home.join("file"), "three").expect("write a file");
    let mut names = console_users(&vfs).expect("read the names");
    names.sort();
    assert_eq!(names, ["Example Player", "example_two"]);
}
