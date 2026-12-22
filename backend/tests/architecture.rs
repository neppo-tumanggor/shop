//! Uji arsitektur (SPEC-001, Requirement 6).
//!
//! Menjaga dua hal secara otomatis:
//! 1. arah dependensi antar crate sesuai graf yang diizinkan di `context-map.md` bagian 5.1;
//! 2. kueri SQL hanya menyebut tabel berawalan konteks pemilik crate (`context-map.md` 5.2).
//!
//! Logika pemeriksaan ada di fungsi murni (`check_dependency_graph`, `check_sql_prefixes`)
//! agar bisa diuji dengan data palsu. Perubahan graf yang diizinkan wajib lewat ADR baru
//! (`context-map.md` 5.3).

// Kode uji boleh memakai `unwrap` dan `expect` (engineering-standards 2.1).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::assert_is_empty)]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Graf dependensi: nama crate → nama dependensi langsung (build dan normal, bukan dev).
type Graph = BTreeMap<String, BTreeSet<String>>;

/// Satu pelanggaran aturan arsitektur, dengan pesan yang menunjuk aturan sumbernya.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Violation(String);

impl fmt::Display for Violation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Dependensi pihak ketiga yang dilarang untuk crate `domain-*` (context-map 5.2).
const FORBIDDEN_FOR_DOMAIN: &[&str] = &["axum", "tower", "hyper"];

/// Crate yang boleh dipakai oleh setiap crate lain.
const SHARED_KERNEL: &str = "shared-kernel";

/// Crate domain (konteks) yang menulis event ke `outbox`.
const DOMAIN_CRATES: &[&str] = &[
    "domain-catalog",
    "domain-inventory",
    "domain-cart",
    "domain-sales",
    "domain-payment",
    "domain-shipping",
    "domain-customer",
    "domain-promotion",
    "domain-review",
    "domain-store",
    "domain-admin-access",
    "domain-audit",
];

/// Dependensi pihak ketiga yang boleh dipakai `shared-kernel` (SPEC-002 design, context-map R19).
const SHARED_KERNEL_ALLOWED_THIRD_PARTY: &[&str] =
    &["base64", "serde", "sqlx", "thiserror", "time", "uuid"];

/// Semua crate di workspace (module-map 2.2).
const ALL_CRATES: &[&str] = &[
    "shared-kernel",
    "domain-catalog",
    "domain-inventory",
    "domain-cart",
    "domain-sales",
    "domain-payment",
    "payment-manual",
    "domain-shipping",
    "domain-customer",
    "domain-promotion",
    "domain-review",
    "domain-store",
    "domain-admin-access",
    "domain-audit",
    "supervisor",
    "outbox",
    "notification",
    "reporting",
    "secret-box",
    "file-store",
    "app-api",
    "app-worker",
    "app-cli",
];

/// Membangun daftar izin dari `context-map.md` bagian 5.1.
fn allowed_graph() -> Graph {
    let mut allowed: Graph = ALL_CRATES
        .iter()
        .filter(|name| **name != SHARED_KERNEL)
        .map(|name| {
            (
                (*name).to_owned(),
                BTreeSet::from([SHARED_KERNEL.to_owned()]),
            )
        })
        .chain([(SHARED_KERNEL.to_owned(), BTreeSet::new())])
        .collect();

    let mut allow = |from: &str, to: &[&str]| {
        let entry = allowed.entry(from.to_owned()).or_default();
        entry.extend(to.iter().map(|name| (*name).to_owned()));
    };

    // app-api → semua crate domain + notification + reporting (+ crate infrastruktur dan plugin).
    let mut api: Vec<&str> = DOMAIN_CRATES.to_vec();
    api.extend([
        "payment-manual",
        "notification",
        "reporting",
        "supervisor",
        "outbox",
        "secret-box",
        "file-store",
    ]);
    allow("app-api", &api);
    // SPEC-006: CLI `create-owner` memakai use case akses admin dan crate rahasia (ADR-015).
    allow("app-cli", &["domain-admin-access", "secret-box"]);
    allow("domain-admin-access", &["secret-box"]);
    // SPEC-011 (ADR-017): Katalog menyimpan gambar lewat `file-store`; API dan pekerja merakitnya.
    allow("domain-catalog", &["file-store"]);
    allow(
        "app-worker",
        &[
            "domain-sales",
            "domain-inventory",
            "domain-payment",
            "notification",
            "domain-audit",
            "domain-admin-access",
            // SPEC-011: job `image_gc` memakai `Images::gc` dari Katalog.
            "domain-catalog",
            "supervisor",
            "outbox",
            "file-store",
        ],
    );
    allow(
        "domain-sales",
        &[
            "domain-catalog",
            "domain-inventory",
            "domain-cart",
            "domain-shipping",
            "domain-promotion",
            "domain-customer",
            "domain-payment",
        ],
    );
    allow("domain-cart", &["domain-catalog"]);
    allow("domain-inventory", &["domain-catalog"]);
    allow("payment-manual", &["domain-payment"]);
    // semua crate domain → outbox (hanya untuk menulis event); notification dan audit membacanya.
    for name in DOMAIN_CRATES.iter().chain(&["notification"]) {
        allow(name, &["outbox"]);
    }
    allowed
}

/// Memeriksa graf dependensi terhadap daftar izin.
///
/// Sebuah sisi internal (crate → crate lain di `graph`) harus ada di `allowed`. Crate `domain-*`
/// juga tidak boleh memakai `axum`, `tower`, atau `hyper`. Semua pelanggaran dikumpulkan.
fn check_dependency_graph(graph: &Graph, allowed: &Graph) -> Vec<Violation> {
    let mut violations = Vec::new();
    for (krate, deps) in graph {
        for dep in deps {
            if graph.contains_key(dep) {
                let permitted = allowed.get(krate).is_some_and(|set| set.contains(dep));
                if !permitted {
                    violations.push(Violation(format!(
                        "crate {krate} tidak boleh bergantung pada crate {dep} (context-map 5.2)"
                    )));
                }
            } else if krate.starts_with("domain-") && FORBIDDEN_FOR_DOMAIN.contains(&dep.as_str()) {
                violations.push(Violation(format!(
                    "crate {krate} tidak boleh bergantung pada {dep}: crate domain bebas HTTP \
                     (context-map 5.2)"
                )));
            }
        }
    }
    violations.sort();
    violations
}

/// Memeriksa daftar izin dependensi `shared-kernel` (SPEC-002, Requirement 1.3 dan 1.4).
///
/// Dependensi normal dan build harus subset [`SHARED_KERNEL_ALLOWED_THIRD_PARTY`]; dependensi ke
/// crate workspace ikut ditolak karena bukan anggota daftar. Dev-dependency sudah disaring.
fn check_shared_kernel_dependencies(graph: &Graph) -> Vec<Violation> {
    let mut violations: Vec<Violation> = graph
        .get(SHARED_KERNEL)
        .into_iter()
        .flatten()
        .filter(|dep| !SHARED_KERNEL_ALLOWED_THIRD_PARTY.contains(&dep.as_str()))
        .map(|dep| {
            Violation(format!(
                "shared-kernel hanya boleh bergantung pada daftar izin SPEC-002 (context-map R19): \
                 dependensi {dep} tidak diizinkan"
            ))
        })
        .collect();
    violations.sort();
    violations
}

/// Aturan awalan tabel untuk satu crate.
#[derive(Debug, Clone, PartialEq, Eq)]
struct PrefixRule {
    /// Awalan tabel yang dimiliki crate (mis. `sales_`); kosong bila crate tidak punya tabel.
    prefixes: Vec<&'static str>,
    /// `true` bila crate hanya membaca (mis. `reporting`): `FROM`/`JOIN` boleh ke tabel mana saja.
    read_any: bool,
}

/// Pemetaan crate → awalan tabel (module-map 2.2, kolom "Tabel milik").
fn prefix_map() -> BTreeMap<String, PrefixRule> {
    let owned: &[(&str, &[&str])] = &[
        ("domain-catalog", &["catalog_"]),
        ("domain-inventory", &["inventory_"]),
        ("domain-cart", &["cart_"]),
        ("domain-sales", &["sales_"]),
        ("domain-payment", &["payment_"]),
        ("domain-shipping", &["shipping_"]),
        ("domain-customer", &["customer_"]),
        ("domain-promotion", &["promotion_"]),
        ("domain-review", &["review_"]),
        ("domain-store", &["store_"]),
        ("domain-admin-access", &["admin_"]),
        ("domain-audit", &["audit_"]),
        ("outbox", &["outbox_"]),
        ("notification", &["notification_"]),
    ];
    let mut map: BTreeMap<String, PrefixRule> = ALL_CRATES
        .iter()
        .map(|name| {
            (
                (*name).to_owned(),
                PrefixRule {
                    prefixes: Vec::new(),
                    read_any: false,
                },
            )
        })
        .collect();
    for (name, prefixes) in owned {
        map.insert(
            (*name).to_owned(),
            PrefixRule {
                prefixes: prefixes.to_vec(),
                read_any: false,
            },
        );
    }
    map.insert(
        "reporting".to_owned(),
        PrefixRule {
            prefixes: vec!["report_"],
            read_any: true,
        },
    );
    map
}

/// Nama konteks pada nama berkas migrasi → crate pemilik.
fn migration_context_map() -> BTreeMap<&'static str, &'static str> {
    BTreeMap::from([
        ("catalog", "domain-catalog"),
        ("inventory", "domain-inventory"),
        ("cart", "domain-cart"),
        ("sales", "domain-sales"),
        ("payment", "domain-payment"),
        ("shipping", "domain-shipping"),
        ("customer", "domain-customer"),
        ("promotion", "domain-promotion"),
        ("review", "domain-review"),
        ("store", "domain-store"),
        ("admin", "domain-admin-access"),
        ("audit", "domain-audit"),
        ("outbox", "outbox"),
        ("notification", "notification"),
        ("report", "reporting"),
    ])
}

/// Cara tabel disebut dalam SQL.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TableUse {
    /// `FROM` atau `JOIN`: hanya membaca.
    Read,
    /// `INTO`, `UPDATE`, `CREATE TABLE`, `ALTER TABLE`: mengubah.
    Write,
}

/// Memecah SQL menjadi token huruf kecil (kata, angka, tanda baca satu karakter).
fn tokenize_sql(sql: &str) -> Vec<String> {
    let mut cleaned = String::with_capacity(sql.len());
    for line in sql.lines() {
        cleaned.push_str(line.split("--").next().unwrap_or(""));
        cleaned.push('\n');
    }
    let mut tokens = Vec::new();
    let mut word = String::new();
    for ch in cleaned.chars() {
        if ch.is_alphanumeric() || matches!(ch, '_' | '.' | '"') {
            word.push(ch.to_ascii_lowercase());
        } else {
            if !word.is_empty() {
                tokens.push(std::mem::take(&mut word));
            }
            if !ch.is_whitespace() {
                tokens.push(ch.to_string());
            }
        }
    }
    if !word.is_empty() {
        tokens.push(word);
    }
    tokens
}

/// Membersihkan nama tabel: buang tanda kutip dan awalan skema (`public.`).
fn normalize_table(token: &str) -> String {
    let unquoted = token.replace('"', "");
    unquoted.rsplit('.').next().unwrap_or("").to_owned()
}

/// Mengambil semua nama tabel yang disebut dalam teks SQL beserta cara pemakaiannya.
///
/// Pendekatan token sederhana (bukan parser SQL penuh): cukup untuk pola `FROM`, `JOIN`, `INTO`,
/// `UPDATE`, `CREATE TABLE`, dan `ALTER TABLE`. Nama CTE (`WITH x AS (...)`) diabaikan.
fn extract_tables(sql: &str) -> Vec<(String, TableUse)> {
    let tokens = tokenize_sql(sql);
    let ctes: BTreeSet<&str> = tokens
        .windows(3)
        .filter(|w| w[1] == "as" && w[2] == "(")
        .map(|w| w[0].as_str())
        .collect();
    let skip_words = [
        "only", "lateral", "if", "not", "exists", "select", "set", "(", ";", ")",
    ];

    let mut found = Vec::new();
    for (index, token) in tokens.iter().enumerate() {
        let previous = index.checked_sub(1).map(|i| tokens[i].as_str());
        let (usage, start) = match token.as_str() {
            "from" if previous != Some("distinct") => (TableUse::Read, index + 1),
            "join" => (TableUse::Read, index + 1),
            "into" => (TableUse::Write, index + 1),
            // `ON UPDATE CASCADE`, `FOR UPDATE`, dan `UPDATE OF kolom` (pemicu) bukan penyebutan tabel.
            "update"
                if !matches!(previous, Some("on" | "for"))
                    && tokens.get(index + 1).map(String::as_str) != Some("of") =>
            {
                (TableUse::Write, index + 1)
            }
            "table" if matches!(previous, Some("create" | "alter")) => (TableUse::Write, index + 1),
            _ => continue,
        };
        let name = tokens[start..]
            .iter()
            .find(|candidate| !matches!(candidate.as_str(), "only" | "if" | "not" | "exists"));
        if let Some(name) = name {
            if skip_words.contains(&name.as_str()) || ctes.contains(name.as_str()) {
                continue;
            }
            let table = normalize_table(name);
            if !table.is_empty() {
                found.push((table, usage));
            }
        }
    }
    found
}

/// Satu berkas sumber (atau migrasi) yang diperiksa.
#[derive(Debug, Clone)]
struct SqlFile {
    /// Crate pemilik berkas ini.
    krate: String,
    /// Jalur berkas, hanya untuk pesan galat.
    path: String,
    /// Potongan SQL yang ada di dalam berkas.
    statements: Vec<String>,
}

/// Memeriksa bahwa setiap tabel yang disebut berawalan konteks pemilik crate.
fn check_sql_prefixes(
    files: &[SqlFile],
    prefix_map: &BTreeMap<String, PrefixRule>,
) -> Vec<Violation> {
    let mut violations = Vec::new();
    for file in files {
        let Some(rule) = prefix_map.get(&file.krate) else {
            violations.push(Violation(format!(
                "{}: crate {} tidak ada di pemetaan awalan tabel",
                file.path, file.krate
            )));
            continue;
        };
        for statement in &file.statements {
            for (table, usage) in extract_tables(statement) {
                let owned = rule.prefixes.iter().any(|prefix| table.starts_with(prefix));
                // `FROM UNNEST(...)` adalah fungsi himpunan (penulisan massal), bukan tabel.
                if owned || table == "unnest" || (rule.read_any && usage == TableUse::Read) {
                    continue;
                }
                violations.push(Violation(format!(
                    "{}: tabel `{table}` tidak berawalan konteks crate {} \
                     (context-map 5.2, engineering-standards 2.5)",
                    file.path, file.krate
                )));
            }
        }
    }
    violations.sort();
    violations
}

// ---------------------------------------------------------------------------------------------
// Membaca data nyata
// ---------------------------------------------------------------------------------------------

fn backend_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Mengubah keluaran `cargo metadata --no-deps` menjadi graf. Hanya paket di bawah `crates/`.
fn graph_from_metadata(json: &str) -> Graph {
    let value: serde_json::Value = serde_json::from_str(json).expect("metadata bukan JSON valid");
    let mut graph = Graph::new();
    for package in value["packages"]
        .as_array()
        .expect("metadata tanpa packages")
    {
        let manifest = package["manifest_path"].as_str().unwrap_or("");
        if !manifest.contains("/crates/") {
            continue;
        }
        let name = package["name"]
            .as_str()
            .expect("paket tanpa nama")
            .to_owned();
        let deps = package["dependencies"]
            .as_array()
            .map_or(&[][..], Vec::as_slice)
            .iter()
            // `kind` null = dependensi normal; "build" ikut dihitung; "dev" diabaikan.
            .filter(|dep| dep["kind"].as_str() != Some("dev"))
            .filter_map(|dep| dep["name"].as_str().map(str::to_owned))
            .collect();
        graph.insert(name, deps);
    }
    graph
}

fn real_graph() -> Graph {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned());
    let output = Command::new(cargo)
        .args([
            "metadata",
            "--format-version",
            "1",
            "--no-deps",
            "--manifest-path",
        ])
        .arg(backend_dir().join("Cargo.toml"))
        .output()
        .expect("gagal menjalankan cargo metadata");
    assert!(
        output.status.success(),
        "cargo metadata gagal: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    graph_from_metadata(&String::from_utf8(output.stdout).expect("keluaran bukan UTF-8"))
}

/// Mengumpulkan semua berkas dengan ekstensi tertentu di bawah `dir`.
fn files_with_extension(dir: &Path, extension: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return found;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            found.extend(files_with_extension(&path, extension));
        } else if path.extension().is_some_and(|ext| ext == extension) {
            found.push(path);
        }
    }
    found.sort();
    found
}

/// Mengambil isi semua literal string dari kode Rust (biasa, mentah `r#"..."#`).
fn string_literals(source: &str) -> Vec<String> {
    let chars: Vec<char> = source.chars().collect();
    let mut literals = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            // Komentar baris: lewati sampai akhir baris.
            '/' if chars.get(i + 1) == Some(&'/') => {
                while i < chars.len() && chars[i] != '\n' {
                    i += 1;
                }
            }
            'r' if matches!(chars.get(i + 1), Some('"' | '#'))
                && (i == 0 || !(chars[i - 1].is_alphanumeric() || chars[i - 1] == '_')) =>
            {
                let mut j = i + 1;
                let mut hashes = 0;
                while chars.get(j) == Some(&'#') {
                    hashes += 1;
                    j += 1;
                }
                if chars.get(j) != Some(&'"') {
                    i += 1;
                    continue;
                }
                j += 1;
                let start = j;
                let closing: String = std::iter::once('"')
                    .chain(std::iter::repeat_n('#', hashes))
                    .collect();
                let closing: Vec<char> = closing.chars().collect();
                while j < chars.len() && chars[j..].get(..closing.len()) != Some(closing.as_slice())
                {
                    j += 1;
                }
                literals.push(chars[start..j.min(chars.len())].iter().collect());
                i = j + closing.len();
            }
            '"' => {
                let mut j = i + 1;
                let mut text = String::new();
                while j < chars.len() && chars[j] != '"' {
                    if chars[j] == '\\' {
                        j += 1;
                    }
                    if let Some(ch) = chars.get(j) {
                        text.push(*ch);
                    }
                    j += 1;
                }
                literals.push(text);
                i = j + 1;
            }
            _ => i += 1,
        }
    }
    literals
}

/// Apakah literal ini tampak seperti pernyataan SQL (bukan teks biasa)?
fn looks_like_sql(text: &str) -> bool {
    let first = text
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    matches!(
        first.as_str(),
        "select" | "insert" | "update" | "delete" | "with" | "create" | "alter"
    ) && text.split_whitespace().count() > 1
}

fn real_source_files() -> Vec<SqlFile> {
    let mut files = Vec::new();
    let crates_dir = backend_dir().join("crates");
    let Ok(entries) = fs::read_dir(&crates_dir) else {
        return files;
    };
    for entry in entries.flatten() {
        let krate = entry.file_name().to_string_lossy().into_owned();
        for path in files_with_extension(&entry.path().join("src"), "rs") {
            // Uji integrasi (`#[cfg(test)]`) boleh memeriksa tabel konteks lain, seperti berkas di
            // `tests/` yang memang tidak dipindai; kode produksi tetap dipindai.
            if path
                .components()
                .any(|part| part.as_os_str() == "integration")
            {
                continue;
            }
            let source = fs::read_to_string(&path).expect("gagal membaca berkas Rust");
            let statements: Vec<String> = string_literals(&source)
                .into_iter()
                .filter(|text| looks_like_sql(text))
                .collect();
            if !statements.is_empty() {
                files.push(SqlFile {
                    krate: krate.clone(),
                    path: path.display().to_string(),
                    statements,
                });
            }
        }
    }
    files
}

/// Menentukan crate pemilik migrasi dari nama berkas `YYYYMMDDHHMMSS_<konteks>_<deskripsi>.sql`.
fn migration_owner(file_name: &str) -> Option<&'static str> {
    let context = file_name.split('_').nth(1)?;
    migration_context_map().get(context).copied()
}

fn real_migrations() -> (Vec<SqlFile>, Vec<Violation>) {
    let mut files = Vec::new();
    let mut violations = Vec::new();
    for path in files_with_extension(&backend_dir().join("migrations"), "sql") {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        match migration_owner(&name) {
            Some(owner) => {
                let sql = fs::read_to_string(&path).expect("gagal membaca migrasi");
                files.push(SqlFile {
                    krate: owner.to_owned(),
                    path: name,
                    statements: vec![sql],
                });
            }
            None => violations.push(Violation(format!(
                "{name}: nama migrasi harus `YYYYMMDDHHMMSS_<konteks>_<deskripsi>.sql` dengan \
                 konteks yang dikenal (engineering-standards 2.5)"
            ))),
        }
    }
    (files, violations)
}

/// Gagal dengan **semua** pelanggaran sekaligus, bukan hanya yang pertama.
/// Berkas (relatif terhadap `crates/app-api/src`) yang boleh memakai `.route(` mentah
/// (SPEC-005 Req 8.1): rute internal yang sengaja tidak masuk `OpenAPI`.
const RAW_ROUTE_ALLOWLIST: &[&str] = &["routes/internal.rs"];

/// Aturan SPEC-005: rute bisnis hanya lewat `OpenApiRouter::routes(routes!(..))`, jadi `.route(`
/// mentah di `app-api` hanya boleh muncul di daftar izin. Baris komentar diabaikan.
fn check_raw_routes(files: &[(String, String)]) -> Vec<Violation> {
    let mut violations = Vec::new();
    for (path, source) in files {
        if RAW_ROUTE_ALLOWLIST.contains(&path.as_str()) {
            continue;
        }
        for (index, line) in source.lines().enumerate() {
            if !line.trim_start().starts_with("//") && line.contains(".route(") {
                violations.push(Violation(format!(
                    "app-api/src/{path}:{}: `.route(` mentah; daftarkan lewat OpenApiRouter \
                     `routes!(..)` agar rute terdokumentasi (SPEC-005 Req 8.1)",
                    index + 1
                )));
            }
        }
    }
    violations
}

/// SPEC-006 Req 9.2: rute `/admin/` hanya di `routes/admin_*.rs`, dan di sana hanya langkah
/// masuk (`login`, `totp_enroll`, `totp_verify`) yang boleh memakai `.routes(routes!(..))`
/// polos; selainnya wajib lewat `admin_route` agar autentikasi dan izin tidak terlewat.
const PUBLIC_ADMIN_HANDLERS: &[&str] = &["login", "totp_enroll", "totp_verify"];

fn check_admin_routes(files: &[(String, String)]) -> Vec<Violation> {
    let mut violations = Vec::new();
    for (path, source) in files {
        let is_admin_file = path.starts_with("routes/admin_") && path != "routes/admin_route.rs";
        for (index, line) in source.lines().enumerate() {
            let trimmed = line.trim_start();
            if trimmed.starts_with("//") {
                continue;
            }
            let at = format!("app-api/src/{path}:{}", index + 1);
            if trimmed.contains("path = \"/admin/") && !is_admin_file {
                violations.push(Violation(format!(
                    "{at}: path `/admin/` hanya boleh di routes/admin_*.rs (SPEC-006 Req 9.2)"
                )));
            }
            if is_admin_file && trimmed.contains(".routes(routes!(") {
                let public = PUBLIC_ADMIN_HANDLERS
                    .iter()
                    .any(|name| trimmed.contains(&format!("routes!({name})")));
                if !public {
                    violations.push(Violation(format!(
                        "{at}: rute admin tanpa `admin_route`; hanya login, totp_enroll, \
                         totp_verify yang publik (SPEC-006 Req 9.2)"
                    )));
                }
            }
        }
    }
    violations
}

/// SPEC-006 dan SPEC-010: lapisan `domain/` murni, tanpa `sqlx`, `axum`, `tokio`, atau `tower`.
fn check_pure_domain(krate: &str, files: &[(String, String)]) -> Vec<Violation> {
    let mut violations = Vec::new();
    for (path, source) in files {
        if !path.starts_with("domain/") {
            continue;
        }
        for (index, line) in source.lines().enumerate() {
            let trimmed = line.trim_start();
            if trimmed.starts_with("//") {
                continue;
            }
            for banned in ["sqlx::", "axum::", "tokio::", "tower::"] {
                if (trimmed.starts_with("use ") || trimmed.contains(banned))
                    && trimmed.contains(banned)
                {
                    violations.push(Violation(format!(
                        "{krate}/src/{path}:{}: lapisan domain memakai {banned}",
                        index + 1
                    )));
                }
            }
        }
    }
    violations
}

fn crate_sources(krate: &str) -> Vec<(String, String)> {
    let root = backend_dir().join("crates").join(krate).join("src");
    files_with_extension(&root, "rs")
        .into_iter()
        .map(|path| {
            let relative = path
                .strip_prefix(&root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            (relative, fs::read_to_string(&path).unwrap())
        })
        .collect()
}

fn app_api_sources() -> Vec<(String, String)> {
    let root = backend_dir().join("crates/app-api/src");
    files_with_extension(&root, "rs")
        .into_iter()
        .map(|path| {
            let relative = path
                .strip_prefix(&root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            (relative, fs::read_to_string(&path).unwrap())
        })
        .collect()
}

fn assert_no_violations(violations: &[Violation]) {
    assert!(
        violations.is_empty(),
        "{} pelanggaran arsitektur:\n  - {}",
        violations.len(),
        violations
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n  - ")
    );
}

// ---------------------------------------------------------------------------------------------
// Uji pada data nyata repositori
// ---------------------------------------------------------------------------------------------

#[test]
fn real_workspace_follows_dependency_graph() {
    let graph = real_graph();
    for name in ALL_CRATES {
        assert!(
            graph.contains_key(*name),
            "crate {name} (module-map 2.2) belum ada di workspace"
        );
    }
    assert_no_violations(&check_dependency_graph(&graph, &allowed_graph()));
}

#[test]
fn real_shared_kernel_uses_only_allowed_dependencies() {
    assert_no_violations(&check_shared_kernel_dependencies(&real_graph()));
}

#[test]
fn real_sql_uses_owner_prefixes() {
    let map = prefix_map();
    let mut files = real_source_files();
    let (migrations, mut violations) = real_migrations();
    files.extend(migrations);
    violations.extend(check_sql_prefixes(&files, &map));
    violations.retain(|v| !is_allowed_cross_read(&v.0));
    assert_no_violations(&violations);
}

/// Pengecualian tercatat (SPEC-012 design Data Models): migrasi inventori membaca
/// `catalog_variants` satu kali untuk menyalin id varian ke stok awal (tanpa kunci asing).
fn is_allowed_cross_read(message: &str) -> bool {
    message.starts_with("20261222080000_inventory_create_tables.sql:")
        && message.contains("`catalog_variants`")
}

// ---------------------------------------------------------------------------------------------
// Uji negatif dengan fixture (TC-032, TC-033)
// ---------------------------------------------------------------------------------------------

#[test]
fn real_app_api_has_no_undocumented_raw_routes() {
    let files = app_api_sources();
    assert!(files.iter().any(|(path, _)| path == "routes/internal.rs"));
    assert_no_violations(&check_raw_routes(&files));
}

#[test]
fn raw_routes_are_flagged_outside_the_allowlist_only() {
    let source = "let r = Router::new().route(\"/x\", get(h));\n// .route( di komentar\n";
    let flagged = check_raw_routes(&[("routes/orders.rs".to_owned(), source.to_owned())]);
    assert_eq!(flagged.len(), 1);
    assert!(flagged[0].to_string().contains("routes/orders.rs:1"));
    let allowed = check_raw_routes(&[("routes/internal.rs".to_owned(), source.to_owned())]);
    assert_eq!(allowed, Vec::<Violation>::new());
    let documented = "OpenApiRouter::new().routes(routes!(list_orders))";
    let clean = check_raw_routes(&[("routes/orders.rs".to_owned(), documented.to_owned())]);
    assert_eq!(clean, Vec::<Violation>::new());
}

#[test]
fn real_admin_routes_are_all_guarded() {
    assert_no_violations(&check_admin_routes(&app_api_sources()));
}

#[test]
fn admin_route_lint_flags_unguarded_and_misplaced_routes() {
    let unguarded = "let r = router.routes(routes!(list_users));\n";
    let flagged = check_admin_routes(&[("routes/admin_users.rs".to_owned(), unguarded.to_owned())]);
    assert_eq!(flagged.len(), 1);
    let public = "let r = router.routes(routes!(login));\n";
    assert!(
        check_admin_routes(&[("routes/admin_auth.rs".to_owned(), public.to_owned())]).is_empty()
    );
    let guarded = "let r = admin_route(r, manage, routes!(list_users));\n";
    assert!(
        check_admin_routes(&[("routes/admin_users.rs".to_owned(), guarded.to_owned())]).is_empty()
    );
    let misplaced = "#[utoipa::path(get, path = \"/admin/x\")]\n";
    assert_eq!(
        check_admin_routes(&[("routes/orders.rs".to_owned(), misplaced.to_owned())]).len(),
        1
    );
}

#[test]
fn real_admin_domain_layer_is_pure() {
    assert_no_violations(&check_pure_domain(
        "domain-admin-access",
        &crate_sources("domain-admin-access"),
    ));
}

/// SPEC-012 Requirement 1.3: aturan stok murni.
#[test]
fn real_inventory_domain_layer_is_pure() {
    assert_no_violations(&check_pure_domain(
        "domain-inventory",
        &crate_sources("domain-inventory"),
    ));
}

/// SPEC-012 Requirement 15.6: `domain-catalog` tidak boleh bergantung pada `domain-inventory`.
#[test]
fn real_catalog_does_not_depend_on_inventory() {
    let graph = real_graph();
    let deps = graph
        .get("domain-catalog")
        .expect("domain-catalog ada di graf");
    assert!(!deps.contains("domain-inventory"));
}

/// SPEC-010 Requirement 1.2: aturan hierarki, slug, dan urutan murni.
#[test]
fn real_catalog_domain_layer_is_pure() {
    assert_no_violations(&check_pure_domain(
        "domain-catalog",
        &crate_sources("domain-catalog"),
    ));
}

#[test]
fn pure_domain_lint_flags_infrastructure_imports() {
    let dirty = "use sqlx::PgPool;\n";
    assert_eq!(
        check_pure_domain("x", &[("domain/x.rs".to_owned(), dirty.to_owned())]).len(),
        1
    );
    assert!(
        check_pure_domain("x", &[("application/x.rs".to_owned(), dirty.to_owned())]).is_empty()
    );
}

fn fixture(name: &str) -> String {
    fs::read_to_string(backend_dir().join("tests/fixtures").join(name))
        .expect("fixture tidak terbaca")
}

#[test]
fn fixture_valid_graph_is_accepted() {
    let graph = graph_from_metadata(&fixture("metadata_valid.json"));
    assert_eq!(check_dependency_graph(&graph, &allowed_graph()), Vec::new());
}

#[test]
fn fixture_forbidden_graph_is_rejected_with_all_violations() {
    let graph = graph_from_metadata(&fixture("metadata_forbidden.json"));
    let violations: Vec<String> = check_dependency_graph(&graph, &allowed_graph())
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(
        violations,
        vec![
            "crate domain-catalog tidak boleh bergantung pada axum: crate domain bebas HTTP \
             (context-map 5.2)",
            "crate domain-catalog tidak boleh bergantung pada crate domain-sales (context-map 5.2)",
            "crate domain-payment tidak boleh bergantung pada crate app-api (context-map 5.2)",
        ]
    );
}

#[test]
fn shared_kernel_allows_listed_dependencies() {
    let graph = Graph::from([(
        SHARED_KERNEL.to_owned(),
        SHARED_KERNEL_ALLOWED_THIRD_PARTY
            .iter()
            .map(|name| (*name).to_owned())
            .collect(),
    )]);
    assert_eq!(check_shared_kernel_dependencies(&graph), Vec::new());
}

#[test]
fn shared_kernel_rejects_unlisted_and_workspace_dependencies() {
    let graph = Graph::from([(
        SHARED_KERNEL.to_owned(),
        ["uuid", "tokio", "domain-catalog"]
            .iter()
            .map(|name| (*name).to_owned())
            .collect(),
    )]);
    let violations: Vec<String> = check_shared_kernel_dependencies(&graph)
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(
        violations,
        vec![
            "shared-kernel hanya boleh bergantung pada daftar izin SPEC-002 (context-map R19): \
             dependensi domain-catalog tidak diizinkan",
            "shared-kernel hanya boleh bergantung pada daftar izin SPEC-002 (context-map R19): \
             dependensi tokio tidak diizinkan",
        ]
    );
}

#[test]
fn fixture_dev_dependencies_are_ignored() {
    let graph = graph_from_metadata(&fixture("metadata_forbidden.json"));
    assert!(!graph["domain-shipping"].contains("domain-sales"));
}

fn sql_fixture(krate: &str, name: &str) -> SqlFile {
    let sql = fixture(&format!("sql/{name}"));
    SqlFile {
        krate: krate.to_owned(),
        path: name.to_owned(),
        statements: vec![sql],
    }
}

#[test]
fn fixture_valid_sql_is_accepted() {
    let files = [sql_fixture("domain-sales", "sales_good.sql")];
    assert_eq!(check_sql_prefixes(&files, &prefix_map()), Vec::new());
}

#[test]
fn fixture_sql_without_context_prefix_is_rejected() {
    let files = [sql_fixture("domain-sales", "sales_bad.sql")];
    let violations: Vec<String> = check_sql_prefixes(&files, &prefix_map())
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(violations.len(), 3, "{violations:#?}");
    assert!(violations.iter().any(|v| v.contains("`catalog_products`")));
    assert!(violations.iter().any(|v| v.contains("`orders`")));
    assert!(violations.iter().any(|v| v.contains("`inventory_stock`")));
}

#[test]
fn reporting_may_read_any_table_but_not_write() {
    let files = [sql_fixture("reporting", "reporting_reads.sql")];
    let violations = check_sql_prefixes(&files, &prefix_map());
    assert_eq!(violations.len(), 1, "{violations:#?}");
    assert!(violations[0].to_string().contains("`sales_orders`"));
}

#[test]
fn migration_names_map_to_owner_crates() {
    assert_eq!(
        migration_owner("20261220120000_sales_create_orders.sql"),
        Some("domain-sales")
    );
    assert_eq!(migration_owner("20261220120000_unknown_thing.sql"), None);
    assert_eq!(migration_owner("bukan-migrasi.sql"), None);
}

#[test]
fn string_literals_finds_normal_and_raw_strings() {
    let source = "let a = \"SELECT 1\"; // \"komentar\"\nlet b = r#\"UPDATE x SET a = \"b\"\"#;";
    assert_eq!(
        string_literals(source),
        vec!["SELECT 1", "UPDATE x SET a = \"b\""]
    );
}

#[test]
fn sql_edge_cases_are_not_flagged_as_tables() {
    let sql = "WITH recent AS (SELECT id FROM sales_orders) SELECT * FROM recent \
               WHERE a IS DISTINCT FROM b FOR UPDATE; \
               INSERT INTO sales_orders (id) VALUES (1) ON CONFLICT (id) DO UPDATE SET id = 2; \
               CREATE TABLE sales_items (o uuid REFERENCES sales_orders ON UPDATE CASCADE); \
               CREATE TRIGGER t BEFORE INSERT OR UPDATE OF parent_id ON sales_items \
               FOR EACH ROW EXECUTE FUNCTION f();";
    let tables: Vec<String> = extract_tables(sql)
        .into_iter()
        .map(|(table, _)| table)
        .collect();
    assert!(
        tables.iter().all(|table| table.starts_with("sales_")),
        "{tables:?}"
    );
    assert!(tables.contains(&"sales_items".to_owned()));
}

// ---------------------------------------------------------------------------------------------
// Uji berbasis properti (P1 dan P2)
// ---------------------------------------------------------------------------------------------

mod properties {
    use super::{
        ALL_CRATES, BTreeSet, Graph, PrefixRule, SqlFile, allowed_graph, check_dependency_graph,
        check_sql_prefixes,
    };
    use proptest::prelude::*;
    use std::collections::BTreeMap;

    fn graph_strategy() -> impl Strategy<Value = Graph> {
        let names: Vec<&'static str> = ALL_CRATES.to_vec();
        let edges = proptest::collection::btree_set((0..names.len(), 0..names.len()), 0..40);
        edges.prop_map(move |pairs| {
            let mut graph: Graph = names
                .iter()
                .map(|name| ((*name).to_owned(), BTreeSet::new()))
                .collect();
            for (from, to) in pairs {
                if from != to {
                    graph
                        .get_mut(names[from])
                        .unwrap()
                        .insert(names[to].to_owned());
                }
            }
            graph
        })
    }

    proptest! {
        /// P1: kosong jika dan hanya jika setiap sisi graf ada di daftar izin.
        #[test]
        fn p1_graph_clean_iff_every_edge_allowed(graph in graph_strategy()) {
            let allowed = allowed_graph();
            let every_edge_allowed = graph.iter().all(|(from, deps)| {
                deps.iter().all(|to| allowed.get(from).is_some_and(|set| set.contains(to)))
            });
            let violations = check_dependency_graph(&graph, &allowed);
            prop_assert_eq!(violations.is_empty(), every_edge_allowed);
            let bad_edges = graph
                .iter()
                .flat_map(|(from, deps)| deps.iter().map(move |to| (from, to)))
                .filter(|(from, to)| !allowed.get(*from).is_some_and(|set| set.contains(*to)))
                .count();
            prop_assert_eq!(violations.len(), bad_edges);
        }

        /// P1 (sisi sah): menyalin daftar izin apa adanya tidak menghasilkan pelanggaran.
        #[test]
        fn p1_allowed_graph_itself_is_clean(_unused in 0..1_u8) {
            let allowed = allowed_graph();
            prop_assert!(check_dependency_graph(&allowed, &allowed).is_empty());
        }

        /// P2: tabel berawalan benar tidak melanggar; tabel tanpa awalan tepat satu pelanggaran.
        #[test]
        fn p2_prefix_violation_count_matches(
            good in proptest::collection::vec("[a-z]{1,8}", 0..5),
            bad in proptest::collection::vec("[a-z]{1,8}", 0..5),
        ) {
            let map = BTreeMap::from([(
                "domain-sales".to_owned(),
                PrefixRule { prefixes: vec!["sales_"], read_any: false },
            )]);
            let mut statements: Vec<String> =
                good.iter().map(|name| format!("SELECT * FROM sales_{name}")).collect();
            // Awalan `x` dijamin bukan `sales_`, jadi setiap tabel ini melanggar.
            statements.extend(bad.iter().map(|name| format!("SELECT * FROM x{name}")));
            let file = SqlFile {
                krate: "domain-sales".to_owned(),
                path: "prop.rs".to_owned(),
                statements,
            };
            prop_assert_eq!(check_sql_prefixes(&[file], &map).len(), bad.len());
        }
    }
}
