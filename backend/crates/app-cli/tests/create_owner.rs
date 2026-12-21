//! TC-091: `app-cli create-owner` (kata sandi lewat stdin, penolakan bila Pemilik sudah ada).
#![allow(unused_crate_dependencies, clippy::unwrap_used, clippy::expect_used)]

use std::process::Stdio;

use sqlx::PgPool;
use sqlx::postgres::PgConnectOptions;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

const KEY: &str = "BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwc=";
const PASSWORD: &str = "kata sandi awal yang kuat RAHASIA";

fn database_url(pool: &PgPool) -> String {
    let options: PgConnectOptions = pool.connect_options().as_ref().clone();
    format!(
        "postgres://shop:shop@{}:{}/{}",
        options.get_host(),
        options.get_port(),
        options.get_database().unwrap()
    )
}

async fn run(pool: &PgPool, args: &[&str], stdin: &str) -> (Option<i32>, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_app-cli"))
        .args(args)
        .env("DATABASE_URL", database_url(pool))
        .env("APP_SECRET_KEY", KEY)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin.as_bytes())
        .await
        .unwrap();
    let output = child.wait_with_output().await.unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    (output.status.code(), text)
}

#[sqlx::test(migrations = "../../migrations")]
async fn creates_the_first_owner_from_stdin_and_refuses_a_second_without_force(pool: PgPool) {
    let args = [
        "create-owner",
        "--email",
        "Pemilik@Toko.Example",
        "--name",
        "Pemilik",
    ];
    let (code, text) = run(&pool, &args, &format!("{PASSWORD}\n")).await;
    assert_eq!(code, Some(0), "{text}");
    assert!(!text.contains("RAHASIA"), "{text}");
    let row = sqlx::query!("SELECT email, role, must_change_password FROM admin_users")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(row.email, "pemilik@toko.example");
    assert_eq!(row.role, "owner");
    assert!(row.must_change_password);

    let again = [
        "create-owner",
        "--email",
        "kedua@toko.example",
        "--name",
        "Kedua",
    ];
    let (code, text) = run(&pool, &again, &format!("{PASSWORD}\n")).await;
    assert_eq!(code, Some(1), "{text}");
    assert!(
        text.contains("--force") && !text.contains("RAHASIA"),
        "{text}"
    );
    let count = sqlx::query!("SELECT count(*) AS n FROM admin_users")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count.n, Some(1));

    let forced = [
        "create-owner",
        "--email",
        "kedua@toko.example",
        "--name",
        "Kedua",
        "--force",
    ];
    let (code, text) = run(&pool, &forced, &format!("{PASSWORD}\n")).await;
    assert_eq!(code, Some(0), "{text}");
}

#[sqlx::test(migrations = "../../migrations")]
async fn rejects_password_arguments_weak_passwords_and_bad_usage(pool: PgPool) {
    let (code, text) = run(
        &pool,
        &[
            "create-owner",
            "--email",
            "a@b.co",
            "--name",
            "A",
            "--password",
            "RAHASIA",
        ],
        "",
    )
    .await;
    assert_eq!(code, Some(2), "{text}");
    assert!(!text.contains("RAHASIA"), "{text}");

    let (code, _) = run(&pool, &["create-owner", "--email", "a@b.co"], "x\n").await;
    assert_eq!(code, Some(2));
    let (code, _) = run(&pool, &["bukan-perintah"], "").await;
    assert_eq!(code, Some(2));

    let (code, text) = run(
        &pool,
        &["create-owner", "--email", "a@toko.example", "--name", "A"],
        "pendek\n",
    )
    .await;
    assert_eq!(code, Some(1), "{text}");
    assert!(!text.contains("pendek\n"), "{text}");
    let count = sqlx::query!("SELECT count(*) AS n FROM admin_users")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count.n, Some(0));
}

async fn run_with_env(
    args: &[&str],
    envs: &[(&str, &str)],
    removed: &[&str],
) -> (Option<i32>, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_app-cli"));
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for name in removed {
        command.env_remove(name);
    }
    for (name, value) in envs {
        command.env(name, value);
    }
    let output = command.output().await.unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    (output.status.code(), text)
}

#[tokio::test]
async fn reports_missing_or_bad_configuration_without_echoing_secrets() {
    let args = ["create-owner", "--email", "a@toko.example", "--name", "A"];
    let (code, text) = run_with_env(&args, &[("APP_SECRET_KEY", KEY)], &["DATABASE_URL"]).await;
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("DATABASE_URL"), "{text}");
    let (code, text) = run_with_env(
        &args,
        &[("DATABASE_URL", "postgres://u:p@127.0.0.1:1/db")],
        &["APP_SECRET_KEY"],
    )
    .await;
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("APP_SECRET_KEY"), "{text}");
    let (code, text) = run_with_env(
        &args,
        &[
            ("DATABASE_URL", "postgres://u:p@127.0.0.1:1/db"),
            ("APP_SECRET_KEY", "kunci-pendek-RAHASIAKU"),
        ],
        &[],
    )
    .await;
    assert_eq!(code, Some(1), "{text}");
    assert!(
        text.contains("APP_SECRET_KEY") && !text.contains("RAHASIAKU"),
        "{text}"
    );
}

#[tokio::test]
async fn unreachable_database_and_unknown_flags_fail_cleanly() {
    let args = ["create-owner", "--email", "a@toko.example", "--name", "A"];
    let (code, text) = run_with_env(
        &args,
        &[
            ("DATABASE_URL", "postgres://u:RAHASIA@127.0.0.1:1/db"),
            ("APP_SECRET_KEY", KEY),
        ],
        &[],
    )
    .await;
    assert_eq!(code, Some(1), "{text}");
    assert!(!text.contains("RAHASIA"), "{text}");
    let (code, text) = run_with_env(
        &["create-owner", "--email", "a@b.co", "--name", "A", "--aneh"],
        &[],
        &[],
    )
    .await;
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("--aneh"), "{text}");
}
