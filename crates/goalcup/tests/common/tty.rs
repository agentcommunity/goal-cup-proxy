//! A child whose stdin, stdout and stderr are one pty, for the questions asked only on a terminal.

use std::io::{Read, Write};
use std::os::fd::{FromRawFd, OwnedFd};
use std::process::Command;

/// Runs `cmd` on a pty that already holds `typed`; gives the exit code and all it printed.
pub fn run(mut cmd: Command, typed: &str) -> (Option<i32>, String) {
    let (mut master, mut slave) = (0, 0);
    let none = std::ptr::null_mut();
    let rc = unsafe {
        libc::openpty(
            &mut master,
            &mut slave,
            none,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    assert_eq!(rc, 0, "no pty here");
    let (master, slave) = unsafe { (OwnedFd::from_raw_fd(master), OwnedFd::from_raw_fd(slave)) };
    let mut input = std::fs::File::from(master.try_clone().unwrap());
    input.write_all(typed.as_bytes()).unwrap();
    // Drained while the child runs, so output past the pty buffer cannot block it.
    let mut reader = std::fs::File::from(master);
    let drain = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = reader.read_to_end(&mut bytes);
        bytes
    });
    cmd.stdin(slave.try_clone().unwrap())
        .stdout(slave.try_clone().unwrap());
    let code = cmd.stderr(slave).status().expect("goalcup runs").code();
    drop(cmd);
    let all = drain.join().unwrap();
    (code, String::from_utf8_lossy(&all).into_owned())
}
