//! TC-072 (kode keluar saat SIGTERM) dan TC-075 (startup); menjalankan binary sungguhan.
#![allow(
    unused_crate_dependencies,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::assert_is_empty,
    clippy::similar_names,
    clippy::doc_markdown
)]

use std::io::Read;
use std::net::TcpStream;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn api() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_app-api"));
    command
        .env_remove("DATABASE_URL")
        .env_remove("API_BIND")
        .env_remove("API_ALLOW_PUBLIC_BIND")
        .env_remove("RUST_LOG")
        .env(
            "APP_SECRET_KEY",
            "BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwc=",
        )
        .env("PUBLIC_ORIGIN", "https://toko.test");
    command
}

fn run_failing(command: &mut Command) -> (Option<i32>, String) {
    let output = command.output().unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    (output.status.code(), text)
}

#[test]
fn startup_fails_without_database_url() {
    let (code, text) = run_failing(&mut api());
    assert_eq!(code, Some(1));
    assert!(text.contains("DATABASE_URL"), "{text}");
}

#[test]
fn startup_refuses_public_bind_and_mentions_adr_012() {
    let (code, text) = run_failing(
        api()
            .env("DATABASE_URL", "postgres://u:RAHASIA@127.0.0.1:1/db")
            .env("API_BIND", "0.0.0.0:8080"),
    );
    assert_eq!(code, Some(1));
    assert!(
        text.contains("ADR-012") && !text.contains("RAHASIA"),
        "{text}"
    );
}

#[test]
fn startup_fails_without_or_with_a_bad_secret_key_and_never_echoes_it() {
    let db = "postgres://u:p@127.0.0.1:1/db";
    let (code, text) = run_failing(api().env_remove("APP_SECRET_KEY").env("DATABASE_URL", db));
    assert_eq!(code, Some(1));
    assert!(text.contains("APP_SECRET_KEY"), "{text}");
    let (code, text) = run_failing(
        api()
            .env("APP_SECRET_KEY", "pendek-RAHASIAKU")
            .env("DATABASE_URL", db),
    );
    assert_eq!(code, Some(1));
    assert!(!text.contains("RAHASIAKU"), "{text}");
}

#[test]
fn startup_fails_with_a_missing_or_bad_public_origin() {
    let db = "postgres://u:p@127.0.0.1:1/db";
    let (code, text) = run_failing(api().env_remove("PUBLIC_ORIGIN").env("DATABASE_URL", db));
    assert_eq!(code, Some(1));
    assert!(text.contains("PUBLIC_ORIGIN"), "{text}");
    for bad in ["https://toko.test/path", "toko.test", "ftp://toko.test"] {
        let (code, text) = run_failing(api().env("PUBLIC_ORIGIN", bad).env("DATABASE_URL", db));
        assert_eq!(code, Some(1), "{bad}");
        assert!(text.contains("PUBLIC_ORIGIN"), "{bad}: {text}");
    }
}

#[test]
fn startup_reports_bad_or_unreachable_database_without_the_password() {
    let (code, text) = run_failing(api().env("DATABASE_URL", "bukan-url-RAHASIA"));
    assert_eq!(code, Some(1));
    assert!(!text.contains("RAHASIA"), "{text}");
    let (code, text) = run_failing(api().env(
        "DATABASE_URL",
        "postgres://pengguna:RAHASIA@127.0.0.1:1/toko",
    ));
    assert_eq!(code, Some(1));
    assert!(
        text.contains("127.0.0.1:1/toko") && !text.contains("RAHASIA"),
        "{text}"
    );
}

#[cfg(unix)]
#[test]
fn sigterm_stops_the_server_with_exit_code_zero() {
    let database_url = std::env::var("DATABASE_URL").unwrap();
    let port = {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.local_addr().unwrap().port()
    };
    let bind = format!("127.0.0.1:{port}");
    let mut child = api()
        .env("DATABASE_URL", database_url)
        .env("API_BIND", &bind)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    while TcpStream::connect(&bind).is_err() {
        assert!(Instant::now() < deadline, "server tidak menyala");
        assert!(
            child.try_wait().unwrap().is_none(),
            "server berhenti sebelum siap"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    let status = Command::new("kill")
        .args(["-TERM", &child.id().to_string()])
        .status()
        .unwrap();
    assert!(status.success());
    let exit = child.wait().unwrap();
    assert_eq!(exit.code(), Some(0));
    let mut logs = String::new();
    child
        .stdout
        .take()
        .unwrap()
        .read_to_string(&mut logs)
        .unwrap();
    assert!(
        logs.contains("api siap") && logs.contains("berhenti dengan rapi"),
        "{logs}"
    );
}

#[test]
fn startup_fails_with_an_invalid_rust_log() {
    let database_url = std::env::var("DATABASE_URL").unwrap();
    let (code, text) = run_failing(
        api()
            .env("DATABASE_URL", database_url)
            .env("RUST_LOG", "=[tidak-sah"),
    );
    assert_eq!(code, Some(1));
    assert!(text.contains("RUST_LOG"), "{text}");
}

#[test]
fn startup_fails_when_the_port_is_already_taken() {
    let database_url = std::env::var("DATABASE_URL").unwrap();
    let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let bind = taken.local_addr().unwrap().to_string();
    let (code, text) = run_failing(
        api()
            .env("DATABASE_URL", database_url)
            .env("API_BIND", &bind),
    );
    assert_eq!(code, Some(1));
    assert!(text.contains(&bind), "{text}");
}
