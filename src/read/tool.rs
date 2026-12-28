//! Runs Apple's command-line tools for the few readings that a normal process may not take
//! itself: `ps` and `top` run as root, and `nettop` has a private permission.
//!
//! Output is passed on line by line as it arrives, so it never has to fit in memory.

use crate::history::clock;
use crate::sys::*;
use core::ffi::{c_char, c_void, CStr};
use core::ptr::{addr_of_mut, null, null_mut};

/// Longest line that is kept; the rest is cut off.
const LINE: usize = 256;
/// Tools that can run at the same time.
const JOBS: usize = 3;
const TIMEOUT: f64 = 6.0;

struct Job {
    pid: i32,
    fd: i32,
    source: Id,
    started: f64,
    line: [u8; LINE],
    len: usize,
    on_line: fn(usize, &[u8]),
    on_end: fn(usize),
}
const IDLE: Job = Job {
    pid: 0,
    fd: -1,
    source: NIL,
    started: 0.0,
    line: [0; LINE],
    len: 0,
    on_line: |_, _| {},
    on_end: |_| {},
};
static mut RUNNING: [Job; JOBS] = [IDLE; JOBS];

fn job(slot: usize) -> &'static mut Job {
    unsafe { &mut (*addr_of_mut!(RUNNING))[slot] }
}

/// Starts a tool in `slot`, unless one is still running there. `arguments` starts with its full
/// path. Nothing more is heard of a tool once it has been stopped.
pub fn start(slot: usize, arguments: &[&CStr], on_line: fn(usize, &[u8]), on_end: fn(usize)) {
    const O_RDONLY: i32 = 0;
    const O_WRONLY: i32 = 1;
    /// Files that are not listed in the actions stay closed in the child.
    const CLOEXEC_DEFAULT: i16 = 0x4000;
    const SETSIGDEF: i16 = 0x4;
    let j = job(slot);
    if j.pid != 0 {
        return;
    }
    let mut argv = [null::<c_char>(); 12];
    argv.iter_mut().zip(arguments).for_each(|(a, s)| *a = s.as_ptr());
    unsafe {
        let mut ends = [0; 2];
        if pipe(ends.as_mut_ptr()) != 0 {
            return;
        }
        let (mut actions, mut attributes) = (null_mut(), null_mut());
        posix_spawn_file_actions_init(&mut actions);
        posix_spawn_file_actions_addopen(&mut actions, 0, c"/dev/null".as_ptr(), O_RDONLY, 0);
        posix_spawn_file_actions_adddup2(&mut actions, ends[1], 1);
        posix_spawn_file_actions_addopen(&mut actions, 2, c"/dev/null".as_ptr(), O_WRONLY, 0);
        posix_spawnattr_init(&mut attributes);
        posix_spawnattr_setflags(&mut attributes, CLOEXEC_DEFAULT | SETSIGDEF);
        posix_spawnattr_setsigdefault(&mut attributes, &!0);
        let r = posix_spawn(
            &mut j.pid,
            argv[0],
            (&raw const actions).cast(),
            (&raw const attributes).cast(),
            argv.as_ptr(),
            environ,
        );
        posix_spawn_file_actions_destroy(&mut actions);
        posix_spawnattr_destroy(&mut attributes);
        close(ends[1]);
        if r != 0 {
            close(ends[0]);
            j.pid = 0;
            return;
        }
        (j.fd, j.started, j.len, j.on_line, j.on_end) = (ends[0], clock(), 0, on_line, on_end);
        j.source = watch(ends[0], slot, readable);
    }
}

/// Runs a tool and waits until it has ended. Only for processes that do not ignore SIGCHLD.
pub fn run(arguments: &[&CStr]) {
    let mut argv = [null::<c_char>(); 12];
    argv.iter_mut().zip(arguments).for_each(|(a, s)| *a = s.as_ptr());
    let (mut pid, mut status) = (0, 0);
    unsafe {
        if posix_spawn(&mut pid, argv[0], null(), null(), argv.as_ptr(), environ) == 0 {
            waitpid(pid, &mut status, 0);
        }
    }
}

/// Ends the tool in `slot`, if any.
pub fn stop(slot: usize) {
    let j = job(slot);
    if j.pid != 0 {
        unsafe { kill(j.pid, SIGTERM) };
        finish(j);
    }
}

/// The process in `slot`, or 0. Lists leave it out: it only runs because they are open.
pub fn pid(slot: usize) -> i32 {
    job(slot).pid
}

pub fn stop_all() {
    (0..JOBS).for_each(stop);
}

/// Ends tools that take too long. Call this regularly.
pub fn check_time() {
    for slot in 0..JOBS {
        if job(slot).pid != 0 && clock() - job(slot).started > TIMEOUT {
            stop(slot);
        }
    }
}

/// Closes our end. The process itself is cleaned up by macOS, because SIGCHLD is ignored.
fn finish(j: &mut Job) {
    unwatch(j.source);
    (j.pid, j.fd, j.source) = (0, -1, NIL);
}

extern "C" fn readable(slot: *mut c_void) {
    let slot = slot as usize;
    let j = job(slot);
    if j.pid == 0 {
        return;
    }
    let mut data = [0u8; 4096];
    let n = unsafe { read(j.fd, data.as_mut_ptr().cast(), data.len()) };
    if n <= 0 {
        let on_end = j.on_end;
        finish(j);
        on_end(slot);
        return;
    }
    let (on_line, pid) = (j.on_line, j.pid);
    // The receiver may stop the tool halfway through this chunk. The rest is then dropped.
    split(&mut j.line, &mut j.len, &data[..n as usize], |l| {
        if job(slot).pid == pid {
            on_line(slot, l);
        }
    });
}

/// Cuts incoming data into lines, keeping an unfinished one for next time.
fn split(line: &mut [u8; LINE], len: &mut usize, data: &[u8], mut f: impl FnMut(&[u8])) {
    for &c in data {
        if c == b'\n' {
            f(&line[..*len]);
            *len = 0;
        } else if *len < LINE {
            line[*len] = c;
            *len += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    extern "C" {
        fn write(fd: i32, data: *const c_void, n: usize) -> isize;
    }
    #[test]
    fn nothing_arrives_after_stopping() {
        static mut LINES: i32 = 0;
        let mut ends = [0; 2];
        unsafe {
            pipe(ends.as_mut_ptr());
            write(ends[1], b"a\nb\nc\nd\n".as_ptr().cast(), 8);
        }
        let j = job(2);
        (j.pid, j.fd) = (i32::MAX, ends[0]); // no such process
        j.source = watch(ends[0], 2, readable);
        j.on_line = |slot, line| unsafe {
            LINES += 1;
            if line == b"b" {
                stop(slot);
            }
        };
        readable(2 as *mut c_void);
        assert_eq!(unsafe { LINES }, 2);
        assert_eq!(job(2).pid, 0);
    }
    #[test]
    fn lines_survive_being_cut_anywhere() {
        let (mut line, mut len, mut out) = ([0; LINE], 0, vec![]);
        for part in ["on", "e\ntwo\n\nth", "ree\nrest"] {
            split(&mut line, &mut len, part.as_bytes(), |l| {
                out.push(String::from_utf8_lossy(l).into_owned())
            });
        }
        assert_eq!(out, ["one", "two", "", "three"]);
        let long = "x".repeat(1000) + "\n";
        split(&mut line, &mut len, long.as_bytes(), |l| out.push(l.len().to_string()));
        assert_eq!(out[4], "256");
    }
}
