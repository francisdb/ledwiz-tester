//! The program as a whole, with a simulated board that writes down what it
//! is told.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
#[cfg(unix)]
use std::time::{Duration, Instant};

const OFF: &str = "40 00 00 00 00 02 00 00";
const ON_21: &str = "40 00 00 10 00 02 00 00";

fn program(log: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ledwiz-tester"));
    command.args(["--demo", "--demo-log"]).arg(log);
    command
}

fn lines(log: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(log).unwrap_or_default();
    text.lines().map(str::to_owned).collect()
}

#[cfg(unix)]
fn wait_for(what: &str, test: impl Fn() -> bool) {
    let start = Instant::now();
    while !test() {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "waited for {what}"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_pulse_ends_off() {
    let folder = tempfile::tempdir().unwrap();
    let log = folder.path().join("log");
    let status = program(&log).args(["pulse", "21"]).status().unwrap();
    assert!(status.success());
    let lines = lines(&log);
    assert_eq!(lines.iter().filter(|l| *l == ON_21).count(), 1);
    assert_eq!(lines.last().unwrap(), OFF);
}

/// Ctrl+C, and an SSH connection that drops.
#[cfg(unix)]
#[test]
fn everything_goes_off_when_the_tester_is_interrupted() {
    for signal in ["-INT", "-HUP"] {
        let folder = tempfile::tempdir().unwrap();
        let log = folder.path().join("log");
        let start = Instant::now();
        let mut child = program(&log)
            .args(["pulse", "21", "--test", "fade"])
            .spawn()
            .unwrap();
        wait_for("the output to go on", || {
            lines(&log).iter().any(|l| l == ON_21)
        });
        let pid = child.id().to_string();
        let done = Command::new("kill").args([signal, &pid]).status().unwrap();
        assert!(done.success());
        assert_eq!(child.wait().unwrap().code(), Some(130));
        assert!(start.elapsed() < Duration::from_secs(2));
        assert_eq!(lines(&log).last().unwrap(), OFF);
    }
}

#[test]
fn a_walk_goes_from_output_to_output() {
    let folder = tempfile::tempdir().unwrap();
    let log = folder.path().join("log");
    let mut child = program(&log)
        .args(["walk", "--from", "21", "--to", "22"])
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let mut keys = child.stdin.take().unwrap();
    // The first one twice.
    keys.write_all(b"\nr\n\n\n").unwrap();
    drop(keys);
    assert!(child.wait().unwrap().success());
    let lines = lines(&log);
    let times = |line: &str| lines.iter().filter(|l| *l == line).count();
    assert_eq!(times(ON_21), 2);
    assert_eq!(times("40 00 00 20 00 02 00 00"), 1);
    assert_eq!(lines.last().unwrap(), OFF);
}

#[test]
fn off_switches_everything_off() {
    let folder = tempfile::tempdir().unwrap();
    let log = folder.path().join("log");
    assert!(program(&log).arg("off").status().unwrap().success());
    assert_eq!(lines(&log).last().unwrap(), OFF);
}
