//! Pendaftaran semua job worker (SPEC-003 Requirement 6.1).
//!
//! Job baru: tulis satu fungsi, lalu tambahkan satu baris di [`register_all`].

use std::time::Duration;

use supervisor::{RestartPolicy, SupervisorError, SupervisorHandle, spawn_supervised};

use crate::scheduler::periodic;

/// Selang detak job contoh.
const HEARTBEAT_EVERY: Duration = Duration::from_secs(30);

/// Mendaftarkan semua job ke Supervisor. SPEC-004 dan seterusnya menambah job di sini.
///
/// # Errors
///
/// [`SupervisorError`] bila pendaftaran gagal (nama ganda, kebijakan salah, atau shutdown).
pub fn register_all(sup: &SupervisorHandle) -> Result<(), SupervisorError> {
    // Job contoh sebagai bukti kerja dan pola; hapus saat job nyata pertama masuk (SPEC-004).
    spawn_supervised(
        sup,
        "heartbeat",
        RestartPolicy::default(),
        periodic(HEARTBEAT_EVERY, |ctx| async move {
            tracing::debug!(job = ctx.name, attempt = ctx.attempt, "heartbeat");
            Ok(())
        }),
    )?;
    Ok(())
}

#[allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).
#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use supervisor::{JobStatus, Supervisor};

    #[tokio::test(start_paused = true)]
    async fn registers_heartbeat_once() {
        let sup = Supervisor::new(Arc::new(shared_kernel::SystemClock));
        register_all(&sup.handle()).unwrap();
        tokio::time::sleep(Duration::from_secs(61)).await;
        let health = sup.health().snapshot();
        assert_eq!(health.len(), 1);
        assert_eq!(
            (health[0].name, health[0].status),
            ("heartbeat", JobStatus::Running)
        );
        assert_eq!(
            register_all(&sup.handle()),
            Err(SupervisorError::JobNameDuplicate)
        );
        assert!(sup.shutdown(Duration::from_secs(1)).await.is_clean());
    }
}
