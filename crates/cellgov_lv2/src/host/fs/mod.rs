//! Dispatches `sys_fs_*` calls and shares path, mount, and record handling across their handlers.

mod close;
mod closedir;
mod flags;
mod lseek;
mod mount;
mod open;
mod opendir;
mod path;
mod ptr;
mod read;
mod readdir;
mod stat;
mod stat_layout;
mod write;

#[cfg(test)]
#[path = "tests/common.rs"]
mod common;

#[cfg(test)]
#[path = "tests/fs_answers_console_tests.rs"]
mod fs_answers_console_tests;

#[cfg(test)]
#[path = "tests/fs_constants_console_tests.rs"]
mod fs_constants_console_tests;

#[cfg(test)]
#[path = "tests/fs_blksize_console_tests.rs"]
mod fs_blksize_console_tests;

#[cfg(test)]
#[path = "tests/fs_unmounted_console_tests.rs"]
mod fs_unmounted_console_tests;
