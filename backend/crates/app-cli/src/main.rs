//! Binary CLI operasi.
//!
//! Perintah (SPEC-006 Requirement 12.4):
//!
//! ```text
//! app-cli create-owner --email <email> --name <nama> [--force]
//! ```
//!
//! Kata sandi **tidak pernah** lewat argumen: dibaca dari terminal tanpa gema, atau dari baris
//! pertama stdin bila stdin bukan terminal. Butuh `DATABASE_URL` dan `APP_SECRET_KEY`.

use std::io::IsTerminal;
use std::process::ExitCode;
use std::sync::Arc;

use domain_admin_access::{AccessSettings, AdminAccess, Argon2Hasher, CreateUser, Role};
use secret_box::SecretBox;
use shared_kernel::SystemClock;

const USAGE: &str = "pemakaian: app-cli create-owner --email <email> --name <nama> [--force]";

struct CreateOwnerArgs {
    email: String,
    name: String,
    force: bool,
}

fn parse_create_owner(args: &[String]) -> Result<CreateOwnerArgs, String> {
    let mut email = None;
    let mut name = None;
    let mut force = false;
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--email" => email = iter.next().cloned(),
            "--name" => name = iter.next().cloned(),
            "--force" => force = true,
            other if other.starts_with("--password") => {
                return Err(
                    "kata sandi tidak boleh lewat argumen; masukkan lewat terminal atau stdin"
                        .to_owned(),
                );
            }
            other => return Err(format!("argumen tidak dikenal: {other}")),
        }
    }
    match (email, name) {
        (Some(email), Some(name)) if !email.is_empty() && !name.is_empty() => {
            Ok(CreateOwnerArgs { email, name, force })
        }
        _ => Err("--email dan --name wajib diisi".to_owned()),
    }
}

fn read_password() -> Result<String, String> {
    let password = if std::io::stdin().is_terminal() {
        rpassword::prompt_password("Kata sandi Pemilik: ")
    } else {
        // `rpassword::read_password` selalu membuka /dev/tty; untuk pipa baca stdin langsung.
        let mut line = String::new();
        std::io::stdin()
            .read_line(&mut line)
            .map(|_| line.trim_end_matches(['\r', '\n']).to_owned())
    };
    password.map_err(|_| "kata sandi tidak dapat dibaca".to_owned())
}

async fn create_owner(args: CreateOwnerArgs) -> Result<(), String> {
    let database_url = std::env::var("DATABASE_URL")
        .map_err(|_| "variabel lingkungan DATABASE_URL belum diatur".to_owned())?;
    let secret_key = std::env::var("APP_SECRET_KEY")
        .map_err(|_| "variabel lingkungan APP_SECRET_KEY belum diatur".to_owned())?;
    let secrets = SecretBox::from_env_value(&secret_key)
        .map_err(|error| format!("APP_SECRET_KEY tidak valid: {error}"))?;
    let password = read_password()?;
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(2)
        .acquire_timeout(std::time::Duration::from_secs(5))
        .connect(&database_url)
        .await
        .map_err(|_| "database tidak dapat dihubungi".to_owned())?;
    let hasher = Argon2Hasher::standard().map_err(|error| error.to_string())?;
    let access = AdminAccess::new(
        pool,
        Arc::new(SystemClock),
        hasher,
        secrets,
        AccessSettings::default(),
    );
    let user = access
        .create_owner(
            CreateUser {
                email: args.email,
                name: args.name,
                role: Role::Owner,
                password,
            },
            args.force,
        )
        .await
        .map_err(|error| match error {
            domain_admin_access::AccessError::OwnerExists => {
                "sudah ada Pemilik aktif; pakai --force bila memang perlu menambah Pemilik"
                    .to_owned()
            }
            other => format!(
                "gagal membuat Pemilik: {}",
                shared_kernel::DomainError::code(&other)
            ),
        })?;
    println!(
        "Pemilik dibuat: {} (wajib ganti kata sandi saat masuk pertama)",
        user.email()
    );
    Ok(())
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) != Some("create-owner") {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    }
    let result = match parse_create_owner(&args[1..]) {
        Ok(parsed) => create_owner(parsed).await,
        Err(message) => {
            eprintln!("app-cli: {message}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("app-cli: {message}");
            ExitCode::FAILURE
        }
    }
}
