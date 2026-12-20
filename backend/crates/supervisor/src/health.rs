//! Status dan hitungan setiap Job (SPEC-003 C4, Requirement 4).

use std::sync::{Arc, PoisonError, RwLock};
use std::time::Duration;

use shared_kernel::{Clock, Timestamp};

use crate::SupervisorError;

/// Status sebuah Job.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub enum JobStatus {
    /// Attempt sedang disiapkan.
    Starting,
    /// Attempt sedang berjalan.
    Running,
    /// Menunggu jeda sebelum Attempt berikutnya.
    Backoff {
        /// Sisa jeda saat Backoff dimulai.
        next_attempt_in: Duration,
    },
    /// Terlalu sering gagal; tidak dimulai ulang lagi.
    Broken,
    /// Berhenti (shutdown atau selesai tanpa restart).
    Stopped,
}

impl JobStatus {
    const fn is_final(self) -> bool {
        matches!(self, Self::Broken | Self::Stopped)
    }
}

/// Kesehatan satu Job. Tidak memuat pesan bebas, hanya kode stabil (Requirement 4.5).
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct JobHealth {
    /// Nama Job.
    pub name: &'static str,
    /// Status sekarang.
    pub status: JobStatus,
    /// Jumlah Attempt yang pernah dimulai.
    pub attempts: u64,
    /// Jumlah restart.
    pub restarts: u64,
    /// Jumlah panic.
    pub panics: u64,
    /// Jumlah error.
    pub errors: u64,
    /// Waktu Attempt terakhir dimulai.
    pub last_started_at: Option<Timestamp>,
    /// Waktu kegagalan terakhir.
    pub last_failure_at: Option<Timestamp>,
    /// Kode kegagalan terakhir (`PANIC`, `JOB_ERROR`, atau kode dari `JobError`).
    pub last_failure_code: Option<&'static str>,
}

/// Penilaian ringkas semua Job.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub enum HealthSummary {
    /// Semua Job `Running` atau `Starting`.
    Healthy,
    /// Ada Job `Backoff` atau `Broken`.
    Degraded,
    /// Shutdown selesai.
    Stopped,
}

#[derive(Debug, Default)]
struct Inner {
    jobs: Vec<JobHealth>,
    stopping: bool,
    stopped: bool,
}

/// Pencatat kesehatan Job. Salinannya berbagi data yang sama; kunci tidak melintasi `.await`.
#[derive(Clone)]
pub struct HealthRegistry {
    inner: Arc<RwLock<Inner>>,
    clock: Arc<dyn Clock>,
}

impl std::fmt::Debug for HealthRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HealthRegistry").finish_non_exhaustive()
    }
}

impl HealthRegistry {
    pub(crate) fn new(clock: Arc<dyn Clock>) -> Self {
        Self {
            inner: Arc::new(RwLock::new(Inner::default())),
            clock,
        }
    }

    /// Salinan konsisten semua Job (urutan pendaftaran); tidak dapat dipakai mengubah status.
    #[must_use]
    pub fn snapshot(&self) -> Vec<JobHealth> {
        self.read().jobs.clone()
    }

    /// Penilaian ringkas.
    #[must_use]
    pub fn summary(&self) -> HealthSummary {
        let inner = self.read();
        if inner.stopped {
            HealthSummary::Stopped
        } else if inner
            .jobs
            .iter()
            .any(|j| matches!(j.status, JobStatus::Backoff { .. } | JobStatus::Broken))
        {
            HealthSummary::Degraded
        } else {
            HealthSummary::Healthy
        }
    }

    pub(crate) fn status_of(&self, name: &str) -> Option<JobStatus> {
        self.read()
            .jobs
            .iter()
            .find(|j| j.name == name)
            .map(|j| j.status)
    }

    pub(crate) fn names(&self) -> Vec<&'static str> {
        self.read().jobs.iter().map(|j| j.name).collect()
    }

    /// Mendaftarkan Job baru; menolak nama ganda atau pendaftaran setelah shutdown dimulai.
    pub(crate) fn register(&self, name: &'static str) -> Result<(), SupervisorError> {
        let mut inner = self.write();
        if inner.stopping {
            return Err(SupervisorError::SupervisorStopping);
        }
        if inner.jobs.iter().any(|j| j.name == name) {
            return Err(SupervisorError::JobNameDuplicate);
        }
        inner.jobs.push(JobHealth {
            name,
            status: JobStatus::Starting,
            attempts: 0,
            restarts: 0,
            panics: 0,
            errors: 0,
            last_started_at: None,
            last_failure_at: None,
            last_failure_code: None,
        });
        Ok(())
    }

    /// Menandai shutdown dimulai: pendaftaran berikutnya ditolak.
    pub(crate) fn begin_stopping(&self) {
        self.write().stopping = true;
    }

    /// Menandai shutdown selesai: semua Job `Stopped` dan ringkasan `Stopped`.
    pub(crate) fn finish_stopped(&self) {
        let mut inner = self.write();
        for job in &mut inner.jobs {
            job.status = JobStatus::Stopped;
        }
        inner.stopped = true;
    }

    /// Mengubah status; `Broken` dan `Stopped` bersifat final (P6).
    pub(crate) fn set_status(&self, name: &str, status: JobStatus) {
        self.update(name, |job| {
            if !job.status.is_final() {
                job.status = status;
            }
        });
    }

    pub(crate) fn attempt_started(&self, name: &str) {
        let now = self.clock.now();
        self.update(name, |job| {
            if !job.status.is_final() {
                job.attempts += 1;
                job.last_started_at = Some(now);
            }
        });
    }

    pub(crate) fn failure(&self, name: &str, code: &'static str, panicked: bool) {
        let now = self.clock.now();
        self.update(name, |job| {
            if panicked {
                job.panics += 1;
            } else {
                job.errors += 1;
            }
            job.last_failure_at = Some(now);
            job.last_failure_code = Some(code);
        });
    }

    pub(crate) fn restarted(&self, name: &str) {
        self.update(name, |job| job.restarts += 1);
    }

    fn update(&self, name: &str, f: impl FnOnce(&mut JobHealth)) {
        let mut inner = self.write();
        let found = inner.jobs.iter_mut().find(|j| j.name == name);
        let _ = found.map(f);
    }

    fn read(&self) -> std::sync::RwLockReadGuard<'_, Inner> {
        self.inner.read().unwrap_or_else(PoisonError::into_inner)
    }

    fn write(&self) -> std::sync::RwLockWriteGuard<'_, Inner> {
        self.inner.write().unwrap_or_else(PoisonError::into_inner)
    }
}

#[allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).
#[cfg(test)]
mod tests {
    use super::*;
    use shared_kernel::ManualClock;
    use time::Duration as TimeDuration;

    fn t0() -> Timestamp {
        time::OffsetDateTime::from_unix_timestamp(1_800_000_000)
            .unwrap_or(time::OffsetDateTime::UNIX_EPOCH)
    }

    fn registry() -> (HealthRegistry, ManualClock) {
        let clock = ManualClock::at(t0());
        (HealthRegistry::new(Arc::new(clock.clone())), clock)
    }

    #[test]
    fn register_rejects_duplicates_and_stopping() {
        let (reg, _) = registry();
        assert_eq!(reg.register("a"), Ok(()));
        assert_eq!(reg.register("a"), Err(SupervisorError::JobNameDuplicate));
        reg.begin_stopping();
        assert_eq!(reg.register("b"), Err(SupervisorError::SupervisorStopping));
        assert_eq!(reg.names(), vec!["a"]);
    }

    #[test]
    fn timestamps_come_from_clock() {
        let (reg, clock) = registry();
        reg.register("a").unwrap();
        reg.attempt_started("a");
        clock.advance(TimeDuration::seconds(5));
        reg.failure("a", "PANIC", true);
        let job = &reg.snapshot()[0];
        assert_eq!(job.last_started_at, Some(t0()));
        assert_eq!(job.last_failure_at, Some(t0() + TimeDuration::seconds(5)));
        assert_eq!(job.last_failure_code, Some("PANIC"));
        assert_eq!((job.attempts, job.panics, job.errors), (1, 1, 0));
    }

    #[test]
    fn summary_follows_statuses() {
        let (reg, _) = registry();
        assert_eq!(reg.summary(), HealthSummary::Healthy);
        reg.register("a").unwrap();
        reg.register("b").unwrap();
        reg.set_status("a", JobStatus::Running);
        assert_eq!(reg.summary(), HealthSummary::Healthy);
        reg.set_status(
            "b",
            JobStatus::Backoff {
                next_attempt_in: Duration::from_secs(1),
            },
        );
        assert_eq!(reg.summary(), HealthSummary::Degraded);
        reg.set_status("b", JobStatus::Broken);
        assert_eq!(reg.summary(), HealthSummary::Degraded);
        reg.finish_stopped();
        assert_eq!(reg.summary(), HealthSummary::Stopped);
        assert!(
            reg.snapshot()
                .iter()
                .all(|j| j.status == JobStatus::Stopped)
        );
    }

    #[test]
    fn final_statuses_are_absorbing() {
        let (reg, _) = registry();
        reg.register("a").unwrap();
        reg.set_status("a", JobStatus::Broken);
        reg.set_status("a", JobStatus::Running);
        reg.attempt_started("a");
        assert_eq!(reg.status_of("a"), Some(JobStatus::Broken));
        assert_eq!(reg.snapshot()[0].attempts, 0);
        reg.finish_stopped();
        assert_eq!(reg.status_of("a"), Some(JobStatus::Stopped));
        reg.set_status("a", JobStatus::Starting);
        assert_eq!(reg.status_of("a"), Some(JobStatus::Stopped));
        assert_eq!(reg.status_of("zzz"), None);
    }

    #[test]
    fn debug_output_names_the_type() {
        let (reg, _) = registry();
        assert!(format!("{reg:?}").contains("HealthRegistry"));
    }

    #[test]
    fn snapshot_is_a_copy() {
        let (reg, _) = registry();
        reg.register("a").unwrap();
        let mut snap = reg.snapshot();
        snap[0].status = JobStatus::Broken;
        assert_eq!(reg.status_of("a"), Some(JobStatus::Starting));
    }
}
