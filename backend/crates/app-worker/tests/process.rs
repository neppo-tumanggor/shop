//! TC-051: `app-worker` sebagai proses (SPEC-003 Requirement 6.4 dan 6.5).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

// Dependensi pustaka dan binary tidak dipakai langsung oleh uji proses.
use bytes as _;
use http_body_util as _;
use hyper as _;
use hyper_util as _;
use outbox as _;
use shared_kernel as _;
use sqlx as _;
use supervisor as _;
use thiserror as _;
use tokio as _;
use tokio_util as _;
use tracing as _;
use tracing_subscriber as _;

const BIN: &str = env!("CARGO_BIN_EXE_app-worker");
/// Rahasia uji untuk `Cache_Refresher` (minimal 32 karakter).
const SECRET: &str = "uji-uji-uji-uji-uji-uji-uji-uji-";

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
        .env("REVALIDATE_SECRET", SECRET)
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
            .env("REVALIDATE_SECRET", SECRET)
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

#[test]
fn startup_without_database_url_exits_non_zero_with_a_clear_message() {
    let output = Command::new(BIN)
        .env("RUST_LOG", "info")
        .env_remove("DATABASE_URL")
        .output()
        .unwrap();
    assert_ne!(output.status.code(), Some(0));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("startup gagal"), "{stderr}");
    assert!(stderr.contains("DATABASE_URL"), "{stderr}");
}

#[test]
fn startup_with_unreachable_database_fails_without_printing_the_password() {
    let output = Command::new(BIN)
        .env("RUST_LOG", "info")
        .env(
            "DATABASE_URL",
            "postgres://pengguna:KataSandiRahasia@127.0.0.1:1/toko",
        )
        .output()
        .unwrap();
    assert_ne!(output.status.code(), Some(0));
    let all = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stderr),
        String::from_utf8_lossy(&output.stdout)
    );
    assert!(all.contains("startup gagal"), "{all}");
    assert!(!all.contains("KataSandiRahasia"), "kata sandi bocor: {all}");
}

#[test]
fn startup_without_a_valid_revalidate_secret_exits_non_zero_without_printing_it() {
    for value in [None, Some("pendek-sekali-RAHASIA")] {
        let mut command = Command::new(BIN);
        command
            .env("RUST_LOG", "info")
            .env(
                "DATABASE_URL",
                std::env::var("DATABASE_URL").unwrap_or_default(),
            )
            .env_remove("REVALIDATE_SECRET");
        if let Some(value) = value {
            command.env("REVALIDATE_SECRET", value);
        }
        let output = command.output().unwrap();
        assert_ne!(output.status.code(), Some(0));
        let all = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stderr),
            String::from_utf8_lossy(&output.stdout)
        );
        assert!(all.contains("startup gagal"), "{all}");
        assert!(all.contains("REVALIDATE_SECRET"), "{all}");
        assert!(!all.contains("RAHASIA"), "{all}");
    }
}
