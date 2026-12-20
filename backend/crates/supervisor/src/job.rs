//! Konteks, hasil, dan handle Job (SPEC-003 C2, Requirement 2).

use std::error::Error;
use std::future::Future;

use tokio_util::sync::CancellationToken;

use crate::health::{HealthRegistry, JobStatus};

/// Konteks yang diberikan ke setiap Attempt.
#[derive(Debug, Clone)]
pub struct JobContext {
    /// Nama Job.
    pub name: &'static str,
    /// Nomor Attempt, mulai dari 1.
    pub attempt: u32,
    /// Token pembatalan; dibatalkan saat shutdown.
    pub cancel: CancellationToken,
}

impl JobContext {
    /// Selesai ketika Job diminta berhenti. Pakai di setiap titik tunggu.
    pub fn cancelled(&self) -> impl Future<Output = ()> + '_ {
        self.cancel.cancelled()
    }

    /// Apakah Job sudah diminta berhenti.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.cancel.is_cancelled()
    }
}

/// Kegagalan sebuah Attempt, dengan kode stabil.
#[derive(Debug, thiserror::Error)]
#[error("{code}")]
pub struct JobError {
    /// Kode error yang stabil (masuk log dan health).
    pub code: &'static str,
    /// Penyebab, hanya untuk log pemanggil.
    #[source]
    pub source: Option<Box<dyn Error + Send + Sync>>,
}

impl JobError {
    /// Error dengan kode saja.
    #[must_use]
    pub const fn new(code: &'static str) -> Self {
        Self { code, source: None }
    }

    /// Error dengan kode dan penyebab.
    #[must_use]
    pub fn with_source(code: &'static str, source: impl Error + Send + Sync + 'static) -> Self {
        Self {
            code,
            source: Some(Box::new(source)),
        }
    }
}

/// Hasil sebuah Attempt.
pub type JobResult = Result<(), JobError>;

/// Handle ke Job yang terdaftar.
#[derive(Debug, Clone)]
pub struct JobHandle {
    name: &'static str,
    health: HealthRegistry,
}

impl JobHandle {
    pub(crate) const fn new(name: &'static str, health: HealthRegistry) -> Self {
        Self { name, health }
    }

    /// Nama Job.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        self.name
    }

    /// Status Job sekarang.
    #[must_use]
    pub fn status(&self) -> JobStatus {
        self.health
            .status_of(self.name)
            .unwrap_or(JobStatus::Stopped)
    }
}

#[allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn job_error_exposes_code_and_source() {
        let plain = JobError::new("X");
        assert_eq!(plain.to_string(), "X");
        assert!(plain.source.is_none());
        let with = JobError::with_source("Y", std::io::Error::other("boom"));
        assert_eq!(with.to_string(), "Y");
        assert!(Error::source(&with).is_some());
    }

    #[test]
    fn handle_reports_name_and_status() {
        let clock = shared_kernel::SystemClock;
        let registry = HealthRegistry::new(std::sync::Arc::new(clock));
        registry.register("nama-job").unwrap();
        let handle = JobHandle::new("nama-job", registry);
        assert_eq!(handle.name(), "nama-job");
        assert_eq!(handle.status(), JobStatus::Starting);
        let missing = JobHandle::new("lain", HealthRegistry::new(std::sync::Arc::new(clock)));
        assert_eq!(missing.status(), JobStatus::Stopped);
    }

    #[tokio::test]
    async fn context_reports_cancellation() {
        let ctx = JobContext {
            name: "t",
            attempt: 1,
            cancel: CancellationToken::new(),
        };
        assert!(!ctx.is_cancelled());
        ctx.cancel.cancel();
        assert!(ctx.is_cancelled());
        ctx.cancelled().await;
    }
}
