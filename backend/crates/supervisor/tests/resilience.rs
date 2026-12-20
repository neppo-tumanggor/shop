//! Uji ketahanan Supervisor dengan waktu virtual (SPEC-003 Requirement 8.3).
//!
//! Semua uji bernama `resilience_*` agar dipilih oleh gate `gate-resilience` di CI:
//! TC-030, TC-046 sampai TC-050 dan P1, P6 sampai P9.

// Kode uji boleh memakai `unwrap` dan `expect` (engineering-standards 2.1).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::manual_assert,
    clippy::match_same_arms
)]

use std::io;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use shared_kernel::{ManualClock, SystemClock};
use supervisor::{
    HealthSummary, JobError, JobStatus, RestartMode, RestartPolicy, Supervisor, SupervisorError,
    spawn_supervised,
};
use tokio::time::{Instant, sleep};

const fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

const fn secs(n: u64) -> Duration {
    Duration::from_secs(n)
}

fn new_supervisor() -> Supervisor {
    Supervisor::new(Arc::new(SystemClock))
}

thread_local! {
    static LOG_BUF: std::cell::RefCell<Vec<u8>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Penulis log ke penampung milik thread yang menulis (setiap uji punya thread sendiri).
#[derive(Clone, Copy)]
struct LogBuf;

impl io::Write for LogBuf {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        LOG_BUF.with(|b| b.borrow_mut().extend_from_slice(buf));
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for LogBuf {
    type Writer = Self;
    fn make_writer(&'a self) -> Self::Writer {
        *self
    }
}

impl LogBuf {
    #[allow(clippy::unused_self)]
    fn text(self) -> String {
        LOG_BUF.with(|b| String::from_utf8_lossy(&b.borrow()).into_owned())
    }
}

/// Memasang subscriber global satu kali (agar cache minat callsite tracing konsisten bila
/// banyak uji berjalan sebagai thread dalam satu proses) dan mengosongkan penampung thread ini.
fn capture_logs() -> (LogBuf, ()) {
    static INSTALL: std::sync::Once = std::sync::Once::new();
    INSTALL.call_once(|| {
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::DEBUG)
            .with_ansi(false)
            .with_writer(LogBuf)
            .finish();
        tracing::subscriber::set_global_default(subscriber).unwrap();
    });
    LOG_BUF.with(|b| b.borrow_mut().clear());
    (LogBuf, ())
}

/// Job sehat: menambah penghitung tiap 10 ms sampai dibatalkan.
fn register_counter(sup: &Supervisor, name: &'static str) -> Arc<AtomicU64> {
    let counter = Arc::new(AtomicU64::new(0));
    let c = Arc::clone(&counter);
    spawn_supervised(&sup.handle(), name, RestartPolicy::default(), move |ctx| {
        let c = Arc::clone(&c);
        async move {
            loop {
                tokio::select! {
                    () = ctx.cancelled() => return Ok(()),
                    () = sleep(ms(10)) => { c.fetch_add(1, Ordering::SeqCst); }
                }
            }
        }
    })
    .unwrap();
    counter
}

fn register_panicker(sup: &Supervisor, name: &'static str) {
    spawn_supervised(
        &sup.handle(),
        name,
        RestartPolicy::default(),
        |_ctx| async {
            if true {
                panic!("boom");
            }
            Ok(())
        },
    )
    .unwrap();
}

fn register_failer(sup: &Supervisor, name: &'static str) {
    spawn_supervised(
        &sup.handle(),
        name,
        RestartPolicy::default(),
        |_ctx| async { Err(JobError::new("TEST_ERROR")) },
    )
    .unwrap();
}

async fn run_scenario(with_failures: bool) -> Vec<u64> {
    let sup = new_supervisor();
    let counters: Vec<_> = ["sehat-1", "sehat-2", "sehat-3"]
        .into_iter()
        .map(|n| register_counter(&sup, n))
        .collect();
    if with_failures {
        register_panicker(&sup, "panic-1");
        register_failer(&sup, "gagal-2");
    }
    sleep(secs(10) + ms(5)).await;
    let health = sup.health().snapshot();
    for job in health.iter().filter(|j| j.name.starts_with("sehat")) {
        assert_eq!(job.status, JobStatus::Running);
        assert_eq!((job.attempts, job.restarts), (1, 0));
    }
    let report = sup.shutdown(secs(20)).await;
    assert!(report.is_clean(), "{report:?}");
    counters.iter().map(|c| c.load(Ordering::SeqCst)).collect()
}

// TC-046 / P1
#[tokio::test(start_paused = true)]
async fn resilience_isolation_failures_do_not_change_other_jobs() {
    let baseline = run_scenario(false).await;
    let with_failures = run_scenario(true).await;
    assert!(baseline.iter().all(|n| *n >= 990), "{baseline:?}");
    assert_eq!(baseline, with_failures);
}

// TC-030
#[tokio::test(start_paused = true)]
async fn resilience_outbox_style_job_panics_then_broken_others_keep_running() {
    let sup = new_supervisor();
    let healthy = register_counter(&sup, "email");
    let starts = Arc::new(Mutex::new(Vec::new()));
    let s = Arc::clone(&starts);
    let handle = spawn_supervised(
        &sup.handle(),
        "outbox",
        RestartPolicy::default(),
        move |_ctx| {
            let s = Arc::clone(&s);
            async move {
                s.lock().unwrap().push(Instant::now());
                if true {
                    panic!("outbox rusak");
                }
                Ok(())
            }
        },
    )
    .unwrap();
    sleep(secs(5)).await;
    let health = sup.health();
    let outbox = health
        .snapshot()
        .into_iter()
        .find(|j| j.name == "outbox")
        .unwrap();
    assert_eq!(outbox.status, JobStatus::Broken);
    assert_eq!(handle.status(), JobStatus::Broken);
    assert_eq!((outbox.attempts, outbox.restarts, outbox.panics), (6, 5, 6));
    assert_eq!(outbox.last_failure_code, Some("PANIC"));
    let gaps: Vec<_> = starts
        .lock()
        .unwrap()
        .windows(2)
        .map(|w| w[1] - w[0])
        .collect();
    assert_eq!(gaps, vec![ms(100), ms(200), ms(400), ms(800), ms(1600)]);
    assert_eq!(health.summary(), HealthSummary::Degraded);
    let before = healthy.load(Ordering::SeqCst);
    sleep(secs(1)).await;
    assert!(healthy.load(Ordering::SeqCst) >= before + 99);
    // P6: Broken tidak berubah oleh kejadian apa pun selain shutdown.
    assert_eq!(handle.status(), JobStatus::Broken);
    let report = sup.shutdown(secs(20)).await;
    assert!(report.is_clean());
    assert_eq!(handle.status(), JobStatus::Stopped);
}

// TC-047
#[tokio::test(start_paused = true)]
async fn resilience_backoff_delays_and_structured_logs() {
    let (logs, _guard) = capture_logs();
    let sup = new_supervisor();
    let starts = Arc::new(Mutex::new(Vec::new()));
    let s = Arc::clone(&starts);
    let policy = RestartPolicy {
        max_failures: 100,
        ..RestartPolicy::default()
    };
    spawn_supervised(&sup.handle(), "log-job", policy, move |ctx| {
        let s = Arc::clone(&s);
        async move {
            s.lock().unwrap().push(Instant::now());
            match ctx.attempt {
                1 => Err(JobError::new("KODE_GAGAL")),
                2 => {
                    let rahasia = format!("{}RAHASIA_DATA_PRIBADI", "x".repeat(250));
                    panic!("{rahasia}");
                }
                _ => Err(JobError::new("KODE_GAGAL")),
            }
        }
    })
    .unwrap();
    sleep(ms(2000)).await;
    let gaps: Vec<_> = starts
        .lock()
        .unwrap()
        .windows(2)
        .map(|w| w[1] - w[0])
        .collect();
    assert_eq!(gaps[..4], [ms(100), ms(200), ms(400), ms(800)]);
    let text = logs.text();
    assert!(
        text.contains("job=\"log-job\"") || text.contains("job=log-job"),
        "{text}"
    );
    assert!(text.contains("attempt=1"), "{text}");
    assert!(text.contains("attempt=2"), "{text}");
    assert!(text.contains("KODE_GAGAL"), "{text}");
    assert!(text.contains("WARN"), "{text}");
    assert!(
        !text.contains("RAHASIA_DATA_PRIBADI"),
        "pesan panic harus dipotong 200 karakter"
    );
    let health = sup.health().snapshot();
    assert_eq!(health[0].panics, 1);
    assert!(health[0].errors >= 3);
    sup.shutdown(secs(1)).await;
}

// TC-048
#[tokio::test(start_paused = true)]
async fn resilience_six_fast_failures_break_job_with_error_log() {
    let (logs, _guard) = capture_logs();
    let sup = new_supervisor();
    register_failer(&sup, "cepat-gagal");
    sleep(secs(10)).await;
    let job = sup.health().snapshot().remove(0);
    assert_eq!(job.status, JobStatus::Broken);
    assert_eq!(job.attempts, 6);
    let text = logs.text();
    assert!(text.contains("ERROR"), "{text}");
    assert!(text.contains("failures=6"), "{text}");
    assert!(text.contains("window_secs=60"), "{text}");
    sleep(secs(120)).await;
    assert_eq!(sup.health().snapshot()[0].attempts, 6, "tidak dimulai lagi");
    sup.shutdown(secs(1)).await;
}

// TC-048 (bagian kedua)
#[tokio::test(start_paused = true)]
async fn resilience_failures_spaced_beyond_window_never_break() {
    let sup = new_supervisor();
    let policy = RestartPolicy {
        initial_delay: secs(61),
        max_delay: secs(61),
        factor: 1,
        stable_after: secs(3600),
        ..RestartPolicy::default()
    };
    spawn_supervised(&sup.handle(), "jarang", policy, |_| async {
        Err(JobError::new("E"))
    })
    .unwrap();
    sleep(secs(61 * 20)).await;
    let job = sup.health().snapshot().remove(0);
    assert_ne!(job.status, JobStatus::Broken);
    assert!(job.attempts >= 20);
    sup.shutdown(secs(1)).await;
}

// TC-049
#[tokio::test(start_paused = true)]
async fn resilience_stable_run_resets_backoff() {
    let sup = new_supervisor();
    let starts = Arc::new(Mutex::new(Vec::new()));
    let s = Arc::clone(&starts);
    spawn_supervised(
        &sup.handle(),
        "stabil",
        RestartPolicy::default(),
        move |_| {
            let s = Arc::clone(&s);
            async move {
                s.lock().unwrap().push(Instant::now());
                sleep(secs(60)).await;
                Err(JobError::new("SETELAH_STABIL"))
            }
        },
    )
    .unwrap();
    sleep(secs(60 * 4)).await;
    let gaps: Vec<_> = starts
        .lock()
        .unwrap()
        .windows(2)
        .map(|w| w[1] - w[0])
        .collect();
    assert!(gaps.len() >= 3);
    assert!(gaps.iter().all(|g| *g == secs(60) + ms(100)), "{gaps:?}");
    assert_ne!(sup.health().snapshot()[0].status, JobStatus::Broken);
    sup.shutdown(secs(1)).await;
}

struct DropFlag(Arc<AtomicBool>);
impl Drop for DropFlag {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

// TC-050 / P7
#[tokio::test(start_paused = true)]
async fn resilience_shutdown_cleans_obedient_and_aborts_stubborn() {
    let sup = new_supervisor();
    let handle = sup.handle();
    let health = sup.health();
    register_counter(&sup, "patuh");
    register_panicker(&sup, "rusak");
    let dropped = Arc::new(AtomicBool::new(false));
    let d = Arc::clone(&dropped);
    spawn_supervised(
        &handle,
        "keras-kepala",
        RestartPolicy::default(),
        move |_| {
            let flag = DropFlag(Arc::clone(&d));
            async move {
                let _flag = flag;
                sleep(secs(100_000)).await; // mengabaikan pembatalan
                Ok(())
            }
        },
    )
    .unwrap();
    sleep(secs(1)).await;
    let start = Instant::now();
    let report = sup.shutdown(secs(20)).await;
    assert_eq!(start.elapsed(), secs(20));
    assert_eq!(report.aborted, vec!["keras-kepala"]);
    assert!(report.clean.contains(&"patuh"));
    assert!(report.clean.contains(&"rusak"));
    assert!(!report.is_clean());
    tokio::task::yield_now().await;
    assert!(
        dropped.load(Ordering::SeqCst),
        "task Job harus sudah dihentikan"
    );
    assert_eq!(health.summary(), HealthSummary::Stopped);
    assert!(
        health
            .snapshot()
            .iter()
            .all(|j| j.status == JobStatus::Stopped)
    );
    let err = spawn_supervised(&handle, "baru", RestartPolicy::default(), |_| async {
        Ok(())
    })
    .unwrap_err();
    assert_eq!(err, SupervisorError::SupervisorStopping);
    assert_eq!(err.code(), "SUPERVISOR_STOPPING");
}

// TC-050 / P8
#[tokio::test(start_paused = true)]
async fn resilience_cancel_during_backoff_is_immediate() {
    let sup = new_supervisor();
    let policy = RestartPolicy {
        initial_delay: secs(30),
        max_delay: secs(30),
        ..RestartPolicy::default()
    };
    let handle = spawn_supervised(&sup.handle(), "tidur", policy, |_| async {
        Err(JobError::new("E"))
    })
    .unwrap();
    sleep(secs(1)).await;
    assert!(matches!(handle.status(), JobStatus::Backoff { .. }));
    let start = Instant::now();
    let report = sup.shutdown(secs(20)).await;
    assert_eq!(start.elapsed(), Duration::ZERO);
    assert_eq!(report.clean, vec!["tidur"]);
    assert_eq!(handle.status(), JobStatus::Stopped);
}

#[tokio::test(start_paused = true)]
async fn resilience_duplicate_name_and_invalid_policy_are_rejected() {
    let sup = new_supervisor();
    let counter = register_counter(&sup, "satu");
    let dup = spawn_supervised(&sup.handle(), "satu", RestartPolicy::default(), |_| async {
        Ok(())
    })
    .unwrap_err();
    assert_eq!(dup, SupervisorError::JobNameDuplicate);
    assert_eq!(dup.code(), "JOB_NAME_DUPLICATE");
    let bad = RestartPolicy {
        initial_delay: Duration::ZERO,
        ..RestartPolicy::default()
    };
    let invalid = spawn_supervised(&sup.handle(), "dua", bad, |_| async { Ok(()) }).unwrap_err();
    assert_eq!(invalid.code(), "RESTART_POLICY_INVALID");
    assert_eq!(
        sup.health().snapshot().len(),
        1,
        "tidak ada yang didaftarkan"
    );
    sleep(secs(1)).await;
    assert!(
        counter.load(Ordering::SeqCst) >= 99,
        "Job lama tidak terganggu"
    );
    sup.shutdown(secs(1)).await;
}

#[tokio::test(start_paused = true)]
async fn resilience_context_carries_name_and_attempt() {
    let sup = new_supervisor();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let s = Arc::clone(&seen);
    spawn_supervised(
        &sup.handle(),
        "konteks",
        RestartPolicy::default(),
        move |ctx| {
            let s = Arc::clone(&s);
            async move {
                s.lock()
                    .unwrap()
                    .push((ctx.name, ctx.attempt, ctx.is_cancelled()));
                Err(JobError::new("E"))
            }
        },
    )
    .unwrap();
    sleep(ms(400)).await;
    sup.shutdown(secs(1)).await;
    let seen = seen.lock().unwrap().clone();
    assert_eq!(
        &seen[..3],
        &[
            ("konteks", 1, false),
            ("konteks", 2, false),
            ("konteks", 3, false)
        ]
    );
}

#[tokio::test(start_paused = true)]
async fn resilience_panics_in_factory_and_child_tasks_are_caught() {
    let sup = new_supervisor();
    spawn_supervised(&sup.handle(), "pabrik", RestartPolicy::default(), |_ctx| {
        if true {
            panic!("pabrik panic");
        }
        async { Ok(()) }
    })
    .unwrap();
    spawn_supervised(
        &sup.handle(),
        "anak",
        RestartPolicy::default(),
        |_ctx| async {
            // Panic di task turunan yang di-await oleh Job.
            #[allow(clippy::disallowed_methods)]
            tokio::spawn(async { panic!("anak panic") })
                .await
                .map_err(|_| JobError::new("ANAK"))
        },
    )
    .unwrap();
    sleep(secs(1)).await;
    let health = sup.health().snapshot();
    assert!(health[0].panics >= 1, "{health:?}");
    assert!(health[1].errors >= 1, "{health:?}");
    sup.shutdown(secs(1)).await;
}

// Mode OnFailure dan Always saat Job selesai sendiri.
#[tokio::test(start_paused = true)]
async fn resilience_finished_job_follows_restart_mode() {
    let sup = new_supervisor();
    let on_failure = RestartPolicy {
        mode: RestartMode::OnFailure,
        ..RestartPolicy::default()
    };
    let once = spawn_supervised(&sup.handle(), "sekali", on_failure, |_| async { Ok(()) }).unwrap();
    spawn_supervised(
        &sup.handle(),
        "selalu",
        RestartPolicy::default(),
        |_| async { Ok(()) },
    )
    .unwrap();
    sleep(secs(2)).await;
    assert_eq!(once.status(), JobStatus::Stopped);
    let health = sup.health().snapshot();
    assert_eq!(
        (health[0].attempts, health[0].errors, health[0].panics),
        (1, 0, 0)
    );
    assert!(health[1].attempts >= 3);
    assert_eq!(
        (health[1].errors, health[1].panics),
        (0, 0),
        "selesai bukan kegagalan"
    );
    sup.shutdown(secs(1)).await;
}

// P9
#[tokio::test(start_paused = true)]
async fn resilience_counts_are_consistent() {
    let sup = new_supervisor();
    register_failer(&sup, "a");
    register_panicker(&sup, "b");
    let policy = RestartPolicy {
        max_failures: 1000,
        ..RestartPolicy::default()
    };
    spawn_supervised(&sup.handle(), "c", policy, |ctx| async move {
        if ctx.attempt % 2 == 0 {
            Err(JobError::new("E"))
        } else {
            Ok(())
        }
    })
    .unwrap();
    for _ in 0..20 {
        sleep(ms(700)).await;
        for job in sup.health().snapshot() {
            assert!(job.panics + job.errors <= job.attempts, "{job:?}");
            assert!(job.restarts <= job.attempts, "{job:?}");
            assert!(job.attempts <= job.restarts + 1, "{job:?}");
        }
    }
    sup.shutdown(secs(1)).await;
}

// TC-053
#[tokio::test(start_paused = true)]
async fn resilience_health_uses_injected_clock() {
    let start = time::OffsetDateTime::from_unix_timestamp(1_800_000_000).unwrap();
    let clock = ManualClock::at(start);
    let sup = Supervisor::new(Arc::new(clock.clone()));
    assert_eq!(sup.health().summary(), HealthSummary::Healthy);
    register_failer(&sup, "jam");
    sleep(ms(50)).await;
    let job = sup.health().snapshot().remove(0);
    assert_eq!(job.last_started_at, Some(start));
    assert_eq!(job.last_failure_at, Some(start));
    assert_eq!(job.last_failure_code, Some("TEST_ERROR"));
    assert_eq!(sup.health().summary(), HealthSummary::Degraded);
    sup.shutdown(secs(1)).await;
}
