//! End-to-end tests for the harness's teardown.
//!
//! A sheet's child leads a session of its own, so it is not in `tumu`'s
//! process group and nothing in `termnix`'s own cleanup reaches it once `tumu`
//! is gone. The harness must therefore stop the sheets' processes before it
//! lets `tumu` go, so that a test that ends -- passes, fails, or panics mid-way
//! -- leaves no shell behind.

mod e2e;

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Writes `body` to a unique temp script and returns its path.
fn script(name: &str, body: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("tumu-e2e-{}-{}.sh", std::process::id(), name));
    fs::write(&path, format!("#!/bin/sh\n{body}\n")).expect("failed to write the test script");
    let mut perms = fs::metadata(&path).expect("stat the script").permissions();
    std::os::unix::fs::PermissionsExt::set_mode(&mut perms, 0o755);
    fs::set_permissions(&path, perms).expect("chmod the script");
    path
}

/// Whether a process whose command line contains `needle` is still running.
fn any_process_matches(needle: &str) -> bool {
    let Ok(output) = std::process::Command::new("ps")
        .args(["-A", "-o", "args="])
        .output()
    else {
        return false;
    };
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .any(|line| line.contains(needle))
}

/// Waits, for a bounded time, until no process matches `needle`.
fn wait_until_gone(needle: &str) -> bool {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if !any_process_matches(needle) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

#[test]
fn a_dropped_harness_leaves_no_sheet_shell_behind() {
    // The sheet keeps printing, so it is still alive and busy when the harness
    // is dropped: the shell is not allowed to simply have exited first.
    let shell = script(
        "teardown-shell",
        "echo SHEET-HELLO; while true; do echo SHELL-STILL-HERE; sleep 0.1; done",
    );
    let marker = shell.to_str().expect("utf-8 path").to_string();
    let mut tumu = e2e::TumuHarness::with_shell(40, 30, &marker);
    tumu.wait_for_text("SHEET-HELLO");
    assert!(
        any_process_matches(&marker),
        "the sheet's shell is running before the drop"
    );
    drop(tumu);
    assert!(
        wait_until_gone(&marker),
        "the sheet's shell is gone after the harness is dropped"
    );
}

#[test]
fn a_panicking_test_leaves_no_sheet_shell_behind() {
    // A test that panics drops the harness on the way out of the panic; the
    // shell must end with it, not outlive the process and hang on PID 1.
    let shell = script(
        "panic-shell",
        "echo SHEET-HELLO; while true; do echo SHELL-STILL-HERE; sleep 0.1; done",
    );
    let marker = shell.to_str().expect("utf-8 path").to_string();
    let result = std::panic::catch_unwind(|| {
        let mut tumu = e2e::TumuHarness::with_shell(40, 30, &marker);
        tumu.wait_for_text("SHEET-HELLO");
        panic!("on purpose, to unwind through the harness");
    });
    assert!(result.is_err(), "the inner panic should have unwound");
    assert!(
        wait_until_gone(&marker),
        "the sheet's shell is gone after a panicking test"
    );
}
