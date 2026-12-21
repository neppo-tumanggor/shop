//! Autentikasi Session, logout, dan `GET /admin/me` (SPEC-006 Requirement 5, 6, 8.6).

use uuid::Uuid;

use super::login::principal_from_user;
use super::{AdminAccess, AuthContext, MeView};
use crate::domain::events::AdminEvent;
use crate::domain::role::permissions_of;
use crate::domain::session::{SecretToken, is_expired, issue_token, should_touch};
use crate::error::AccessError;
use crate::infrastructure::repo;

impl AdminAccess {
    /// Mengubah token cookie menjadi Principal (Requirement 5.7).
    ///
    /// Gagal tertutup: token yang rusak, tidak dikenal, kedaluwarsa (8 jam tidak aktif atau 24
    /// jam sejak dibuat), atau milik akun nonaktif semuanya menjadi `Unauthenticated`. Peran
    /// dibaca dari database pada setiap permintaan sehingga perubahan izin langsung berlaku.
    ///
    /// # Errors
    ///
    /// [`AccessError::Unauthenticated`] atau kesalahan database.
    pub async fn authenticate(&self, cookie_token: &str) -> Result<AuthContext, AccessError> {
        let token = SecretToken::parse(cookie_token).ok_or(AccessError::Unauthenticated)?;
        let now = self.now();
        let mut conn = self.pool.acquire().await?;
        let record = repo::find_session(&mut conn, &token.hash())
            .await?
            .ok_or(AccessError::Unauthenticated)?;
        let cfg = &self.settings.session;
        if is_expired(record.created_at, record.last_seen_at, now, cfg) || !record.user.is_active()
        {
            return Err(AccessError::Unauthenticated);
        }
        Ok(AuthContext {
            principal: principal_from_user(&record.user),
            session_id: record.id,
            csrf_hash: record.csrf_hash,
            should_touch: should_touch(record.last_seen_at, now, cfg),
        })
    }

    /// Memperbarui waktu aktif terakhir sebuah Session (dipanggil bila `should_touch`).
    ///
    /// # Errors
    ///
    /// Kesalahan database.
    pub async fn touch_session(&self, session_id: Uuid) -> Result<(), AccessError> {
        let mut conn = self.pool.acquire().await?;
        repo::touch_session(&mut conn, session_id, self.now()).await
    }

    /// Menghapus Session dan menulis `AdminKeluar` (Requirement 5.5).
    ///
    /// # Errors
    ///
    /// Kesalahan database atau penulisan event.
    pub async fn logout(&self, ctx: &AuthContext) -> Result<(), AccessError> {
        let mut tx = self.pool.begin().await?;
        repo::delete_session(&mut tx, ctx.session_id).await?;
        self.emit(
            &mut tx,
            &AdminEvent::Keluar {
                admin: ctx.principal.id,
            },
        )
        .await?;
        tx.commit().await?;
        Ok(())
    }

    /// Data profil sendiri dengan `CSRF_Token` baru: yang tersimpan hanya hash, jadi token lama
    /// diputar dan diganti (Requirement 8.6, Keputusan terbuka 5).
    ///
    /// # Errors
    ///
    /// [`AccessError::Unauthenticated`] bila Session sudah hilang; kesalahan database.
    pub async fn me(&self, ctx: &AuthContext) -> Result<MeView, AccessError> {
        let csrf = issue_token()?;
        let mut conn = self.pool.acquire().await?;
        if !repo::rotate_csrf(&mut conn, ctx.session_id, &csrf.hash, self.now()).await? {
            return Err(AccessError::Unauthenticated);
        }
        Ok(MeView {
            permissions: permissions_of(ctx.principal.role),
            principal: ctx.principal.clone(),
            csrf_token: csrf.raw,
        })
    }
}
