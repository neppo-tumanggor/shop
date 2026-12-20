//! TC-051: `app-worker` sebagai proses (SPEC-003 Requirement 6.4 dan 6.5).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

// Dependensi pustaka dan binary tidak dipakai langsung oleh uji proses.
use shared_kernel as _;
use supervisor as _;
use tokio as _;
use tokio_util as _;
use tracing as _;
use tracing_subscriber as _;

const BIN: &str = env!("CARGO_BIN_EXE_app-worker");

fn wait_exit(child: &mut std::process::Child, limit: Duration) -> std::process::ExitStatus {
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return status;
        }
        assert!(
            start.elapsed() < limit,
            "proses tidak berhenti dalam {limit:?}"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[cfg(unix)]
#[test]
fn resilience_default_log_level_without_rust_log_still_starts() {
    let mut child = Command::new(BIN)
        .env_remove("RUST_LOG")
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap());
    let mut line = String::new();
    lines.read_line(&mut line).unwrap();
    assert!(line.contains("worker_started"), "{line}");
    let sent = Command::new("kill")
        .args(["-TERM", &child.id().to_string()])
        .status()
        .unwrap();
    assert!(sent.success());
    assert_eq!(
        wait_exit(&mut child, Duration::from_secs(5)).code(),
        Some(0)
    );
}

#[cfg(unix)]
#[test]
fn resilience_sigterm_exits_with_code_zero() {
    for signal in ["-TERM", "-INT"] {
        let mut child = Command::new(BIN)
            .env("RUST_LOG", "info")
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut lines = BufReader::new(child.stdout.take().unwrap());
        let mut line = String::new();
        lines.read_line(&mut line).unwrap(); // log pertama: worker siap
        assert!(line.contains("worker_started"), "{line}");
        let sent = Command::new("kill")
            .args([signal, &child.id().to_string()])
            .status()
            .unwrap();
        assert!(sent.success());
        let status = wait_exit(&mut child, Duration::from_secs(5));
        assert_eq!(status.code(), Some(0), "sinyal {signal}");
    }
}

#[test]
fn resilience_startup_failure_exits_non_zero_with_message() {
    let output = Command::new(BIN)
        .env("RUST_LOG", "foo=bukan_level")
        .output()
        .unwrap();
    assert_ne!(output.status.code(), Some(0));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("startup gagal"), "{stderr}");
}
