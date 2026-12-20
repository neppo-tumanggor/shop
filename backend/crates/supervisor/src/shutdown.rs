//! Supervisor, handle bersama, dan shutdown rapi (SPEC-003 C5, Requirement 5).

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use shared_kernel::Clock;
use tokio::task::JoinSet;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

use crate::health::HealthRegistry;

/// Status bersama antara [`Supervisor`] dan semua [`SupervisorHandle`].
pub(crate) struct Shared {
    pub(crate) set: Mutex<JoinSet<&'static str>>,
    pub(crate) health: HealthRegistry,
    pub(crate) token: CancellationToken,
}

/// Pemilik dan pengawas semua Job.
pub struct Supervisor {
    shared: Arc<Shared>,
}

/// Handle yang dapat di-clone untuk mendaftarkan Job lewat [`crate::spawn_supervised`].
#[derive(Clone)]
pub struct SupervisorHandle {
    shared: Arc<Shared>,
}

impl SupervisorHandle {
    pub(crate) fn shared(&self) -> &Shared {
        &self.shared
    }
}

/// Laporan shutdown.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ShutdownReport {
    /// Job yang berhenti sendiri dalam grace period.
    pub clean: Vec<&'static str>,
    /// Job yang dihentikan paksa setelah grace period.
    pub aborted: Vec<&'static str>,
}

impl ShutdownReport {
    /// `true` bila tidak ada Job yang dihentikan paksa.
    #[must_use]
    pub fn is_clean(&self) -> bool {
        self.aborted.is_empty()
    }
}

impl Supervisor {
    /// Supervisor baru; `clock` dipakai untuk cap waktu di [`crate::JobHealth`].
    #[must_use]
    pub fn new(clock: Arc<dyn Clock>) -> Self {
        Self {
            shared: Arc::new(Shared {
                set: Mutex::new(JoinSet::new()),
                health: HealthRegistry::new(clock),
                token: CancellationToken::new(),
            }),
        }
    }

    /// Handle untuk mendaftarkan Job.
    #[must_use]
    pub fn handle(&self) -> SupervisorHandle {
        SupervisorHandle {
            shared: Arc::clone(&self.shared),
        }
    }

    /// Pencatat kesehatan (hanya-baca dari sisi pemakai).
    #[must_use]
    pub fn health(&self) -> HealthRegistry {
        self.shared.health.clone()
    }

    /// Menghentikan semua Job: membatalkan token, menunggu sampai `grace`, lalu menghentikan
    /// paksa sisanya (dicatat `warn`). Setelah kembali, tidak ada task Job yang berjalan dan
    /// kesehatan melaporkan `Stopped`.
    pub async fn shutdown(self, grace: Duration) -> ShutdownReport {
        let mut set = {
            let mut guard = self
                .shared
                .set
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            self.shared.health.begin_stopping();
            std::mem::take(&mut *guard)
        };
        let all = self.shared.health.names();
        self.shared.token.cancel();

        let deadline = Instant::now() + grace;
        let mut clean = Vec::new();
        loop {
            tokio::select! {
                biased;
                joined = set.join_next() => match joined {
                    Some(result) => clean.extend(result.ok()),
                    None => break,
                },
                () = tokio::time::sleep_until(deadline) => {
                    set.abort_all();
                    while set.join_next().await.is_some() {}
                    break;
                }
            }
        }
        let aborted: Vec<&'static str> = all
            .into_iter()
            .filter(|name| !clean.contains(name))
            .collect();
        for name in &aborted {
            tracing::warn!(job = *name, "job dihentikan paksa setelah grace period");
        }
        self.shared.health.finish_stopped();
        ShutdownReport { clean, aborted }
    }
}
