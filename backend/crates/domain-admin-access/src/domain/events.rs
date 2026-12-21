//! Payload event akses admin dan penyamaran data pribadi (SPEC-006 Data Models, Requirement 11).
//!
//! Semua event `version = 1`, produsen "Akses admin", konsumen "Audit". Payload tidak pernah
//! memuat kata sandi, hash, token, rahasia, atau kode (Requirement 11.3).

use std::net::IpAddr;

use outbox::{Actor, NewEvent, OutboxError};
use serde_json::{Value, json};
use shared_kernel::{AdminUserId, Clock};

use crate::domain::role::Role;

/// Panjang maksimum agen pengguna yang dicatat (karakter).
pub const USER_AGENT_MAX: usize = 200;

/// Alasan kegagalan masuk (kode di payload `AdminGagalMasuk`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailReason {
    /// Kata sandi salah.
    BadPassword,
    /// Kode TOTP salah.
    BadCode,
    /// Akun atau IP sedang terkunci.
    Locked,
    /// Email tidak terdaftar.
    UnknownAccount,
    /// Akun dinonaktifkan.
    Inactive,
}

impl FailReason {
    /// Kode teks di payload.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::BadPassword => "bad_password",
            Self::BadCode => "bad_code",
            Self::Locked => "locked",
            Self::UnknownAccount => "unknown_account",
            Self::Inactive => "inactive",
        }
    }
}

/// Siapa yang mengganti kata sandi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PasswordChangeBy {
    /// Pemilik akun sendiri.
    SelfService,
    /// Pemilik lain atau pemilik platform mereset.
    OwnerReset,
}

/// Tindakan pada 2FA.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TotpAction {
    /// Pendaftaran terkonfirmasi.
    Enrolled,
    /// Direset.
    Reset,
}

/// Perubahan akun yang dicatat di `AdminDiubah`; tanpa rahasia.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChangeSummary {
    /// Peran baru bila berubah.
    pub role: Option<Role>,
    /// Status aktif baru bila berubah.
    pub active: Option<bool>,
    /// Nama berubah (nilainya tidak dicatat).
    pub name_changed: bool,
}

/// Tujuh event akses admin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdminEvent {
    /// Login penuh berhasil.
    Masuk {
        /// Akun.
        admin: AdminUserId,
        /// IP tersamar.
        ip_masked: String,
        /// Agen pengguna (dipangkas).
        user_agent: String,
    },
    /// Percobaan masuk gagal.
    GagalMasuk {
        /// Email tersamar.
        email_masked: String,
        /// IP tersamar.
        ip_masked: String,
        /// Agen pengguna (dipangkas).
        user_agent: String,
        /// Alasan.
        reason: FailReason,
    },
    /// Logout.
    Keluar {
        /// Akun.
        admin: AdminUserId,
    },
    /// Akun dibuat.
    Dibuat {
        /// Pelaku; `None` untuk CLI (aktor sistem).
        actor: Option<AdminUserId>,
        /// Akun baru.
        admin: AdminUserId,
        /// Email tersamar.
        email_masked: String,
        /// Peran awal.
        role: Role,
    },
    /// Peran, status, atau nama berubah.
    Diubah {
        /// Pelaku.
        actor: AdminUserId,
        /// Akun yang diubah.
        admin: AdminUserId,
        /// Ringkasan perubahan.
        changes: ChangeSummary,
    },
    /// Kata sandi diganti.
    KataSandiDiubah {
        /// Pelaku (akun sendiri atau pemilik yang mereset).
        actor: AdminUserId,
        /// Akun yang kata sandinya berubah.
        admin: AdminUserId,
        /// Cara penggantian.
        by: PasswordChangeBy,
    },
    /// 2FA didaftarkan atau direset.
    TotpDiubah {
        /// Pelaku; `None` bila dilakukan sistem.
        actor: Option<AdminUserId>,
        /// Akun yang 2FA-nya berubah.
        admin: AdminUserId,
        /// Tindakan.
        action: TotpAction,
    },
}

impl AdminEvent {
    /// Nama jenis event di katalog.
    #[must_use]
    pub const fn event_type(&self) -> &'static str {
        match self {
            Self::Masuk { .. } => "AdminMasuk",
            Self::GagalMasuk { .. } => "AdminGagalMasuk",
            Self::Keluar { .. } => "AdminKeluar",
            Self::Dibuat { .. } => "AdminDibuat",
            Self::Diubah { .. } => "AdminDiubah",
            Self::KataSandiDiubah { .. } => "AdminKataSandiDiubah",
            Self::TotpDiubah { .. } => "AdminTotpDiubah",
        }
    }

    /// Pelaku event.
    #[must_use]
    pub fn actor(&self) -> Actor {
        match self {
            Self::Masuk { admin, .. } | Self::Keluar { admin } => Actor::admin(*admin),
            Self::GagalMasuk { .. } => Actor::system(),
            Self::Dibuat { actor, .. } | Self::TotpDiubah { actor, .. } => {
                actor.map_or_else(Actor::system, Actor::admin)
            }
            Self::Diubah { actor, .. } | Self::KataSandiDiubah { actor, .. } => {
                Actor::admin(*actor)
            }
        }
    }

    /// Payload JSON sesuai katalog event.
    #[must_use]
    pub fn payload(&self) -> Value {
        match self {
            Self::Masuk {
                admin,
                ip_masked,
                user_agent,
            } => json!({
                "admin_id": admin.to_string(),
                "ip_masked": ip_masked,
                "user_agent": user_agent,
            }),
            Self::GagalMasuk {
                email_masked,
                ip_masked,
                user_agent,
                reason,
            } => json!({
                "email_masked": email_masked,
                "ip_masked": ip_masked,
                "user_agent": user_agent,
                "reason": reason.code(),
            }),
            Self::Keluar { admin } => json!({ "admin_id": admin.to_string() }),
            Self::Dibuat {
                admin,
                email_masked,
                role,
                ..
            } => json!({
                "admin_id": admin.to_string(),
                "email_masked": email_masked,
                "role": role.as_str(),
            }),
            Self::Diubah { admin, changes, .. } => {
                let mut summary = serde_json::Map::new();
                if let Some(role) = changes.role {
                    summary.insert("role".into(), json!(role.as_str()));
                }
                if let Some(active) = changes.active {
                    summary.insert("active".into(), json!(active));
                }
                if changes.name_changed {
                    summary.insert("name_changed".into(), json!(true));
                }
                json!({ "admin_id": admin.to_string(), "changes": Value::Object(summary) })
            }
            Self::KataSandiDiubah { admin, by, .. } => json!({
                "admin_id": admin.to_string(),
                "by": match by {
                    PasswordChangeBy::SelfService => "self",
                    PasswordChangeBy::OwnerReset => "owner_reset",
                },
            }),
            Self::TotpDiubah { admin, action, .. } => json!({
                "admin_id": admin.to_string(),
                "action": match action {
                    TotpAction::Enrolled => "enrolled",
                    TotpAction::Reset => "reset",
                },
            }),
        }
    }

    /// Membangun event outbox (versi 1) dengan waktu dari `clock`.
    ///
    /// # Errors
    ///
    /// [`OutboxError`] bila amplop tidak lolos validasi outbox (tidak terjadi untuk payload ini).
    pub fn to_new_event(&self, clock: &dyn Clock) -> Result<NewEvent, OutboxError> {
        NewEvent::new(clock, self.event_type(), 1, self.actor(), self.payload())
    }
}

/// Menyamarkan email: huruf pertama bagian lokal, `***`, lalu domain (mis. `n***@contoh.com`).
/// Teks tanpa `@` menjadi `***`.
#[must_use]
pub fn mask_email(email: &str) -> String {
    let trimmed = email.trim();
    match trimmed.rsplit_once('@') {
        Some((local, domain)) => {
            let head: String = local.chars().next().map_or_else(String::new, String::from);
            let domain: String = domain.chars().take(100).collect();
            format!("{head}***@{domain}")
        }
        None => "***".to_owned(),
    }
}

/// Menyamarkan IP: IPv4 tanpa oktet terakhir (dinolkan), IPv6 hanya 48 bit pertama.
#[must_use]
pub fn mask_ip(ip: IpAddr) -> String {
    match ip {
        IpAddr::V4(v4) => {
            let [a, b, c, _] = v4.octets();
            format!("{a}.{b}.{c}.0")
        }
        IpAddr::V6(v6) => {
            let mut segments = v6.segments();
            for segment in segments.iter_mut().skip(3) {
                *segment = 0;
            }
            std::net::Ipv6Addr::from(segments).to_string()
        }
    }
}

/// Memangkas agen pengguna ke [`USER_AGENT_MAX`] karakter dan membuang karakter kontrol.
#[must_use]
pub fn clip_user_agent(raw: &str) -> String {
    raw.chars()
        .filter(|c| !c.is_control())
        .take(USER_AGENT_MAX)
        .collect()
}

#[allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).
#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use shared_kernel::ManualClock;

    fn all_events() -> Vec<AdminEvent> {
        let (a, b) = (AdminUserId::new(), AdminUserId::new());
        vec![
            AdminEvent::Masuk {
                admin: a,
                ip_masked: "203.0.113.0".into(),
                user_agent: "UA".into(),
            },
            AdminEvent::GagalMasuk {
                email_masked: "n***@contoh.com".into(),
                ip_masked: "203.0.113.0".into(),
                user_agent: "UA".into(),
                reason: FailReason::BadPassword,
            },
            AdminEvent::Keluar { admin: a },
            AdminEvent::Dibuat {
                actor: Some(a),
                admin: b,
                email_masked: "n***@contoh.com".into(),
                role: Role::Staff,
            },
            AdminEvent::Dibuat {
                actor: None,
                admin: b,
                email_masked: "n***@contoh.com".into(),
                role: Role::Owner,
            },
            AdminEvent::Diubah {
                actor: a,
                admin: b,
                changes: ChangeSummary {
                    role: Some(Role::Admin),
                    active: Some(false),
                    name_changed: true,
                },
            },
            AdminEvent::KataSandiDiubah {
                actor: a,
                admin: a,
                by: PasswordChangeBy::SelfService,
            },
            AdminEvent::KataSandiDiubah {
                actor: a,
                admin: b,
                by: PasswordChangeBy::OwnerReset,
            },
            AdminEvent::TotpDiubah {
                actor: Some(a),
                admin: b,
                action: TotpAction::Reset,
            },
            AdminEvent::TotpDiubah {
                actor: None,
                admin: b,
                action: TotpAction::Enrolled,
            },
        ]
    }

    #[test]
    fn every_event_is_a_valid_outbox_envelope_with_version_one() {
        let clock = ManualClock::at(time::OffsetDateTime::UNIX_EPOCH);
        for event in all_events() {
            assert!(event.to_new_event(&clock).is_ok(), "{event:?}");
        }
    }

    #[test]
    fn event_types_are_the_seven_catalog_names() {
        let mut names: Vec<_> = all_events().iter().map(AdminEvent::event_type).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(
            names,
            [
                "AdminDibuat",
                "AdminDiubah",
                "AdminGagalMasuk",
                "AdminKataSandiDiubah",
                "AdminKeluar",
                "AdminMasuk",
                "AdminTotpDiubah"
            ]
        );
    }

    #[test]
    fn actors_follow_the_catalog() {
        let events = all_events();
        assert_eq!(events[1].actor(), Actor::system());
        assert_eq!(events[4].actor(), Actor::system());
        assert_ne!(events[3].actor(), Actor::system());
        assert_eq!(events[9].actor(), Actor::system());
    }

    #[test]
    fn payloads_match_the_catalog_shapes() {
        let events = all_events();
        let failed = events[1].payload();
        assert_eq!(failed["reason"], "bad_password");
        assert_eq!(failed["email_masked"], "n***@contoh.com");
        let changed = events[5].payload();
        assert_eq!(changed["changes"]["role"], "admin");
        assert_eq!(changed["changes"]["active"], false);
        assert_eq!(changed["changes"]["name_changed"], true);
        assert_eq!(events[7].payload()["by"], "owner_reset");
        assert_eq!(events[6].payload()["by"], "self");
        assert_eq!(events[8].payload()["action"], "reset");
        assert_eq!(events[9].payload()["action"], "enrolled");
        assert_eq!(events[3].payload()["role"], "staff");
    }

    #[test]
    fn fail_reasons_are_the_five_codes() {
        let codes: Vec<_> = [
            FailReason::BadPassword,
            FailReason::BadCode,
            FailReason::Locked,
            FailReason::UnknownAccount,
            FailReason::Inactive,
        ]
        .iter()
        .map(|r| r.code())
        .collect();
        assert_eq!(
            codes,
            [
                "bad_password",
                "bad_code",
                "locked",
                "unknown_account",
                "inactive"
            ]
        );
    }

    #[test]
    fn masking_helpers() {
        assert_eq!(mask_email("nana@contoh.com"), "n***@contoh.com");
        assert_eq!(mask_email(""), "***");
        assert_eq!(mask_email("@contoh.com"), "***@contoh.com");
        assert_eq!(mask_email("tanpa-at"), "***");
        assert_eq!(mask_ip("203.0.113.77".parse().unwrap()), "203.0.113.0");
        assert_eq!(
            mask_ip("2001:db8:1:2:3:4:5:6".parse().unwrap()),
            "2001:db8:1::"
        );
        assert_eq!(clip_user_agent(&"a".repeat(300)).chars().count(), 200);
        assert_eq!(clip_user_agent("a\nb\u{0}c"), "abc");
    }

    proptest! {
        // P10 sisi murni (penyamaran): email penuh tidak pernah muncul di keluaran, kecuali pendek.
        #[test]
        fn masked_email_hides_the_local_part(local in "[a-z]{4,12}", domain in "[a-z]{2,8}\\.com") {
            let masked = mask_email(&format!("{local}@{domain}"));
            let suffix = format!("@{domain}");
            prop_assert!(!masked.contains(&local));
            prop_assert!(masked.ends_with(&suffix));
        }

        #[test]
        fn clipped_user_agent_never_exceeds_the_limit(raw in "\\PC{0,500}") {
            prop_assert!(clip_user_agent(&raw).chars().count() <= USER_AGENT_MAX);
        }
    }
}
