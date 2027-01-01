//! `sys_fs_opendir` dispatch tests: mount-backed directory resolution and the EFAULT/ENOENT/ENOTDIR rejection paths.

use cellgov_diag::{Gap, Outcome, System};
use cellgov_event::UnitId;
use cellgov_ps3_abi::lv2::errno;

use crate::fs_store::FsMount;
use crate::host::Lv2Host;
use crate::request::Lv2Request;

use crate::host::fs::common::{
    assert_immediate, extract_fd, fs_opendir, host_mounts, run, PathRuntime, TempMountDir,
};

#[test]
fn fd_out_ptr_unmapped_returns_efault_no_effects() {
    let mut host = Lv2Host::new();
    let rt = PathRuntime::empty(0x40000).write(0x10000, b"/app_home/Data\0");
    assert_immediate(
        run(&mut host, &rt, fs_opendir(0x10000, 0xFFFF_FF00)),
        errno::CELL_EFAULT.code,
        0,
    );
}

#[test]
fn fd_out_ptr_misaligned_returns_efault() {
    let mut host = Lv2Host::new();
    let rt = PathRuntime::empty(0x40000).write(0x10000, b"/app_home/Data\0");
    assert_immediate(
        run(&mut host, &rt, fs_opendir(0x10000, 0x20001)),
        errno::CELL_EFAULT.code,
        0,
    );
}

#[test]
fn fd_out_ptr_null_returns_efault() {
    let mut host = Lv2Host::new();
    let rt = PathRuntime::empty(0x40000).write(0x10000, b"/app_home/Data\0");
    assert_immediate(
        run(&mut host, &rt, fs_opendir(0x10000, 0)),
        errno::CELL_EFAULT.code,
        0,
    );
}

#[test]
fn unmounted_path_returns_enoent_no_effects() {
    let mut host = Lv2Host::new();
    let rt = PathRuntime::empty(0x40000).write(0x10000, b"/dev_hdd0/Data\0");
    assert_immediate(
        run(&mut host, &rt, fs_opendir(0x10000, 0x20000)),
        errno::CELL_ENOENT.code,
        0,
    );
}

#[test]
fn missing_host_directory_returns_enoent() {
    let dir = TempMountDir::new("opendir_missing");
    let mut host = Lv2Host::new();
    host_mounts(&mut host)
        .add(FsMount::new("/app_home", dir.path.clone()).expect("valid mount"))
        .expect("registration");
    let rt = PathRuntime::empty(0x40000).write(0x10000, b"/app_home/missing_subdir\0");
    assert_immediate(
        run(&mut host, &rt, fs_opendir(0x10000, 0x20000)),
        errno::CELL_ENOENT.code,
        0,
    );
}

#[test]
fn host_path_is_a_file_returns_enotdir() {
    let dir = TempMountDir::new("opendir_file");
    dir.write("level.xml", b"<level/>");
    let mut host = Lv2Host::new();
    host_mounts(&mut host)
        .add(FsMount::new("/app_home", dir.path.clone()).expect("valid mount"))
        .expect("registration");
    let rt = PathRuntime::empty(0x40000).write(0x10000, b"/app_home/level.xml\0");
    assert_immediate(
        run(&mut host, &rt, fs_opendir(0x10000, 0x20000)),
        errno::CELL_ENOTDIR.code,
        0,
    );
}

#[test]
fn dotdot_traversal_returns_eaccess() {
    let dir = TempMountDir::new("opendir_traversal");
    dir.write("Data/level.xml", b"<level/>");
    let mut host = Lv2Host::new();
    host_mounts(&mut host)
        .add(FsMount::new("/app_home", dir.path.clone()).expect("valid mount"))
        .expect("registration");
    let rt = PathRuntime::empty(0x40000).write(0x10000, b"/app_home/Data/../../etc\0");
    assert_immediate(
        run(&mut host, &rt, fs_opendir(0x10000, 0x20000)),
        errno::CELL_EACCES.code,
        0,
    );
}

#[test]
fn a_listing_is_a_stub_for_the_order_of_two_entries_and_a_stat_for_the_attributes() {
    let not_modelled = |thing| Outcome::Stubbed(Gap::not_modelled(System::Lv2, thing));
    let order = not_modelled("the order of the entries of a directory");
    let attributes = not_modelled("the times, the owner and the mode of a file");
    let dir = TempMountDir::new("opendir_order");
    dir.write("one/a", b"a");
    dir.write("two/a", b"a");
    dir.write("two/b", b"b");
    let mut host = Lv2Host::new();
    host_mounts(&mut host)
        .add(FsMount::new("/app_home", dir.path.clone()).expect("valid mount"))
        .expect("registration");
    for (path, opened) in [
        (b"/app_home/one\0", Outcome::Handled),
        (b"/app_home/two\0", order),
    ] {
        let rt = PathRuntime::empty(0x40000).write(0x10000, path);
        let mut outcome = |request| host.answer(request, UnitId::new(0), &rt, None).outcome;
        assert_eq!(outcome(fs_opendir(0x10000, 0x20000)), opened, "{path:?}");
        let stat = Lv2Request::FsStat {
            path_ptr: 0x10000,
            stat_out_ptr: 0x20000,
        };
        assert_eq!(outcome(stat), attributes, "{path:?}");
    }
}

#[test]
fn opendir_at_mount_root_allocates_fd() {
    let dir = TempMountDir::new("opendir_root");
    dir.write("a.xml", b"a");
    dir.write("b.xml", b"b");
    let mut host = Lv2Host::new();
    host_mounts(&mut host)
        .add(FsMount::new("/app_home", dir.path.clone()).expect("valid mount"))
        .expect("registration");
    let rt = PathRuntime::empty(0x40000).write(0x10000, b"/app_home\0");
    let fd = extract_fd(run(&mut host, &rt, fs_opendir(0x10000, 0x20000)), 0x20000);
    assert!(fd >= cellgov_ps3_abi::lv2::fs::LV2_FS_OBJECT_ID_BASE);
    assert_eq!(host.fs_store().open_dir_count(), 1);
    assert_eq!(host.fs_store().open_fd_count(), 0);
}

#[test]
fn opendir_at_subdir_allocates_fd() {
    let dir = TempMountDir::new("opendir_subdir");
    dir.write("Data/first.xml", b"first");
    dir.write("Data/second.xml", b"second");
    let mut host = Lv2Host::new();
    host_mounts(&mut host)
        .add(FsMount::new("/app_home", dir.path.clone()).expect("valid mount"))
        .expect("registration");
    let rt = PathRuntime::empty(0x40000).write(0x10000, b"/app_home/Data\0");
    let fd = extract_fd(run(&mut host, &rt, fs_opendir(0x10000, 0x20000)), 0x20000);
    assert!(fd >= cellgov_ps3_abi::lv2::fs::LV2_FS_OBJECT_ID_BASE);
    assert_eq!(host.fs_store().open_dir_count(), 1);
}

#[test]
fn non_utf8_path_returns_enoent() {
    let mut host = Lv2Host::new();
    let rt = PathRuntime::empty(0x40000).write(0x10000, b"\xFF/Data\0");
    assert_immediate(
        run(&mut host, &rt, fs_opendir(0x10000, 0x20000)),
        errno::CELL_ENOENT.code,
        0,
    );
}
