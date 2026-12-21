//! Akun admin dan invariannya (SPEC-006 C8, Requirement 9). Murni.

use shared_kernel::{AdminUserId, FieldError, Timestamp, ValidationError};
use unicode_normalization::UnicodeNormalization;

use crate::domain::role::Role;
use crate::domain::throttle::normalize_email;
use crate::error::AccessError;

/// Panjang email: 3 sampai 254 karakter (CHECK database).
const EMAIL_LEN: std::ops::RangeInclusive<usize> = 3..=254;
/// Panjang nama: 1 sampai 100 karakter (CHECK database).
const NAME_LEN: std::ops::RangeInclusive<usize> = 1..=100;
/// Kode error validasi masukan akun.
const INVALID: &str = "ADMIN_INVALID";

/// Status 2FA sebuah akun.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TotpState {
    /// Belum mendaftar.
    None,
    /// Rahasia dibuat tetapi belum dikonfirmasi dengan kode.
    Pending,
    /// Terkonfirmasi dan dipakai untuk login.
    Active,
}

impl TotpState {
    /// Nilai teks di kolom `totp_state`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Pending => "pending",
            Self::Active => "active",
        }
    }

    /// Kebalikan [`TotpState::as_str`].
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "none" => Some(Self::None),
            "pending" => Some(Self::Pending),
            "active" => Some(Self::Active),
            _ => None,
        }
    }
}

/// Akun admin sebagaimana dilihat domain. Tidak memuat hash kata sandi atau rahasia TOTP.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdminUser {
    id: AdminUserId,
    email: String,
    name: String,
    role: Role,
    active: bool,
    must_change_password: bool,
    totp: TotpState,
    created_at: Timestamp,
}

impl AdminUser {
    /// Membangun dari kolom database.
    #[must_use]
    #[allow(clippy::too_many_arguments)]
    pub fn from_parts(
        id: AdminUserId,
        email: String,
        name: String,
        role: Role,
        active: bool,
        must_change_password: bool,
        totp: TotpState,
        created_at: Timestamp,
    ) -> Self {
        Self {
            id,
            email,
            name,
            role,
            active,
            must_change_password,
            totp,
            created_at,
        }
    }

    /// Id akun.
    #[must_use]
    pub fn id(&self) -> AdminUserId {
        self.id
    }

    /// Email (huruf kecil).
    #[must_use]
    pub fn email(&self) -> &str {
        &self.email
    }

    /// Nama tampilan.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Peran.
    #[must_use]
    pub fn role(&self) -> Role {
        self.role
    }

    /// Akun aktif (belum dinonaktifkan).
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.active
    }

    /// Wajib mengganti kata sandi.
    #[must_use]
    pub fn must_change_password(&self) -> bool {
        self.must_change_password
    }

    /// Status 2FA.
    #[must_use]
    pub fn totp(&self) -> TotpState {
        self.totp
    }

    /// Waktu akun dibuat.
    #[must_use]
    pub fn created_at(&self) -> Timestamp {
        self.created_at
    }
}

/// Perubahan yang diminta pada sebuah akun; `None` berarti tidak diubah.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Change {
    /// Nama baru.
    pub name: Option<String>,
    /// Peran baru.
    pub role: Option<Role>,
    /// Status aktif baru.
    pub active: Option<bool>,
}

/// Memeriksa perubahan terhadap invarian akun (Requirement 9.5, 9.6).
///
/// `active_owners` adalah jumlah Pemilik aktif sebelum perubahan, dihitung dalam transaksi yang
/// sama dengan penguncian baris Pemilik.
///
/// # Errors
///
/// - [`AccessError::SelfChangeForbidden`] bila `actor` mengubah peran atau status aktif akunnya
///   sendiri menjadi nilai yang berbeda;
/// - [`AccessError::LastOwner`] bila perubahan membuat jumlah Pemilik aktif menjadi nol.
pub fn validate_change(
    active_owners: usize,
    target: &AdminUser,
    change: &Change,
    actor: AdminUserId,
) -> Result<(), AccessError> {
    let role_changes = change.role.is_some_and(|role| role != target.role);
    let active_changes = change.active.is_some_and(|active| active != target.active);
    if actor == target.id && (role_changes || active_changes) {
        return Err(AccessError::SelfChangeForbidden);
    }
    let was_active_owner = target.active && target.role == Role::Owner;
    let stays_active_owner =
        change.active.unwrap_or(target.active) && change.role.unwrap_or(target.role) == Role::Owner;
    if was_active_owner && !stays_active_owner && active_owners <= 1 {
        return Err(AccessError::LastOwner);
    }
    Ok(())
}

/// Menormalkan dan memeriksa email: tepat satu `@`, bagian lokal dan domain tidak kosong, tanpa
/// spasi atau karakter kontrol, 3–254 karakter.
///
/// # Errors
///
/// [`AccessError::Invalid`] dengan kolom `email`.
pub fn validate_email(raw: &str) -> Result<String, AccessError> {
    let email = normalize_email(raw);
    let mut parts = email.split('@');
    let (local, domain, extra) = (parts.next(), parts.next(), parts.next());
    let shape_ok = matches!((local, domain, extra), (Some(l), Some(d), None) if !l.is_empty() && d.contains('.') && !d.starts_with('.') && !d.ends_with('.'));
    let chars_ok = !email.chars().any(|c| c.is_whitespace() || c.is_control());
    let length_ok = EMAIL_LEN.contains(&email.chars().count());
    if shape_ok && chars_ok && length_ok {
        Ok(email)
    } else {
        Err(invalid("email", "INVALID_FORMAT"))
    }
}

/// Memeriksa nama tampilan: 1–100 karakter setelah dipangkas dan dinormalkan NFKC.
///
/// # Errors
///
/// [`AccessError::Invalid`] dengan kolom `name`.
pub fn validate_name(raw: &str) -> Result<String, AccessError> {
    let name: String = raw.nfkc().collect::<String>().trim().to_owned();
    if NAME_LEN.contains(&name.chars().count()) && !name.chars().any(char::is_control) {
        Ok(name)
    } else {
        Err(invalid("name", "INVALID_LENGTH"))
    }
}

fn invalid(field: &'static str, code: &'static str) -> AccessError {
    AccessError::Invalid(ValidationError::new(
        INVALID,
        vec![FieldError { field, code }],
    ))
}

#[allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).
#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn user(role: Role, active: bool) -> AdminUser {
        AdminUser::from_parts(
            AdminUserId::new(),
            "u@contoh.com".into(),
            "U".into(),
            role,
            active,
            false,
            TotpState::Active,
            time::OffsetDateTime::UNIX_EPOCH,
        )
    }

    #[test]
    fn totp_state_roundtrips() {
        for state in [TotpState::None, TotpState::Pending, TotpState::Active] {
            assert_eq!(TotpState::parse(state.as_str()), Some(state));
        }
        assert_eq!(TotpState::parse("x"), None);
    }

    #[test]
    fn accessors_expose_the_parts_but_no_secrets() {
        let target = user(Role::Admin, true);
        assert_eq!(target.email(), "u@contoh.com");
        assert_eq!(target.name(), "U");
        assert_eq!(target.role(), Role::Admin);
        assert!(target.is_active() && !target.must_change_password());
        assert_eq!(target.totp(), TotpState::Active);
        assert_eq!(target.created_at(), time::OffsetDateTime::UNIX_EPOCH);
        assert!(
            !format!("{target:?}")
                .to_lowercase()
                .contains("password_hash")
        );
    }

    #[test]
    fn the_last_owner_cannot_be_demoted_or_deactivated_by_someone_else() {
        let owner = user(Role::Owner, true);
        let other = AdminUserId::new();
        let demote = Change {
            role: Some(Role::Admin),
            ..Change::default()
        };
        let deactivate = Change {
            active: Some(false),
            ..Change::default()
        };
        assert_eq!(
            validate_change(1, &owner, &demote, other),
            Err(AccessError::LastOwner)
        );
        assert_eq!(
            validate_change(1, &owner, &deactivate, other),
            Err(AccessError::LastOwner)
        );
        assert_eq!(validate_change(2, &owner, &demote, other), Ok(()));
        assert_eq!(validate_change(2, &owner, &deactivate, other), Ok(()));
    }

    #[test]
    fn changing_yourself_is_forbidden_but_a_no_op_is_fine() {
        let owner = user(Role::Owner, true);
        let me = owner.id();
        let demote = Change {
            role: Some(Role::Admin),
            ..Change::default()
        };
        let deactivate = Change {
            active: Some(false),
            ..Change::default()
        };
        let same = Change {
            role: Some(Role::Owner),
            active: Some(true),
            name: Some("Baru".into()),
        };
        assert_eq!(
            validate_change(5, &owner, &demote, me),
            Err(AccessError::SelfChangeForbidden)
        );
        assert_eq!(
            validate_change(5, &owner, &deactivate, me),
            Err(AccessError::SelfChangeForbidden)
        );
        assert_eq!(validate_change(5, &owner, &same, me), Ok(()));
    }

    #[test]
    fn non_owners_and_inactive_owners_do_not_count() {
        let admin = user(Role::Admin, true);
        let inactive_owner = user(Role::Owner, false);
        let deactivate = Change {
            active: Some(false),
            ..Change::default()
        };
        let promote = Change {
            role: Some(Role::Owner),
            ..Change::default()
        };
        let other = AdminUserId::new();
        assert_eq!(validate_change(1, &admin, &deactivate, other), Ok(()));
        assert_eq!(
            validate_change(0, &inactive_owner, &deactivate, other),
            Ok(())
        );
        assert_eq!(validate_change(1, &admin, &promote, other), Ok(()));
        // Pemilik yang dinonaktifkan sekaligus diturunkan: tetap melanggar bila terakhir.
        let owner = user(Role::Owner, true);
        let both = Change {
            role: Some(Role::Staff),
            active: Some(false),
            name: None,
        };
        assert_eq!(
            validate_change(1, &owner, &both, other),
            Err(AccessError::LastOwner)
        );
    }

    #[test]
    fn email_validation_normalizes_and_rejects_bad_shapes() {
        assert_eq!(
            validate_email("  Siti@Contoh.COM ").unwrap(),
            "siti@contoh.com"
        );
        for bad in [
            "",
            "a",
            "a@b",
            "@contoh.com",
            "a@@contoh.com",
            "a b@contoh.com",
            "a@contoh.",
            "a@.com",
            &format!("{}@contoh.com", "a".repeat(250)),
        ] {
            assert!(validate_email(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn name_validation_trims_and_bounds() {
        assert_eq!(validate_name("  Siti  ").unwrap(), "Siti");
        assert!(validate_name("   ").is_err());
        assert!(validate_name(&"n".repeat(101)).is_err());
        assert!(validate_name(&"n".repeat(100)).is_ok());
        assert!(validate_name("a\u{0007}b").is_err());
    }

    fn role_strategy() -> impl Strategy<Value = Role> {
        prop::sample::select(Role::ALL.to_vec())
    }

    proptest! {
        // P10 (sisi murni): urutan operasi acak oleh aktor acak; Pemilik aktif tidak pernah nol
        // dan tidak ada perubahan diri sendiri yang lolos.
        #[test]
        fn p10_active_owners_never_reach_zero(
            roles in proptest::collection::vec((role_strategy(), any::<bool>()), 1..8),
            ops in proptest::collection::vec(
                (0_usize..8, 0_usize..8, proptest::option::of(role_strategy()), proptest::option::of(any::<bool>())),
                0..60,
            ),
        ) {
            let mut accounts: Vec<AdminUser> = roles
                .iter()
                .map(|(role, active)| user(*role, *active))
                .collect();
            let mut owners = accounts.iter().filter(|a| a.is_active() && a.role() == Role::Owner).count();
            let started_with_owner = owners >= 1;
            for (actor_index, target_index, role, active) in ops {
                let actor = accounts[actor_index % accounts.len()].id();
                let target_at = target_index % accounts.len();
                let change = Change { name: None, role, active };
                let target = accounts[target_at].clone();
                let outcome = validate_change(owners, &target, &change, actor);
                if actor == target.id() {
                    let differs = role.is_some_and(|r| r != target.role()) || active.is_some_and(|a| a != target.is_active());
                    if differs {
                        prop_assert!(matches!(outcome, Err(AccessError::SelfChangeForbidden)));
                    }
                }
                if outcome.is_ok() {
                    let updated = AdminUser::from_parts(
                        target.id(), target.email().to_owned(), target.name().to_owned(),
                        role.unwrap_or(target.role()), active.unwrap_or(target.is_active()),
                        false, TotpState::None, target.created_at(),
                    );
                    let was = target.is_active() && target.role() == Role::Owner;
                    let will = updated.is_active() && updated.role() == Role::Owner;
                    owners = owners + usize::from(will) - usize::from(was);
                    accounts[target_at] = updated;
                    prop_assert!(!started_with_owner || owners >= 1);
                }
            }
        }
    }
}
