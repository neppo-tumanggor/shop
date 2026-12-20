//! Loop pengawas per Job (SPEC-003 C3, Requirement 2, 3, 7).

use std::any::Any;
use std::future::Future;
use std::sync::{Arc, PoisonError};

use tokio::task::JoinHandle;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

use crate::SupervisorError;
use crate::health::{HealthRegistry, JobStatus};
use crate::job::{JobContext, JobHandle, JobResult};
use crate::policy::{Decision, ExitKind, RestartPolicy, RestartTracker};
use crate::shutdown::SupervisorHandle;

/// Panjang maksimum pesan panic yang dicatat di log (Requirement 4.5).
const PANIC_MESSAGE_LIMIT: usize = 200;

/// Kode kegagalan untuk panic dan untuk Attempt yang dibatalkan paksa.
const CODE_PANIC: &str = "PANIC";
const CODE_ABORTED: &str = "JOB_ABORTED";

/// Mendaftarkan dan menjalankan sebuah Job di bawah pengawasan. Satu-satunya cara membuat task
/// latar berumur panjang (ADR-014).
///
/// `make_job` dipanggil sekali per Attempt dan harus mengikuti kontrak Job: idempoten, patuh
/// [`JobContext::cancelled`], dan tanpa kunci melintasi `.await`. Harus dipanggil di dalam runtime
/// Tokio.
///
/// # Errors
///
/// - [`SupervisorError::RestartPolicyInvalid`] bila `policy` tidak masuk akal;
/// - [`SupervisorError::SupervisorStopping`] bila shutdown sudah dimulai;
/// - [`SupervisorError::JobNameDuplicate`] bila `name` sudah terdaftar (Job lama tak terganggu).
pub fn spawn_supervised<F, Fut>(
    sup: &SupervisorHandle,
    name: &'static str,
    policy: RestartPolicy,
    make_job: F,
) -> Result<JobHandle, SupervisorError>
where
    F: Fn(JobContext) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = JobResult> + Send + 'static,
{
    policy.validate()?;
    let shared = sup.shared();
    // Urutan kunci: JoinSet dulu, lalu registry; sama dengan shutdown agar tidak ada runner yatim.
    let mut set = shared.set.lock().unwrap_or_else(PoisonError::into_inner);
    shared.health.register(name)?;
    set.spawn(run(
        name,
        policy,
        Arc::new(make_job),
        shared.health.clone(),
        shared.token.child_token(),
    ));
    Ok(JobHandle::new(name, shared.health.clone()))
}

/// Attempt yang dihentikan bila runner-nya dijatuhkan (mis. `abort()` setelah grace).
struct AttemptGuard(JoinHandle<JobResult>);

impl Drop for AttemptGuard {
    fn drop(&mut self) {
        self.0.abort();
    }
}

#[allow(
    clippy::disallowed_methods,
    reason = "satu-satunya pintu spawn (ADR-014)"
)]
fn spawn_attempt<F, Fut>(make_job: &Arc<F>, ctx: JobContext) -> AttemptGuard
where
    F: Fn(JobContext) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = JobResult> + Send + 'static,
{
    let make_job = Arc::clone(make_job);
    // Pembuatan future ikut di dalam task agar panic di `make_job` juga tertangkap.
    AttemptGuard(tokio::spawn(async move { make_job(ctx).await }))
}

/// Hasil sebuah Attempt setelah `JoinError` diterjemahkan.
enum Outcome {
    Finished,
    Failed(&'static str),
    Panicked(String),
}

fn panic_message(payload: &(dyn Any + Send)) -> String {
    let raw = payload
        .downcast_ref::<&str>()
        .map(|s| (*s).to_owned())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "panic tanpa pesan".to_owned());
    raw.chars().take(PANIC_MESSAGE_LIMIT).collect()
}

async fn run_attempt<F, Fut>(make_job: &Arc<F>, ctx: JobContext) -> Outcome
where
    F: Fn(JobContext) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = JobResult> + Send + 'static,
{
    let mut guard = spawn_attempt(make_job, ctx);
    match (&mut guard.0).await {
        Ok(Ok(())) => Outcome::Finished,
        Ok(Err(error)) => Outcome::Failed(error.code),
        Err(join) if join.is_panic() => Outcome::Panicked(panic_message(&*join.into_panic())),
        Err(_) => Outcome::Failed(CODE_ABORTED),
    }
}

async fn run<F, Fut>(
    name: &'static str,
    policy: RestartPolicy,
    make_job: Arc<F>,
    health: HealthRegistry,
    token: CancellationToken,
) -> &'static str
where
    F: Fn(JobContext) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = JobResult> + Send + 'static,
{
    let started = Instant::now();
    let mut tracker = RestartTracker::new(policy);
    let mut attempt: u32 = 0;
    loop {
        if token.is_cancelled() {
            health.set_status(name, JobStatus::Stopped);
            break;
        }
        attempt = attempt.saturating_add(1);
        health.set_status(name, JobStatus::Starting);
        health.attempt_started(name);
        tracing::debug!(job = name, attempt, result = "started", "attempt dimulai");
        health.set_status(name, JobStatus::Running);
        let attempt_started = Instant::now();
        let ctx = JobContext {
            name,
            attempt,
            cancel: token.child_token(),
        };
        let outcome = run_attempt(&make_job, ctx).await;
        let ran_for = attempt_started.elapsed();

        let kind = match outcome {
            Outcome::Finished => {
                tracing::debug!(job = name, attempt, result = "finished", "attempt selesai");
                ExitKind::Finished
            }
            Outcome::Failed(code) => {
                tracing::warn!(
                    job = name,
                    attempt,
                    result = "failed",
                    code,
                    "attempt gagal"
                );
                health.failure(name, code, false);
                ExitKind::Failed
            }
            Outcome::Panicked(message) => {
                tracing::warn!(
                    job = name,
                    attempt,
                    result = "panic",
                    panic_message = message,
                    "attempt panic"
                );
                health.failure(name, CODE_PANIC, true);
                ExitKind::Panicked
            }
        };
        if token.is_cancelled() {
            health.set_status(name, JobStatus::Stopped);
            break;
        }
        let now = started.elapsed();
        match tracker.on_exit(kind, now, ran_for) {
            Decision::Stop => {
                health.set_status(name, JobStatus::Stopped);
                break;
            }
            Decision::Broken { failures_in_window } => {
                health.set_status(name, JobStatus::Broken);
                tracing::error!(
                    job = name,
                    failures = failures_in_window,
                    window_secs = tracker.window().as_secs(),
                    "job ditandai Broken; tidak dimulai ulang"
                );
                break;
            }
            Decision::Restart { after } => {
                health.restarted(name);
                health.set_status(
                    name,
                    JobStatus::Backoff {
                        next_attempt_in: after,
                    },
                );
                tracing::warn!(
                    job = name,
                    attempt,
                    delay_ms = u64::try_from(after.as_millis()).unwrap_or(u64::MAX),
                    "restart setelah backoff"
                );
                tokio::select! {
                    biased;
                    () = token.cancelled() => {
                        health.set_status(name, JobStatus::Stopped);
                        break;
                    }
                    () = tokio::time::sleep(after) => {}
                }
            }
        }
    }
    name
}

#[allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panic_message_handles_payload_kinds_and_truncates() {
        assert_eq!(panic_message(&"halo"), "halo");
        assert_eq!(panic_message(&String::from("dunia")), "dunia");
        assert_eq!(panic_message(&42_u8), "panic tanpa pesan");
        let long = "é".repeat(500);
        assert_eq!(panic_message(&long).chars().count(), PANIC_MESSAGE_LIMIT);
    }
}
