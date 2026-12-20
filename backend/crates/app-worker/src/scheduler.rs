//! Penjadwal periodik (SPEC-003 C6, Requirement 6.2 dan 6.3).

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use supervisor::{JobContext, JobResult};
use tokio::time::{MissedTickBehavior, interval};

/// Future hasil sebuah Attempt, siap diberikan ke `spawn_supervised`.
pub type BoxJobFuture = Pin<Box<dyn Future<Output = JobResult> + Send>>;

/// Membuat fungsi Job yang menjalankan `tick` setiap `every`.
///
/// Tick pertama langsung dijalankan; tick yang terlewat digabung menjadi satu (`MissedTickBehavior::Skip`), bukan ditumpuk. Error dari
/// `tick` mengakhiri Attempt sebagai kegagalan dan panic jatuh ke Supervisor, sehingga berlaku
/// kebijakan restart. Berhenti segera saat token dibatalkan. `tick` menerima salinan
/// [`JobContext`] agar dapat memakai `ctx.cancelled()`.
pub fn periodic<F, Fut>(every: Duration, tick: F) -> impl Fn(JobContext) -> BoxJobFuture
where
    F: Fn(JobContext) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = JobResult> + Send + 'static,
{
    let tick = Arc::new(tick);
    let every = every.max(Duration::from_millis(1));
    move |ctx| {
        let tick = Arc::clone(&tick);
        Box::pin(async move {
            let mut timer = interval(every);
            timer.set_missed_tick_behavior(MissedTickBehavior::Skip);
            loop {
                tokio::select! {
                    biased;
                    () = ctx.cancelled() => return Ok(()),
                    _ = timer.tick() => {}
                }
                tick(ctx.clone()).await?;
            }
        })
    }
}

#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::manual_assert
)] // Kode uji (standards 2.1).
#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicU32, Ordering};
    use supervisor::{JobError, JobStatus, RestartPolicy, Supervisor, spawn_supervised};
    use tokio::time::{Instant, sleep};

    fn supervisor() -> Supervisor {
        Supervisor::new(Arc::new(shared_kernel::SystemClock))
    }

    // TC-052: interval tepat dan tick pertama langsung.
    #[tokio::test(start_paused = true)]
    async fn resilience_runs_immediately_then_every_interval() {
        let sup = supervisor();
        let at = Arc::new(Mutex::new(Vec::new()));
        let a = Arc::clone(&at);
        let start = Instant::now();
        let job = periodic(Duration::from_secs(10), move |_| {
            let a = Arc::clone(&a);
            async move {
                a.lock().unwrap().push(Instant::now() - start);
                Ok(())
            }
        });
        spawn_supervised(&sup.handle(), "p", RestartPolicy::default(), job).unwrap();
        sleep(Duration::from_secs(35)).await;
        assert_eq!(
            *at.lock().unwrap(),
            [0, 10, 20, 30].map(Duration::from_secs)
        );
        assert!(sup.shutdown(Duration::from_secs(1)).await.is_clean());
    }

    // TC-052: tick yang terlewat dilewati, tidak menumpuk.
    #[tokio::test(start_paused = true)]
    async fn resilience_missed_ticks_are_skipped_not_queued() {
        let sup = supervisor();
        let count = Arc::new(AtomicU32::new(0));
        let c = Arc::clone(&count);
        let job = periodic(Duration::from_secs(1), move |_| {
            let c = Arc::clone(&c);
            async move {
                if c.fetch_add(1, Ordering::SeqCst) == 0 {
                    sleep(Duration::from_millis(5500)).await; // melewati 5 tick
                }
                Ok(())
            }
        });
        spawn_supervised(&sup.handle(), "p", RestartPolicy::default(), job).unwrap();
        sleep(Duration::from_millis(6200)).await;
        // Tick 0 (lama), satu tick susulan di 5,5 s, lalu tick terjadwal di 6 s;
        // lima tick yang terlewat tidak ditumpuk menjadi lima eksekusi.
        assert_eq!(count.load(Ordering::SeqCst), 3);
        sup.shutdown(Duration::from_secs(10)).await;
    }

    // TC-052: error dan panic diteruskan sebagai kegagalan Attempt.
    #[tokio::test(start_paused = true)]
    async fn resilience_errors_and_panics_reach_supervisor() {
        let sup = supervisor();
        let h = sup.handle();
        let err_job = periodic(Duration::from_secs(1), |_| async {
            Err(JobError::new("TICK_ERR"))
        });
        let panic_job = periodic(Duration::from_secs(1), |_| async { panic!("tick panic") });
        spawn_supervised(&h, "e", RestartPolicy::default(), err_job).unwrap();
        spawn_supervised(&h, "p", RestartPolicy::default(), panic_job).unwrap();
        sleep(Duration::from_secs(2)).await;
        let health = sup.health().snapshot();
        assert!(health[0].errors >= 1);
        assert_eq!(health[0].last_failure_code, Some("TICK_ERR"));
        assert!(health[1].panics >= 1);
        sup.shutdown(Duration::from_secs(1)).await;
    }

    // TC-052: berhenti segera saat dibatalkan.
    #[tokio::test(start_paused = true)]
    async fn resilience_stops_immediately_on_cancel() {
        let sup = supervisor();
        let job = periodic(Duration::from_secs(3600), |_| async { Ok(()) });
        let handle = spawn_supervised(&sup.handle(), "p", RestartPolicy::default(), job).unwrap();
        sleep(Duration::from_secs(1)).await;
        assert_eq!(handle.status(), JobStatus::Running);
        let start = Instant::now();
        let report = sup.shutdown(Duration::from_secs(20)).await;
        assert_eq!(start.elapsed(), Duration::ZERO);
        assert_eq!(report.clean, vec!["p"]);
    }

    #[tokio::test(start_paused = true)]
    async fn resilience_zero_interval_is_clamped() {
        let sup = supervisor();
        let job = periodic(Duration::ZERO, |_| async { Ok(()) });
        spawn_supervised(&sup.handle(), "p", RestartPolicy::default(), job).unwrap();
        sleep(Duration::from_millis(10)).await;
        assert!(sup.health().snapshot()[0].attempts >= 1);
        sup.shutdown(Duration::from_secs(1)).await;
    }
}
