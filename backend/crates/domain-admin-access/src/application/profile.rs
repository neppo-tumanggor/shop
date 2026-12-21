//! Mengganti kata sandi sendiri (SPEC-006 Requirement 10).

use super::{AdminAccess, AuthContext, retry_after};
use crate::domain::events::{AdminEvent, PasswordChangeBy};
use crate::domain::password::{PasswordError, PasswordPolicy, PasswordRule, normalize_password};
use crate::domain::throttle::{ThrottleState, account_key, check};
use crate::error::AccessError;
use crate::infrastructure::password_hasher::Verification;
use crate::infrastructure::repo;

impl AdminAccess {
    /// Mengganti kata sandi sendiri: memverifikasi yang lama, memeriksa kebijakan, menyimpan hash
    /// baru, mengosongkan `must_change_password`, dan mencabut Session lain milik akun itu
    /// (Requirement 10.1, 5.9).
    ///
    /// Kata sandi lama yang salah dihitung sebagai kegagalan di Throttle akun (Requirement
    /// 10.3). Kata sandi baru yang sama dengan yang lama ditolak (Requirement 10.4).
    ///
    /// # Errors
    ///
    /// - [`AccessError::TooManyAttempts`] bila akun terkunci;
    /// - [`AccessError::InvalidCredentials`] bila kata sandi lama salah;
    /// - [`AccessError::PasswordWeak`] bila kata sandi baru melanggar aturan;
    /// - [`AccessError::Overloaded`] bila antrean hash penuh;
    /// - kesalahan database atau penulisan event.
    pub async fn change_password(
        &self,
        ctx: &AuthContext,
        current: &str,
        new: &str,
    ) -> Result<(), AccessError> {
        let now = self.now();
        let user = ctx.principal.id;
        let key = account_key(&ctx.principal.email);
        let record = {
            let mut conn = self.pool.acquire().await?;
            let locked = repo::read_throttle(&mut conn, &key)
                .await?
                .map(|row| check(&row, now));
            if let Some(ThrottleState::Locked { until }) = locked {
                return Err(AccessError::TooManyAttempts {
                    retry_after_secs: retry_after(until, now),
                });
            }
            repo::find_user_by_id(&mut conn, user, false)
                .await?
                .filter(|r| r.user.is_active())
                .ok_or(AccessError::Unauthenticated)?
        };

        if self.hasher.verify(current, &record.password_hash).await? == Verification::Mismatch {
            let mut tx = self.pool.begin().await?;
            self.record_failure(&mut tx, &ctx.principal.email, now)
                .await?;
            tx.commit().await?;
            return Err(AccessError::InvalidCredentials);
        }

        let mut rules = PasswordPolicy::check(new, &ctx.principal.email, &ctx.principal.name)
            .err()
            .map_or_else(Vec::new, |error: PasswordError| error.rules);
        if normalize_password(new) == normalize_password(current) {
            rules.push(PasswordRule::SameAsCurrent);
        }
        if !rules.is_empty() {
            return Err(AccessError::PasswordWeak(rules));
        }

        let hash = self.hasher.hash(new).await?;
        let mut tx = self.pool.begin().await?;
        repo::set_password(&mut tx, user, &hash, false, now).await?;
        repo::delete_user_sessions(&mut tx, user, Some(ctx.session_id)).await?;
        let event = AdminEvent::KataSandiDiubah {
            actor: user,
            admin: user,
            by: PasswordChangeBy::SelfService,
        };
        self.emit(&mut tx, &event).await?;
        tx.commit().await?;
        Ok(())
    }
}
