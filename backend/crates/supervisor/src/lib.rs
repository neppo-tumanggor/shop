//! Supervisi task latar ala Erlang/OTP (ADR-014, SPEC-003).
//!
//! Crate ini adalah satu-satunya pintu untuk membuat task latar berumur panjang:
//! [`spawn_supervised`] menjalankan setiap Job sebagai task terpisah, menangkap panic dan
//! error, memulai ulang dengan jeda bertambah ([`RestartPolicy`]), menandai Job yang terus gagal
//! sebagai `Broken` tanpa mengganggu Job lain, mengekspos status lewat [`HealthRegistry`], dan
//! berhenti rapi lewat [`Supervisor::shutdown`].
//!
//! # Kontrak Job
//!
//! Fungsi pembuat Job harus:
//! - **idempoten**: boleh dijalankan ulang kapan saja setelah gagal atau dihentikan;
//! - **patuh pembatalan**: menunggu lewat [`JobContext::cancelled`] di setiap titik tunggu;
//! - **tanpa kunci melintasi `.await`**.
//!
//! # Contoh
//!
//! ```
//! use std::{sync::Arc, time::Duration};
//! use supervisor::{RestartPolicy, Supervisor, spawn_supervised};
//! use shared_kernel::SystemClock;
//!
//! # #[tokio::main(flavor = "current_thread")]
//! # async fn main() {
//! let sup = Supervisor::new(Arc::new(SystemClock));
//! let handle = sup.handle();
//! spawn_supervised(&handle, "contoh", RestartPolicy::default(), |ctx| async move {
//!     ctx.cancelled().await; // Job menunggu sampai diminta berhenti.
//!     Ok(())
//! })
//! .unwrap();
//! let report = sup.shutdown(Duration::from_secs(1)).await;
//! assert!(report.is_clean());
//! # }
//! ```

mod health;
mod job;
mod policy;
mod runner;
mod shutdown;

pub use health::{HealthRegistry, HealthSummary, JobHealth, JobStatus};
pub use job::{JobContext, JobError, JobHandle, JobResult};
pub use policy::{Decision, ExitKind, RestartMode, RestartPolicy, RestartTracker};
pub use runner::spawn_supervised;
pub use shutdown::{ShutdownReport, Supervisor, SupervisorHandle};

/// Kesalahan pada tingkat Supervisor (bukan kegagalan Job).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SupervisorError {
    /// Nama Job sudah terdaftar.
    #[error("JOB_NAME_DUPLICATE")]
    JobNameDuplicate,
    /// Kebijakan restart tidak masuk akal.
    #[error("RESTART_POLICY_INVALID")]
    RestartPolicyInvalid,
    /// Shutdown sudah dimulai; Job baru ditolak.
    #[error("SUPERVISOR_STOPPING")]
    SupervisorStopping,
}

impl SupervisorError {
    /// Kode error yang stabil.
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::JobNameDuplicate => "JOB_NAME_DUPLICATE",
            Self::RestartPolicyInvalid => "RESTART_POLICY_INVALID",
            Self::SupervisorStopping => "SUPERVISOR_STOPPING",
        }
    }
}
