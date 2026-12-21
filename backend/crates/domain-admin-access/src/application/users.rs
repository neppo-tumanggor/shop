//! Manajemen pengguna admin dan pembuatan Pemilik pertama (SPEC-006 Requirement 9, 12.4).

use shared_kernel::{AdminUserId, Cursor, Page, PageRequest};
use sqlx::PgConnection;

use super::AdminAccess;
use crate::domain::admin_user::{
    AdminUser, Change, validate_change, validate_email, validate_name,
};
use crate::domain::events::{AdminEvent, ChangeSummary, TotpAction, mask_email};
use crate::domain::password::PasswordPolicy;
use crate::domain::role::Role;
use crate::error::AccessError;
use crate::infrastructure::repo::{self, NewUser};

/// Satu halaman daftar akun.
pub type UserPage = Page<AdminUser>;

/// Masukan untuk membuat akun.
#[derive(Clone)]
pub struct CreateUser {
    /// Email (dinormalkan saat dibuat).
    pub email: String,
    /// Nama tampilan.
    pub name: String,
    /// Peran awal.
    pub role: Role,
    /// Kata sandi awal; akun wajib menggantinya saat masuk pertama.
    pub password: String,
}

impl std::fmt::Debug for CreateUser {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CreateUser")
            .field("role", &self.role)
            .field("password", &"***")
            .finish_non_exhaustive()
    }
}

impl AdminAccess {
    /// Daftar akun berpaginasi kursor, urut id (≈ waktu dibuat). Tidak memuat hash kata sandi
    /// atau rahasia TOTP (Requirement 9.8).
    ///
    /// # Errors
    ///
    /// Kesalahan database.
    pub async fn list_users(&self, request: &PageRequest) -> Result<UserPage, AccessError> {
        let limit = usize::from(request.limit());
        let after = request.after().map(Cursor::id);
        let mut conn = self.pool.acquire().await?;
        let mut items = repo::list_users(&mut conn, after, i64::from(request.limit()) + 1).await?;
        let has_more = items.len() > limit;
        items.truncate(limit);
        let next_cursor = has_more
            .then(|| items.last())
            .flatten()
            .map(|last| Cursor::new("", last.id().as_uuid()).encode());
        Ok(Page { items, next_cursor })
    }

    /// Membuat akun aktif dengan `must_change_password` benar dan 2FA belum terdaftar
    /// (Requirement 9.2).
    ///
    /// # Errors
    ///
    /// - [`AccessError::Invalid`] untuk email atau nama tidak sah;
    /// - [`AccessError::PasswordWeak`] bila kata sandi awal melanggar aturan;
    /// - [`AccessError::EmailTaken`] bila email sudah dipakai (tanpa membedakan huruf);
    /// - [`AccessError::Overloaded`] bila antrean hash penuh; kesalahan database atau event.
    pub async fn create_user(
        &self,
        actor: AdminUserId,
        input: CreateUser,
    ) -> Result<AdminUser, AccessError> {
        self.create_account(Some(actor), input, None).await
    }

    /// Membuat Pemilik pertama untuk `app-cli create-owner` (Requirement 12.4). Menolak bila
    /// sudah ada Pemilik aktif kecuali `force`. Peran di `input` diabaikan: selalu `Owner`.
    ///
    /// # Errors
    ///
    /// [`AccessError::OwnerExists`] bila ada Pemilik aktif dan `force` salah; selain itu sama
    /// dengan [`AdminAccess::create_user`].
    pub async fn create_owner(
        &self,
        input: CreateUser,
        force: bool,
    ) -> Result<AdminUser, AccessError> {
        self.create_account(
            None,
            CreateUser {
                role: Role::Owner,
                ..input
            },
            Some(force),
        )
        .await
    }

    async fn create_account(
        &self,
        actor: Option<AdminUserId>,
        input: CreateUser,
        owner_guard: Option<bool>,
    ) -> Result<AdminUser, AccessError> {
        let email = validate_email(&input.email)?;
        let name = validate_name(&input.name)?;
        PasswordPolicy::check(&input.password, &email, &name)
            .map_err(|error| AccessError::PasswordWeak(error.rules))?;
        let hash = self.hasher.hash(&input.password).await?;
        let now = self.now();
        let id = AdminUserId::new();

        let mut tx = self.pool.begin().await?;
        if let Some(force) = owner_guard {
            repo::lock_owner_creation(&mut tx).await?;
            if !force && repo::count_active_owners(&mut tx).await? > 0 {
                return Err(AccessError::OwnerExists);
            }
        }
        repo::insert_user(
            &mut tx,
            &NewUser {
                id,
                email: &email,
                name: &name,
                role: input.role,
                password_hash: &hash,
                now,
            },
        )
        .await?;
        let event = AdminEvent::Dibuat {
            actor,
            admin: id,
            email_masked: mask_email(&email),
            role: input.role,
        };
        self.emit(&mut tx, &event).await?;
        let created = repo::find_user_by_id(&mut tx, id, false)
            .await?
            .ok_or(AccessError::Internal("akun_hilang"))?;
        tx.commit().await?;
        Ok(created.user)
    }

    /// Mengubah nama, peran, dan/atau status aktif (Requirement 9.4 sampai 9.6, 2.7).
    ///
    /// Baris Pemilik aktif dikunci (urut id) sebelum menghitung, sehingga dua perubahan serentak
    /// tidak sama-sama lolos. Perubahan peran atau penonaktifan mencabut semua Session akun itu
    /// dalam transaksi yang sama.
    ///
    /// # Errors
    ///
    /// - [`AccessError::NotFound`] bila akun tidak ada;
    /// - [`AccessError::SelfChangeForbidden`] bila `actor` mengubah peran/status dirinya;
    /// - [`AccessError::LastOwner`] bila Pemilik aktif terakhir akan hilang;
    /// - [`AccessError::Invalid`] untuk nama tidak sah; kesalahan database atau event.
    pub async fn update_user(
        &self,
        actor: AdminUserId,
        target: AdminUserId,
        change: Change,
    ) -> Result<AdminUser, AccessError> {
        let name = change.name.as_deref().map(validate_name).transpose()?;
        let now = self.now();
        let mut tx = self.pool.begin().await?;
        let owners = repo::lock_active_owners(&mut tx).await?;
        let record = repo::find_user_by_id(&mut tx, target, true)
            .await?
            .ok_or(AccessError::NotFound)?;
        validate_change(owners, &record.user, &change, actor)?;

        let new_name = name.unwrap_or_else(|| record.user.name().to_owned());
        let new_role = change.role.unwrap_or(record.user.role());
        let new_active = change.active.unwrap_or(record.user.is_active());
        let summary = ChangeSummary {
            role: (new_role != record.user.role()).then_some(new_role),
            active: (new_active != record.user.is_active()).then_some(new_active),
            name_changed: new_name != record.user.name(),
        };
        if summary == ChangeSummary::default() {
            tx.commit().await?;
            return Ok(record.user);
        }
        repo::update_profile(&mut tx, target, &new_name, new_role, new_active, now).await?;
        if summary.role.is_some() || summary.active == Some(false) {
            repo::delete_user_sessions(&mut tx, target, None).await?;
            repo::delete_user_challenges(&mut tx, target).await?;
        }
        let event = AdminEvent::Diubah {
            actor,
            admin: target,
            changes: summary,
        };
        self.emit(&mut tx, &event).await?;
        let updated = repo::find_user_by_id(&mut tx, target, false)
            .await?
            .ok_or(AccessError::Internal("akun_hilang"))?;
        tx.commit().await?;
        Ok(updated.user)
    }

    /// Menonaktifkan akun (`DELETE /admin/users/{id}`): baris tidak dihapus (Requirement 9.4).
    ///
    /// # Errors
    ///
    /// Sama dengan [`AdminAccess::update_user`].
    pub async fn deactivate_user(
        &self,
        actor: AdminUserId,
        target: AdminUserId,
    ) -> Result<AdminUser, AccessError> {
        self.update_user(
            actor,
            target,
            Change {
                active: Some(false),
                ..Change::default()
            },
        )
        .await
    }

    /// Mereset 2FA sebuah akun: rahasia dihapus, semua Session dan Challenge-nya dicabut, dan
    /// pendaftaran 2FA diwajibkan pada login berikutnya (Requirement 9.7, 5.9).
    ///
    /// # Errors
    ///
    /// [`AccessError::NotFound`] bila akun tidak ada; kesalahan database atau event.
    pub async fn reset_totp(
        &self,
        actor: AdminUserId,
        target: AdminUserId,
    ) -> Result<(), AccessError> {
        let now = self.now();
        let mut tx = self.pool.begin().await?;
        repo::find_user_by_id(&mut tx, target, true)
            .await?
            .ok_or(AccessError::NotFound)?;
        clear_credentials(&mut tx, target, now).await?;
        let event = AdminEvent::TotpDiubah {
            actor: Some(actor),
            admin: target,
            action: TotpAction::Reset,
        };
        self.emit(&mut tx, &event).await?;
        tx.commit().await?;
        Ok(())
    }
}

async fn clear_credentials(
    conn: &mut PgConnection,
    target: AdminUserId,
    now: shared_kernel::Timestamp,
) -> Result<(), AccessError> {
    repo::clear_totp(conn, target, now).await?;
    repo::delete_user_sessions(conn, target, None).await?;
    repo::delete_user_challenges(conn, target).await
}
