//! Peran, izin, dan Principal (SPEC-006 C1, Requirement 2).

use shared_kernel::AdminUserId;

use crate::error::AccessError;

/// Peran admin: tepat tiga nilai tetap (Requirement 2.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Role {
    /// Pemilik toko: semua izin.
    Owner,
    /// Admin: mengelola semuanya kecuali pengguna, audit, dan pengaturan toko.
    Admin,
    /// Staf: hanya melihat dan memproses pesanan.
    Staff,
}

impl Role {
    /// Semua peran, dari yang paling berizin.
    pub const ALL: [Role; 3] = [Role::Owner, Role::Admin, Role::Staff];

    /// Nilai teks yang disimpan di kolom `role` dan dipakai di API.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Owner => "owner",
            Self::Admin => "admin",
            Self::Staff => "staff",
        }
    }

    /// Kebalikan [`Role::as_str`]; `None` untuk nilai tak dikenal.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "owner" => Some(Self::Owner),
            "admin" => Some(Self::Admin),
            "staff" => Some(Self::Staff),
            _ => None,
        }
    }
}

/// Izin granular yang dibutuhkan sebuah rute admin.
///
/// Menambah izin baru mewajibkan mengubah [`permissions_of`] di crate ini, sehingga setiap
/// penambahan selalu ditinjau (design C1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[non_exhaustive]
pub enum Permission {
    /// Melihat pesanan.
    OrdersRead,
    /// Memproses pesanan (isi ongkir, kirim, selesai).
    OrdersProcess,
    /// Mengonfirmasi atau menolak bukti bayar (BR-005).
    OrdersConfirmPayment,
    /// Membatalkan pesanan.
    OrdersCancel,
    /// Melihat produk.
    ProductsRead,
    /// Menambah, mengubah, menghapus produk dan stok.
    ProductsWrite,
    /// Melihat daftar pelanggan.
    CustomersRead,
    /// Melihat kupon.
    CouponsRead,
    /// Mengelola kupon.
    CouponsWrite,
    /// Melihat dasbor.
    DashboardRead,
    /// Melihat laporan.
    ReportsRead,
    /// Mengatur tarif ongkir.
    SettingsShipping,
    /// Mengatur profil toko.
    SettingsStore,
    /// Mengatur tema.
    SettingsTheme,
    /// Mengatur rekening pembayaran.
    SettingsPayment,
    /// Mengatur SMTP.
    SettingsSmtp,
    /// Mengelola pengguna admin.
    UsersManage,
    /// Membaca log audit.
    AuditRead,
}

impl Permission {
    /// Semua izin, tepat sekali masing-masing.
    pub const ALL: &'static [Permission] = &[
        Self::OrdersRead,
        Self::OrdersProcess,
        Self::OrdersConfirmPayment,
        Self::OrdersCancel,
        Self::ProductsRead,
        Self::ProductsWrite,
        Self::CustomersRead,
        Self::CouponsRead,
        Self::CouponsWrite,
        Self::DashboardRead,
        Self::ReportsRead,
        Self::SettingsShipping,
        Self::SettingsStore,
        Self::SettingsTheme,
        Self::SettingsPayment,
        Self::SettingsSmtp,
        Self::UsersManage,
        Self::AuditRead,
    ];

    /// Nama stabil izin; dipakai di `OpenAPI` (`x-permission`) dan respons `GET /admin/me`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::OrdersRead => "orders.read",
            Self::OrdersProcess => "orders.process",
            Self::OrdersConfirmPayment => "orders.confirm_payment",
            Self::OrdersCancel => "orders.cancel",
            Self::ProductsRead => "products.read",
            Self::ProductsWrite => "products.write",
            Self::CustomersRead => "customers.read",
            Self::CouponsRead => "coupons.read",
            Self::CouponsWrite => "coupons.write",
            Self::DashboardRead => "dashboard.read",
            Self::ReportsRead => "reports.read",
            Self::SettingsShipping => "settings.shipping",
            Self::SettingsStore => "settings.store",
            Self::SettingsTheme => "settings.theme",
            Self::SettingsPayment => "settings.payment",
            Self::SettingsSmtp => "settings.smtp",
            Self::UsersManage => "users.manage",
            Self::AuditRead => "audit.read",
        }
    }

    /// Kebalikan [`Permission::name`]; `None` untuk nama tak dikenal.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|p| p.name() == name)
    }
}

const STAFF: &[Permission] = &[
    Permission::OrdersRead,
    Permission::OrdersProcess,
    Permission::ProductsRead,
    Permission::CustomersRead,
    Permission::DashboardRead,
];

const ADMIN: &[Permission] = &[
    Permission::OrdersRead,
    Permission::OrdersProcess,
    Permission::OrdersConfirmPayment,
    Permission::OrdersCancel,
    Permission::ProductsRead,
    Permission::ProductsWrite,
    Permission::CustomersRead,
    Permission::CouponsRead,
    Permission::CouponsWrite,
    Permission::DashboardRead,
    Permission::ReportsRead,
    Permission::SettingsShipping,
];

/// Matriks izin: satu-satunya tempat peran dipetakan ke izin (Requirement 2.2). Total atas
/// [`Role`]; `Owner` memiliki semua [`Permission::ALL`].
#[must_use]
pub fn permissions_of(role: Role) -> &'static [Permission] {
    match role {
        Role::Owner => Permission::ALL,
        Role::Admin => ADMIN,
        Role::Staff => STAFF,
    }
}

/// Admin yang sudah terautentikasi pada sebuah permintaan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Principal {
    /// Id akun.
    pub id: AdminUserId,
    /// Nama tampilan.
    pub name: String,
    /// Email (huruf kecil).
    pub email: String,
    /// Peran saat ini (dibaca dari database pada setiap permintaan).
    pub role: Role,
    /// Wajib mengganti kata sandi sebelum memakai rute lain (Requirement 10.2).
    pub must_change_password: bool,
}

/// Memeriksa apakah `principal` memiliki `permission` (Requirement 2.6).
///
/// # Errors
///
/// [`AccessError::Forbidden`] (`FORBIDDEN`) bila peran Principal tidak memiliki izin itu.
pub fn authorize(principal: &Principal, permission: Permission) -> Result<(), AccessError> {
    if permissions_of(principal.role).contains(&permission) {
        Ok(())
    } else {
        Err(AccessError::Forbidden)
    }
}

#[allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).
#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use std::collections::BTreeSet;

    fn principal(role: Role) -> Principal {
        Principal {
            id: AdminUserId::new(),
            name: "N".into(),
            email: "n@contoh.com".into(),
            role,
            must_change_password: false,
        }
    }

    fn set(role: Role) -> BTreeSet<Permission> {
        permissions_of(role).iter().copied().collect()
    }

    /// Tabel persis seperti di design C1 (✓ Pemilik, Admin, Staf).
    const MATRIX: &[(Permission, bool, bool, bool)] = &[
        (Permission::OrdersRead, true, true, true),
        (Permission::OrdersProcess, true, true, true),
        (Permission::OrdersConfirmPayment, true, true, false),
        (Permission::OrdersCancel, true, true, false),
        (Permission::ProductsRead, true, true, true),
        (Permission::ProductsWrite, true, true, false),
        (Permission::CustomersRead, true, true, true),
        (Permission::CouponsRead, true, true, false),
        (Permission::CouponsWrite, true, true, false),
        (Permission::DashboardRead, true, true, true),
        (Permission::ReportsRead, true, true, false),
        (Permission::SettingsShipping, true, true, false),
        (Permission::SettingsStore, true, false, false),
        (Permission::SettingsTheme, true, false, false),
        (Permission::SettingsPayment, true, false, false),
        (Permission::SettingsSmtp, true, false, false),
        (Permission::UsersManage, true, false, false),
        (Permission::AuditRead, true, false, false),
    ];

    #[test]
    fn p1_matrix_equals_the_design_table() {
        assert_eq!(MATRIX.len(), Permission::ALL.len());
        for (permission, owner, admin, staff) in MATRIX {
            assert_eq!(
                set(Role::Owner).contains(permission),
                *owner,
                "{permission:?}"
            );
            assert_eq!(
                set(Role::Admin).contains(permission),
                *admin,
                "{permission:?}"
            );
            assert_eq!(
                set(Role::Staff).contains(permission),
                *staff,
                "{permission:?}"
            );
        }
    }

    #[test]
    fn p1_roles_are_nested_and_owner_has_everything() {
        let all: BTreeSet<_> = Permission::ALL.iter().copied().collect();
        assert_eq!(all.len(), Permission::ALL.len(), "tanpa duplikat");
        assert_eq!(set(Role::Owner), all);
        assert!(set(Role::Staff).is_subset(&set(Role::Admin)));
        assert!(set(Role::Admin).is_subset(&set(Role::Owner)));
        assert!(set(Role::Staff).len() < set(Role::Admin).len());
        assert!(set(Role::Admin).len() < set(Role::Owner).len());
    }

    #[test]
    fn staff_and_admin_lack_the_forbidden_permissions() {
        for permission in [
            Permission::OrdersConfirmPayment,
            Permission::OrdersCancel,
            Permission::UsersManage,
            Permission::AuditRead,
            Permission::SettingsShipping,
            Permission::SettingsStore,
            Permission::SettingsTheme,
            Permission::SettingsPayment,
            Permission::SettingsSmtp,
        ] {
            assert!(!set(Role::Staff).contains(&permission), "{permission:?}");
        }
        for permission in [
            Permission::UsersManage,
            Permission::AuditRead,
            Permission::SettingsStore,
            Permission::SettingsTheme,
            Permission::SettingsPayment,
            Permission::SettingsSmtp,
        ] {
            assert!(!set(Role::Admin).contains(&permission), "{permission:?}");
        }
    }

    #[test]
    fn names_roundtrip_and_are_unique() {
        let names: BTreeSet<_> = Permission::ALL.iter().map(|p| p.name()).collect();
        assert_eq!(names.len(), Permission::ALL.len());
        for permission in Permission::ALL {
            assert_eq!(Permission::parse(permission.name()), Some(*permission));
        }
        assert_eq!(Permission::parse("authenticated"), None);
        assert_eq!(Permission::parse(""), None);
        for role in Role::ALL {
            assert_eq!(Role::parse(role.as_str()), Some(role));
        }
        assert_eq!(Role::parse("Owner"), None);
    }

    proptest! {
        #[test]
        fn p1_authorize_succeeds_exactly_when_the_permission_is_granted(
            role in prop::sample::select(Role::ALL.to_vec()),
            permission in prop::sample::select(Permission::ALL.to_vec()),
        ) {
            let granted = permissions_of(role).contains(&permission);
            let result = authorize(&principal(role), permission);
            prop_assert_eq!(result.is_ok(), granted);
            if !granted {
                prop_assert_eq!(result.unwrap_err(), AccessError::Forbidden);
            }
        }
    }
}
