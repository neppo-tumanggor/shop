//! Repositori `SQLx` untuk tabel `admin_*` (SPEC-006 Requirement 12.1).
//!
//! Semua fungsi menerima `&mut PgConnection` milik pemanggil (biasanya transaksi use case), tidak
//! pernah membuka koneksi sendiri. Waktu selalu dari parameter (Clock), bukan `now()` database.

use shared_kernel::{AdminUserId, Timestamp};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::domain::admin_user::{AdminUser, TotpState};
use crate::domain::password::PasswordHash;
use crate::domain::role::Role;
use crate::domain::throttle::ThrottleRow;
use crate::error::AccessError;

/// SQLSTATE pelanggaran kunci unik.
const UNIQUE_VIOLATION: &str = "23505";

/// Baris akun lengkap, termasuk bagian rahasia yang tidak boleh keluar dari crate ini.
#[derive(Debug, Clone)]
pub struct UserRecord {
    /// Akun untuk domain.
    pub user: AdminUser,
    /// Hash kata sandi.
    pub password_hash: PasswordHash,
    /// Rahasia TOTP terenkripsi.
    pub totp_secret_sealed: Option<Vec<u8>>,
    /// Langkah TOTP terakhir yang diterima.
    pub totp_last_step: Option<i64>,
}

/// Akun baru.
#[derive(Debug)]
pub struct NewUser<'a> {
    /// Id akun.
    pub id: AdminUserId,
    /// Email (sudah dinormalkan).
    pub email: &'a str,
    /// Nama.
    pub name: &'a str,
    /// Peran.
    pub role: Role,
    /// Hash kata sandi awal.
    pub password_hash: &'a PasswordHash,
    /// Waktu pembuatan.
    pub now: Timestamp,
}

/// Session baru.
#[derive(Debug)]
pub struct NewSession<'a> {
    /// Id Session.
    pub id: Uuid,
    /// Pemilik.
    pub user: AdminUserId,
    /// Hash token cookie.
    pub token_hash: [u8; 32],
    /// Hash `CSRF_Token`.
    pub csrf_hash: [u8; 32],
    /// IP tersamar.
    pub ip_masked: &'a str,
    /// Agen pengguna (≤ 200 karakter).
    pub user_agent: &'a str,
    /// Waktu pembuatan.
    pub now: Timestamp,
    /// Batas mutlak.
    pub expires_at: Timestamp,
}

/// Session beserta akunnya (satu kueri gabungan pada setiap permintaan terautentikasi).
#[derive(Debug, Clone)]
pub struct SessionRecord {
    /// Id Session.
    pub id: Uuid,
    /// Hash `CSRF_Token` tersimpan.
    pub csrf_hash: Vec<u8>,
    /// Waktu Session dibuat.
    pub created_at: Timestamp,
    /// Waktu aktif terakhir.
    pub last_seen_at: Timestamp,
    /// Akun pemilik.
    pub user: AdminUser,
}

/// Challenge.
#[derive(Debug, Clone)]
pub struct ChallengeRecord {
    /// Id Challenge.
    pub id: Uuid,
    /// Akun yang lolos langkah pertama.
    pub user: AdminUserId,
    /// Jumlah percobaan kode sejauh ini.
    pub attempts: i16,
    /// Batas waktu.
    pub expires_at: Timestamp,
}

fn role_of(text: &str) -> Result<Role, AccessError> {
    Role::parse(text).ok_or(AccessError::Internal("role_tidak_dikenal"))
}

fn totp_of(text: &str) -> Result<TotpState, AccessError> {
    TotpState::parse(text).ok_or(AccessError::Internal("status_totp_tidak_dikenal"))
}

// ------------------------------------------------------------------------------------------
// Pengguna
// ------------------------------------------------------------------------------------------

macro_rules! user_record {
    ($row:expr) => {{
        let row = $row;
        UserRecord {
            user: AdminUser::from_parts(
                AdminUserId::from_uuid(row.id),
                row.email,
                row.name,
                role_of(&row.role)?,
                row.active,
                row.must_change_password,
                totp_of(&row.totp_state)?,
                row.created_at,
            ),
            password_hash: PasswordHash::from_phc(row.password_hash),
            totp_secret_sealed: row.totp_secret_sealed,
            totp_last_step: row.totp_last_step,
        }
    }};
}

/// Mencari akun menurut email yang sudah dinormalkan.
///
/// # Errors
///
/// Kesalahan database atau data tak terbaca.
pub async fn find_user_by_email(
    conn: &mut PgConnection,
    email: &str,
) -> Result<Option<UserRecord>, AccessError> {
    let row = sqlx::query!(
        "SELECT id, email, name, role, active, password_hash, must_change_password,
                totp_secret_sealed, totp_state, totp_last_step, created_at
           FROM admin_users WHERE email = $1",
        email
    )
    .fetch_optional(&mut *conn)
    .await?;
    row.map(|row| Ok(user_record!(row))).transpose()
}

/// Mencari akun menurut id; dengan `lock` baris dikunci (`FOR UPDATE`) sampai transaksi selesai.
///
/// # Errors
///
/// Kesalahan database atau data tak terbaca.
pub async fn find_user_by_id(
    conn: &mut PgConnection,
    id: AdminUserId,
    lock: bool,
) -> Result<Option<UserRecord>, AccessError> {
    if lock {
        let row = sqlx::query!(
            "SELECT id, email, name, role, active, password_hash, must_change_password,
                    totp_secret_sealed, totp_state, totp_last_step, created_at
               FROM admin_users WHERE id = $1 FOR UPDATE",
            id.as_uuid()
        )
        .fetch_optional(&mut *conn)
        .await?;
        row.map(|row| Ok(user_record!(row))).transpose()
    } else {
        let row = sqlx::query!(
            "SELECT id, email, name, role, active, password_hash, must_change_password,
                    totp_secret_sealed, totp_state, totp_last_step, created_at
               FROM admin_users WHERE id = $1",
            id.as_uuid()
        )
        .fetch_optional(&mut *conn)
        .await?;
        row.map(|row| Ok(user_record!(row))).transpose()
    }
}

/// Menyisipkan akun baru.
///
/// # Errors
///
/// [`AccessError::EmailTaken`] bila email sudah ada; kesalahan database lain.
pub async fn insert_user(conn: &mut PgConnection, new: &NewUser<'_>) -> Result<(), AccessError> {
    let result = sqlx::query!(
        "INSERT INTO admin_users
            (id, email, name, role, active, password_hash, must_change_password,
             totp_state, created_at, updated_at)
         VALUES ($1, $2, $3, $4, true, $5, true, 'none', $6, $6)",
        new.id.as_uuid(),
        new.email,
        new.name,
        new.role.as_str(),
        new.password_hash.as_phc(),
        new.now,
    )
    .execute(&mut *conn)
    .await;
    match result {
        Ok(_) => Ok(()),
        Err(error)
            if error
                .as_database_error()
                .and_then(sqlx::error::DatabaseError::code)
                .is_some_and(|code| code == UNIQUE_VIOLATION) =>
        {
            Err(AccessError::EmailTaken)
        }
        Err(error) => Err(error.into()),
    }
}

/// Mengunci semua Pemilik aktif (urut id, `sad.md` 8.2) dan mengembalikan jumlahnya.
///
/// # Errors
///
/// Kesalahan database.
pub async fn lock_active_owners(conn: &mut PgConnection) -> Result<usize, AccessError> {
    let rows = sqlx::query!(
        "SELECT id FROM admin_users WHERE role = 'owner' AND active ORDER BY id FOR UPDATE"
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows.len())
}

/// Jumlah Pemilik aktif tanpa mengunci (untuk `create-owner`).
///
/// # Errors
///
/// Kesalahan database.
pub async fn count_active_owners(conn: &mut PgConnection) -> Result<i64, AccessError> {
    let row = sqlx::query!(
        "SELECT count(*) AS \"count!\" FROM admin_users WHERE role = 'owner' AND active"
    )
    .fetch_one(&mut *conn)
    .await?;
    Ok(row.count)
}

/// Mengambil kunci penasihat selama transaksi agar dua pembuatan Pemilik tidak balapan.
///
/// # Errors
///
/// Kesalahan database.
pub async fn lock_owner_creation(conn: &mut PgConnection) -> Result<(), AccessError> {
    sqlx::query!(
        "SELECT pg_advisory_xact_lock(hashtext('admin_create_owner'))::text AS \"locked!\""
    )
    .fetch_one(&mut *conn)
    .await?;
    Ok(())
}

/// Mengubah nama, peran, dan status aktif.
///
/// # Errors
///
/// Kesalahan database.
pub async fn update_profile(
    conn: &mut PgConnection,
    id: AdminUserId,
    name: &str,
    role: Role,
    active: bool,
    now: Timestamp,
) -> Result<(), AccessError> {
    sqlx::query!(
        "UPDATE admin_users SET name = $2, role = $3, active = $4, updated_at = $5 WHERE id = $1",
        id.as_uuid(),
        name,
        role.as_str(),
        active,
        now,
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Mengganti hash kata sandi dan penanda wajib ganti.
///
/// # Errors
///
/// Kesalahan database.
pub async fn set_password(
    conn: &mut PgConnection,
    id: AdminUserId,
    hash: &PasswordHash,
    must_change: bool,
    now: Timestamp,
) -> Result<(), AccessError> {
    sqlx::query!(
        "UPDATE admin_users SET password_hash = $2, must_change_password = $3, updated_at = $4
          WHERE id = $1",
        id.as_uuid(),
        hash.as_phc(),
        must_change,
        now,
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Menyimpan rahasia TOTP terenkripsi dengan status "menunggu konfirmasi".
///
/// # Errors
///
/// Kesalahan database.
pub async fn set_totp_pending(
    conn: &mut PgConnection,
    id: AdminUserId,
    sealed: &[u8],
    now: Timestamp,
) -> Result<(), AccessError> {
    sqlx::query!(
        "UPDATE admin_users
            SET totp_secret_sealed = $2, totp_state = 'pending', totp_last_step = NULL, updated_at = $3
          WHERE id = $1",
        id.as_uuid(),
        sealed,
        now,
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Menandai 2FA aktif.
///
/// # Errors
///
/// Kesalahan database.
pub async fn activate_totp(
    conn: &mut PgConnection,
    id: AdminUserId,
    now: Timestamp,
) -> Result<(), AccessError> {
    sqlx::query!(
        "UPDATE admin_users SET totp_state = 'active', updated_at = $2 WHERE id = $1",
        id.as_uuid(),
        now,
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Menghapus rahasia TOTP (reset): status kembali "belum mendaftar".
///
/// # Errors
///
/// Kesalahan database.
pub async fn clear_totp(
    conn: &mut PgConnection,
    id: AdminUserId,
    now: Timestamp,
) -> Result<(), AccessError> {
    sqlx::query!(
        "UPDATE admin_users
            SET totp_secret_sealed = NULL, totp_state = 'none', totp_last_step = NULL, updated_at = $2
          WHERE id = $1",
        id.as_uuid(),
        now,
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Memajukan `totp_last_step` secara atomik; `false` bila langkah itu (atau yang lebih baru)
/// sudah dipakai, sehingga dua permintaan serentak dengan kode sama tidak keduanya lolos.
///
/// # Errors
///
/// Kesalahan database.
pub async fn advance_totp_step(
    conn: &mut PgConnection,
    id: AdminUserId,
    step: i64,
) -> Result<bool, AccessError> {
    let result = sqlx::query!(
        "UPDATE admin_users SET totp_last_step = $2
          WHERE id = $1 AND (totp_last_step IS NULL OR totp_last_step < $2)",
        id.as_uuid(),
        step,
    )
    .execute(&mut *conn)
    .await?;
    Ok(result.rows_affected() == 1)
}

/// Satu halaman akun urut id (UUID v7, jadi urut waktu pembuatan): `limit + 1` baris dibaca
/// supaya pemanggil tahu apakah ada halaman berikutnya.
///
/// # Errors
///
/// Kesalahan database atau data tak terbaca.
pub async fn list_users(
    conn: &mut PgConnection,
    after: Option<Uuid>,
    limit: i64,
) -> Result<Vec<AdminUser>, AccessError> {
    let rows = sqlx::query!(
        "SELECT id, email, name, role, active, must_change_password, totp_state, created_at
           FROM admin_users
          WHERE ($1::uuid IS NULL OR id > $1)
          ORDER BY id
          LIMIT $2",
        after,
        limit,
    )
    .fetch_all(&mut *conn)
    .await?;
    rows.into_iter()
        .map(|row| {
            Ok(AdminUser::from_parts(
                AdminUserId::from_uuid(row.id),
                row.email,
                row.name,
                role_of(&row.role)?,
                row.active,
                row.must_change_password,
                totp_of(&row.totp_state)?,
                row.created_at,
            ))
        })
        .collect()
}

// ------------------------------------------------------------------------------------------
// Session
// ------------------------------------------------------------------------------------------

/// Menyisipkan Session.
///
/// # Errors
///
/// Kesalahan database.
pub async fn insert_session(
    conn: &mut PgConnection,
    new: &NewSession<'_>,
) -> Result<(), AccessError> {
    sqlx::query!(
        "INSERT INTO admin_sessions
            (id, admin_user_id, token_hash, csrf_token_hash, ip_masked, user_agent,
             last_seen_at, expires_at, created_at, updated_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $7, $7)",
        new.id,
        new.user.as_uuid(),
        &new.token_hash[..],
        &new.csrf_hash[..],
        new.ip_masked,
        new.user_agent,
        new.now,
        new.expires_at,
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Mencabut Session terlama (menurut `last_seen_at`) bila akun punya lebih dari `keep`.
///
/// # Errors
///
/// Kesalahan database.
pub async fn trim_sessions(
    conn: &mut PgConnection,
    user: AdminUserId,
    keep: i64,
) -> Result<u64, AccessError> {
    let result = sqlx::query!(
        "DELETE FROM admin_sessions
          WHERE id IN (SELECT id FROM admin_sessions
                        WHERE admin_user_id = $1
                        ORDER BY last_seen_at DESC, created_at DESC, id DESC
                        OFFSET $2)",
        user.as_uuid(),
        keep,
    )
    .execute(&mut *conn)
    .await?;
    Ok(result.rows_affected())
}

/// Mencari Session menurut hash token beserta akunnya.
///
/// # Errors
///
/// Kesalahan database atau data tak terbaca.
pub async fn find_session(
    conn: &mut PgConnection,
    token_hash: &[u8; 32],
) -> Result<Option<SessionRecord>, AccessError> {
    let row = sqlx::query!(
        "SELECT s.id AS session_id, s.csrf_token_hash, s.created_at AS session_created_at,
                s.last_seen_at,
                u.id, u.email, u.name, u.role, u.active, u.must_change_password,
                u.totp_state, u.created_at
           FROM admin_sessions s
           JOIN admin_users u ON u.id = s.admin_user_id
          WHERE s.token_hash = $1",
        &token_hash[..],
    )
    .fetch_optional(&mut *conn)
    .await?;
    row.map(|row| {
        Ok(SessionRecord {
            id: row.session_id,
            csrf_hash: row.csrf_token_hash,
            created_at: row.session_created_at,
            last_seen_at: row.last_seen_at,
            user: AdminUser::from_parts(
                AdminUserId::from_uuid(row.id),
                row.email,
                row.name,
                role_of(&row.role)?,
                row.active,
                row.must_change_password,
                totp_of(&row.totp_state)?,
                row.created_at,
            ),
        })
    })
    .transpose()
}

/// Memperbarui waktu aktif terakhir.
///
/// # Errors
///
/// Kesalahan database.
pub async fn touch_session(
    conn: &mut PgConnection,
    id: Uuid,
    now: Timestamp,
) -> Result<(), AccessError> {
    sqlx::query!(
        "UPDATE admin_sessions SET last_seen_at = $2, updated_at = $2 WHERE id = $1",
        id,
        now,
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Mengganti hash `CSRF_Token` (pemutaran token); `false` bila Session sudah tidak ada.
///
/// # Errors
///
/// Kesalahan database.
pub async fn rotate_csrf(
    conn: &mut PgConnection,
    id: Uuid,
    csrf_hash: &[u8; 32],
    now: Timestamp,
) -> Result<bool, AccessError> {
    let result = sqlx::query!(
        "UPDATE admin_sessions SET csrf_token_hash = $2, updated_at = $3 WHERE id = $1",
        id,
        &csrf_hash[..],
        now,
    )
    .execute(&mut *conn)
    .await?;
    Ok(result.rows_affected() == 1)
}

/// Menghapus satu Session; `true` bila ada yang terhapus.
///
/// # Errors
///
/// Kesalahan database.
pub async fn delete_session(conn: &mut PgConnection, id: Uuid) -> Result<bool, AccessError> {
    let result = sqlx::query!("DELETE FROM admin_sessions WHERE id = $1", id)
        .execute(&mut *conn)
        .await?;
    Ok(result.rows_affected() == 1)
}

/// Mencabut semua Session sebuah akun, kecuali `except` bila diberikan.
///
/// # Errors
///
/// Kesalahan database.
pub async fn delete_user_sessions(
    conn: &mut PgConnection,
    user: AdminUserId,
    except: Option<Uuid>,
) -> Result<u64, AccessError> {
    let result = sqlx::query!(
        "DELETE FROM admin_sessions
          WHERE admin_user_id = $1 AND ($2::uuid IS NULL OR id <> $2)",
        user.as_uuid(),
        except,
    )
    .execute(&mut *conn)
    .await?;
    Ok(result.rows_affected())
}

// ------------------------------------------------------------------------------------------
// Challenge
// ------------------------------------------------------------------------------------------

/// Menyisipkan Challenge.
///
/// # Errors
///
/// Kesalahan database.
pub async fn insert_challenge(
    conn: &mut PgConnection,
    id: Uuid,
    user: AdminUserId,
    token_hash: &[u8; 32],
    now: Timestamp,
    expires_at: Timestamp,
) -> Result<(), AccessError> {
    sqlx::query!(
        "INSERT INTO admin_challenges
            (id, admin_user_id, token_hash, attempts, expires_at, created_at, updated_at)
         VALUES ($1, $2, $3, 0, $4, $5, $5)",
        id,
        user.as_uuid(),
        &token_hash[..],
        expires_at,
        now,
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Mencari Challenge menurut hash token dan mengunci barisnya.
///
/// # Errors
///
/// Kesalahan database.
pub async fn find_challenge_for_update(
    conn: &mut PgConnection,
    token_hash: &[u8; 32],
) -> Result<Option<ChallengeRecord>, AccessError> {
    let row = sqlx::query!(
        "SELECT id, admin_user_id, attempts, expires_at
           FROM admin_challenges WHERE token_hash = $1 FOR UPDATE",
        &token_hash[..],
    )
    .fetch_optional(&mut *conn)
    .await?;
    Ok(row.map(|row| ChallengeRecord {
        id: row.id,
        user: AdminUserId::from_uuid(row.admin_user_id),
        attempts: row.attempts,
        expires_at: row.expires_at,
    }))
}

/// Menambah hitungan percobaan Challenge (tidak melewati batas CHECK).
///
/// # Errors
///
/// Kesalahan database.
pub async fn bump_challenge_attempts(
    conn: &mut PgConnection,
    id: Uuid,
    now: Timestamp,
) -> Result<(), AccessError> {
    sqlx::query!(
        "UPDATE admin_challenges SET attempts = LEAST(attempts + 1, 5), updated_at = $2
          WHERE id = $1",
        id,
        now,
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Menghapus Challenge.
///
/// # Errors
///
/// Kesalahan database.
pub async fn delete_challenge(conn: &mut PgConnection, id: Uuid) -> Result<(), AccessError> {
    sqlx::query!("DELETE FROM admin_challenges WHERE id = $1", id)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

/// Menghapus semua Challenge sebuah akun.
///
/// # Errors
///
/// Kesalahan database.
pub async fn delete_user_challenges(
    conn: &mut PgConnection,
    user: AdminUserId,
) -> Result<(), AccessError> {
    sqlx::query!(
        "DELETE FROM admin_challenges WHERE admin_user_id = $1",
        user.as_uuid()
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

// ------------------------------------------------------------------------------------------
// Throttle
// ------------------------------------------------------------------------------------------

/// Memastikan baris Throttle ada, mengunci, dan membacanya: `INSERT … ON CONFLICT DO NOTHING`
/// lalu `SELECT … FOR UPDATE`, sehingga pembaruan serentak pada kunci yang sama berurutan.
///
/// # Errors
///
/// Kesalahan database atau hitungan di luar rentang.
pub async fn lock_throttle(
    conn: &mut PgConnection,
    key: &[u8; 33],
    now: Timestamp,
) -> Result<ThrottleRow, AccessError> {
    sqlx::query!(
        "INSERT INTO admin_login_throttle (key_hash, failures, window_start, locked_until, updated_at)
         VALUES ($1, 0, $2, NULL, $2)
         ON CONFLICT (key_hash) DO NOTHING",
        &key[..],
        now,
    )
    .execute(&mut *conn)
    .await?;
    let row = sqlx::query!(
        "SELECT failures, window_start, locked_until
           FROM admin_login_throttle WHERE key_hash = $1 FOR UPDATE",
        &key[..],
    )
    .fetch_one(&mut *conn)
    .await?;
    Ok(ThrottleRow {
        failures: u32::try_from(row.failures).map_err(|_| AccessError::Internal("throttle"))?,
        window_start: row.window_start,
        locked_until: row.locked_until,
    })
}

/// Membaca baris Throttle tanpa membuat atau mengunci; `None` bila belum pernah gagal.
///
/// # Errors
///
/// Kesalahan database atau hitungan di luar rentang.
pub async fn read_throttle(
    conn: &mut PgConnection,
    key: &[u8; 33],
) -> Result<Option<ThrottleRow>, AccessError> {
    let row = sqlx::query!(
        "SELECT failures, window_start, locked_until FROM admin_login_throttle WHERE key_hash = $1",
        &key[..],
    )
    .fetch_optional(&mut *conn)
    .await?;
    row.map(|row| {
        Ok(ThrottleRow {
            failures: u32::try_from(row.failures).map_err(|_| AccessError::Internal("throttle"))?,
            window_start: row.window_start,
            locked_until: row.locked_until,
        })
    })
    .transpose()
}

/// Menyimpan baris Throttle yang sudah dihitung domain.
///
/// # Errors
///
/// Kesalahan database.
pub async fn save_throttle(
    conn: &mut PgConnection,
    key: &[u8; 33],
    row: &ThrottleRow,
    now: Timestamp,
) -> Result<(), AccessError> {
    sqlx::query!(
        "UPDATE admin_login_throttle
            SET failures = $2, window_start = $3, locked_until = $4, updated_at = $5
          WHERE key_hash = $1",
        &key[..],
        i32::try_from(row.failures).unwrap_or(i32::MAX),
        row.window_start,
        row.locked_until,
        now,
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

// ------------------------------------------------------------------------------------------
// Pembersihan
// ------------------------------------------------------------------------------------------

/// Hasil satu putaran pembersihan.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PurgeCounts {
    /// Session terhapus.
    pub sessions: u64,
    /// Challenge terhapus.
    pub challenges: u64,
    /// Baris Throttle terhapus.
    pub throttle: u64,
}

/// Menghapus paling banyak `batch` Session yang kedaluwarsa (mutlak atau tidak aktif lewat
/// `idle_cutoff`).
///
/// # Errors
///
/// Kesalahan database.
pub async fn purge_sessions(
    conn: &mut PgConnection,
    now: Timestamp,
    idle_cutoff: Timestamp,
    batch: i64,
) -> Result<u64, AccessError> {
    let result = sqlx::query!(
        "DELETE FROM admin_sessions
          WHERE id IN (SELECT id FROM admin_sessions
                        WHERE expires_at <= $1 OR last_seen_at <= $2
                        LIMIT $3)",
        now,
        idle_cutoff,
        batch,
    )
    .execute(&mut *conn)
    .await?;
    Ok(result.rows_affected())
}

/// Menghapus paling banyak `batch` Challenge yang kedaluwarsa.
///
/// # Errors
///
/// Kesalahan database.
pub async fn purge_challenges(
    conn: &mut PgConnection,
    now: Timestamp,
    batch: i64,
) -> Result<u64, AccessError> {
    let result = sqlx::query!(
        "DELETE FROM admin_challenges
          WHERE id IN (SELECT id FROM admin_challenges WHERE expires_at <= $1 LIMIT $2)",
        now,
        batch,
    )
    .execute(&mut *conn)
    .await?;
    Ok(result.rows_affected())
}

/// Menghapus paling banyak `batch` baris Throttle yang tidak diperbarui sejak `stale_before` dan
/// tidak sedang terkunci pada `now`.
///
/// # Errors
///
/// Kesalahan database.
pub async fn purge_throttle(
    conn: &mut PgConnection,
    now: Timestamp,
    stale_before: Timestamp,
    batch: i64,
) -> Result<u64, AccessError> {
    let result = sqlx::query!(
        "DELETE FROM admin_login_throttle
          WHERE key_hash IN (SELECT key_hash FROM admin_login_throttle
                              WHERE updated_at < $2 AND (locked_until IS NULL OR locked_until <= $1)
                              LIMIT $3)",
        now,
        stale_before,
        batch,
    )
    .execute(&mut *conn)
    .await?;
    Ok(result.rows_affected())
}
