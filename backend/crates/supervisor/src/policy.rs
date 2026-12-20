//! Kebijakan restart dan mesin keputusan murni (SPEC-003 C1, Requirement 3).
//!
//! Tidak membaca jam, tidak tidur, tidak melakukan I/O: semua waktu masuk lewat argumen sebagai
//! `Duration` monoton sehingga mudah diuji dengan `proptest`.

use std::collections::VecDeque;
use std::time::Duration;

use crate::SupervisorError;

/// Kapan Job dimulai ulang.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestartMode {
    /// Restart setelah Attempt berhenti dengan cara apa pun selama belum dibatalkan.
    Always,
    /// Restart hanya setelah error atau panic.
    OnFailure,
}

/// Aturan restart sebuah Job.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestartPolicy {
    /// Mode restart (bawaan: [`RestartMode::Always`]).
    pub mode: RestartMode,
    /// Jeda awal (bawaan 100 ms).
    pub initial_delay: Duration,
    /// Jeda maksimum (bawaan 30 detik).
    pub max_delay: Duration,
    /// Faktor pengali jeda (bawaan 2).
    pub factor: u32,
    /// Jumlah kegagalan yang masih ditoleransi dalam [`Self::window`]; kegagalan berikutnya
    /// menjadikan Job `Broken` (bawaan 5).
    pub max_failures: u32,
    /// Jendela intensitas restart (bawaan 60 detik).
    pub window: Duration,
    /// Lama berjalan tanpa gagal agar hitungan kegagalan direset (bawaan 60 detik).
    pub stable_after: Duration,
}

impl Default for RestartPolicy {
    fn default() -> Self {
        Self {
            mode: RestartMode::Always,
            initial_delay: Duration::from_millis(100),
            max_delay: Duration::from_secs(30),
            factor: 2,
            max_failures: 5,
            window: Duration::from_secs(60),
            stable_after: Duration::from_secs(60),
        }
    }
}

impl RestartPolicy {
    /// Memeriksa kebijakan.
    ///
    /// # Errors
    ///
    /// [`SupervisorError::RestartPolicyInvalid`] bila jeda awal nol, jeda maksimum di bawah jeda
    /// awal, intensitas (`max_failures`) nol, atau faktor nol.
    pub fn validate(&self) -> Result<(), SupervisorError> {
        if self.initial_delay.is_zero()
            || self.max_delay < self.initial_delay
            || self.max_failures == 0
            || self.factor == 0
        {
            return Err(SupervisorError::RestartPolicyInvalid);
        }
        Ok(())
    }
}

/// Cara sebuah Attempt berakhir.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExitKind {
    /// Kembali dengan `Ok`.
    Finished,
    /// Kembali dengan error.
    Failed,
    /// Panic.
    Panicked,
}

/// Keputusan setelah sebuah Attempt berakhir.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    /// Mulai ulang setelah jeda.
    Restart {
        /// Jeda Backoff.
        after: Duration,
    },
    /// Terlalu sering gagal; jangan dimulai lagi.
    Broken {
        /// Jumlah kegagalan dalam jendela.
        failures_in_window: u32,
    },
    /// Berhenti tanpa restart.
    Stop,
}

impl Decision {
    /// Jeda sebelum Attempt berikutnya bila keputusannya [`Decision::Restart`].
    #[must_use]
    pub const fn restart_after(self) -> Option<Duration> {
        match self {
            Self::Restart { after } => Some(after),
            Self::Broken { .. } | Self::Stop => None,
        }
    }
}

/// Mesin keputusan restart.
#[derive(Debug, Clone)]
pub struct RestartTracker {
    policy: RestartPolicy,
    consecutive: u32,
    recent: VecDeque<Duration>,
}

impl RestartTracker {
    /// Membuat pelacak baru. Kebijakan sebaiknya sudah lolos [`RestartPolicy::validate`].
    #[must_use]
    pub fn new(policy: RestartPolicy) -> Self {
        Self {
            policy,
            consecutive: 0,
            recent: VecDeque::new(),
        }
    }

    /// Memutuskan langkah berikutnya.
    ///
    /// `now` adalah jam monoton sejak runner mulai; `ran_for` adalah lama Attempt berjalan.
    pub fn on_exit(&mut self, kind: ExitKind, now: Duration, ran_for: Duration) -> Decision {
        if kind == ExitKind::Finished && self.policy.mode == RestartMode::OnFailure {
            return Decision::Stop;
        }
        if ran_for >= self.policy.stable_after {
            self.consecutive = 0;
            self.recent.clear();
        }
        self.recent.push_back(now);
        let window = self.policy.window;
        while self
            .recent
            .front()
            .is_some_and(|at| now.saturating_sub(*at) > window)
        {
            self.recent.pop_front();
        }
        let in_window = u32::try_from(self.recent.len()).unwrap_or(u32::MAX);
        if in_window > self.policy.max_failures {
            return Decision::Broken {
                failures_in_window: in_window,
            };
        }
        self.consecutive = self.consecutive.saturating_add(1);
        Decision::Restart {
            after: self.delay_for(self.consecutive),
        }
    }

    /// Jendela intensitas yang dipakai (untuk log).
    pub(crate) const fn window(&self) -> Duration {
        self.policy.window
    }

    /// Jeda untuk kegagalan beruntun ke-`n` (mulai dari 1), jenuh di `max_delay`.
    fn delay_for(&self, n: u32) -> Duration {
        let max = self.policy.max_delay;
        let mut delay = self.policy.initial_delay.min(max);
        for _ in 1..n {
            let next = delay.saturating_mul(self.policy.factor).min(max);
            if next == delay {
                break;
            }
            delay = next;
        }
        delay
    }
}

#[allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).
#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    const fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    fn tracker(mode: RestartMode) -> RestartTracker {
        RestartTracker::new(RestartPolicy {
            mode,
            ..RestartPolicy::default()
        })
    }

    #[test]
    fn restart_after_only_for_restart() {
        assert_eq!(
            Decision::Restart { after: ms(5) }.restart_after(),
            Some(ms(5))
        );
        assert_eq!(Decision::Stop.restart_after(), None);
        assert_eq!(
            Decision::Broken {
                failures_in_window: 6
            }
            .restart_after(),
            None
        );
    }

    #[test]
    fn default_policy_is_valid() {
        assert_eq!(RestartPolicy::default().validate(), Ok(()));
    }

    #[test]
    fn invalid_policies_are_rejected() {
        let ok = RestartPolicy::default();
        let bad = [
            RestartPolicy {
                initial_delay: Duration::ZERO,
                ..ok.clone()
            },
            RestartPolicy {
                max_delay: ms(50),
                ..ok.clone()
            },
            RestartPolicy {
                max_failures: 0,
                ..ok.clone()
            },
            RestartPolicy { factor: 0, ..ok },
        ];
        for policy in bad {
            assert_eq!(
                policy.validate(),
                Err(SupervisorError::RestartPolicyInvalid)
            );
        }
    }

    #[test]
    fn backoff_doubles_then_saturates() {
        let mut t = RestartTracker::new(RestartPolicy {
            max_failures: u32::MAX,
            window: Duration::ZERO,
            ..RestartPolicy::default()
        });
        let delays: Vec<Duration> = (0..12)
            .filter_map(|i| {
                t.on_exit(ExitKind::Failed, Duration::from_secs(i), Duration::ZERO)
                    .restart_after()
            })
            .collect();
        assert_eq!(&delays[..4], &[ms(100), ms(200), ms(400), ms(800)]);
        assert_eq!(delays[11], Duration::from_secs(30));
    }

    #[test]
    fn sixth_failure_in_window_is_broken() {
        let mut t = tracker(RestartMode::Always);
        for i in 0..5 {
            let d = t.on_exit(ExitKind::Failed, Duration::from_secs(i), Duration::ZERO);
            assert!(matches!(d, Decision::Restart { .. }));
        }
        assert_eq!(
            t.on_exit(ExitKind::Panicked, Duration::from_secs(5), Duration::ZERO),
            Decision::Broken {
                failures_in_window: 6
            }
        );
    }

    #[test]
    fn failure_exactly_one_window_apart_still_counts() {
        let mut t = RestartTracker::new(RestartPolicy {
            max_failures: 1,
            ..RestartPolicy::default()
        });
        t.on_exit(ExitKind::Failed, Duration::ZERO, Duration::ZERO);
        let d = t.on_exit(ExitKind::Failed, Duration::from_secs(60), Duration::ZERO);
        assert_eq!(
            d,
            Decision::Broken {
                failures_in_window: 2
            }
        );
        let mut t = RestartTracker::new(RestartPolicy {
            max_failures: 1,
            ..RestartPolicy::default()
        });
        t.on_exit(ExitKind::Failed, Duration::ZERO, Duration::ZERO);
        let d = t.on_exit(
            ExitKind::Failed,
            Duration::from_millis(60_001),
            Duration::ZERO,
        );
        assert!(matches!(d, Decision::Restart { .. }));
    }

    #[test]
    fn spaced_failures_never_break() {
        let mut t = tracker(RestartMode::Always);
        for i in 0..50 {
            let d = t.on_exit(
                ExitKind::Failed,
                Duration::from_secs(i * 61),
                Duration::ZERO,
            );
            assert!(matches!(d, Decision::Restart { .. }));
        }
    }

    #[test]
    fn stable_run_resets_backoff_and_window() {
        let mut t = tracker(RestartMode::Always);
        for i in 0..4 {
            t.on_exit(ExitKind::Failed, Duration::from_secs(i), Duration::ZERO);
        }
        let d = t.on_exit(
            ExitKind::Failed,
            Duration::from_secs(5),
            Duration::from_secs(60),
        );
        assert_eq!(d, Decision::Restart { after: ms(100) });
        assert_eq!(t.recent.len(), 1);
    }

    #[test]
    fn finished_depends_on_mode() {
        let mut on_failure = tracker(RestartMode::OnFailure);
        assert_eq!(
            on_failure.on_exit(ExitKind::Finished, Duration::ZERO, Duration::ZERO),
            Decision::Stop
        );
        let mut always = tracker(RestartMode::Always);
        assert!(matches!(
            always.on_exit(ExitKind::Finished, Duration::ZERO, Duration::ZERO),
            Decision::Restart { .. }
        ));
    }

    #[test]
    fn factor_one_keeps_constant_delay_without_spinning() {
        let t = RestartTracker::new(RestartPolicy {
            factor: 1,
            ..RestartPolicy::default()
        });
        assert_eq!(t.delay_for(u32::MAX), ms(100));
    }

    fn arb_policy() -> impl Strategy<Value = RestartPolicy> {
        (1u64..2000, 0u64..100_000, 1u32..6, 1u32..10, 1u64..120).prop_map(
            |(initial, extra, factor, max_failures, window)| RestartPolicy {
                mode: RestartMode::Always,
                initial_delay: ms(initial),
                max_delay: ms(initial + extra),
                factor,
                max_failures,
                window: Duration::from_secs(window),
                stable_after: Duration::from_secs(60),
            },
        )
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(1000))]

        // P2
        #[test]
        fn p2_backoff_is_monotonic_and_bounded(policy in arb_policy(), n in 1u32..u32::MAX) {
            let t = RestartTracker::new(policy.clone());
            let d = t.delay_for(n);
            prop_assert!(!d.is_zero());
            prop_assert!(d <= policy.max_delay);
            prop_assert!(d >= t.delay_for(n.saturating_sub(1).max(1)));
            if n < 20 {
                let expected = policy
                    .initial_delay
                    .saturating_mul(policy.factor.saturating_pow(n - 1))
                    .min(policy.max_delay);
                prop_assert_eq!(d, expected);
            }
        }

        // P3
        #[test]
        fn p3_broken_iff_more_than_max_in_window(
            policy in arb_policy(),
            gaps in proptest::collection::vec(0u64..200_000, 1..40),
        ) {
            let mut t = RestartTracker::new(policy.clone());
            let mut times: Vec<Duration> = Vec::new();
            let mut now = Duration::ZERO;
            for gap in gaps {
                now += ms(gap);
                times.push(now);
                let expected = times
                    .iter()
                    .filter(|at| now.saturating_sub(**at) <= policy.window)
                    .count();
                let decision = t.on_exit(ExitKind::Failed, now, Duration::ZERO);
                let broken = matches!(decision, Decision::Broken { .. });
                prop_assert_eq!(broken, expected > policy.max_failures as usize);
                if broken {
                    break;
                }
            }
        }

        // P3 (bagian kedua)
        #[test]
        fn p3_wide_gaps_never_break(policy in arb_policy(), count in 1usize..60) {
            let mut t = RestartTracker::new(policy.clone());
            for i in 0..count {
                let now = (policy.window + ms(1)) * u32::try_from(i).unwrap_or(0);
                let d = t.on_exit(ExitKind::Failed, now, Duration::ZERO);
                let restarted = matches!(d, Decision::Restart { .. });
                prop_assert!(restarted);
            }
        }

        // P4
        #[test]
        fn p4_stable_run_resets(policy in arb_policy(), failures in 0usize..5, extra in 0u64..1000) {
            let mut t = RestartTracker::new(policy.clone());
            for i in 0..failures {
                t.on_exit(ExitKind::Failed, Duration::from_millis(i as u64), Duration::ZERO);
            }
            let ran = policy.stable_after + ms(extra);
            let d = t.on_exit(ExitKind::Panicked, ms(10_000), ran);
            prop_assert_eq!(d, Decision::Restart { after: policy.initial_delay });
            prop_assert_eq!(t.recent.len(), 1);
        }

        // P5
        #[test]
        fn p5_mode_semantics(
            policy in arb_policy(),
            events in proptest::collection::vec((0u8..3, 0u64..5000, 0u64..100_000), 1..40),
        ) {
            let mut always = RestartTracker::new(policy.clone());
            let mut on_failure = RestartTracker::new(RestartPolicy {
                mode: RestartMode::OnFailure,
                ..policy
            });
            let mut now = Duration::ZERO;
            for (kind, gap, ran) in events {
                now += ms(gap);
                let kind = match kind {
                    0 => ExitKind::Finished,
                    1 => ExitKind::Failed,
                    _ => ExitKind::Panicked,
                };
                let a = always.on_exit(kind, now, ms(ran));
                prop_assert!(!matches!(a, Decision::Stop));
                if kind == ExitKind::Finished {
                    prop_assert_eq!(on_failure.on_exit(kind, now, ms(ran)), Decision::Stop);
                }
            }
        }
    }
}
