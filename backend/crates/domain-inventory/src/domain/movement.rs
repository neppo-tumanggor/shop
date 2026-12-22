//! Buku mutasi: satu baris untuk setiap perubahan stok (SPEC-012 Requirement 8).

use shared_kernel::{AdminUserId, OrderId, VariantId};

/// Jenis mutasi.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MovementKind {
    /// Stok awal varian baru.
    Initial,
    /// Penyesuaian admin.
    Adjust,
    /// Reservasi.
    Reserve,
    /// Pelepasan reservasi.
    Release,
    /// Konfirmasi (pengurangan permanen).
    Commit,
    /// Pengembalian stok setelah dibayar.
    Restock,
    /// Stok dibuang bersama varian.
    Removed,
}

impl MovementKind {
    /// Nilai teks di basis data.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Initial => "initial",
            Self::Adjust => "adjust",
            Self::Reserve => "reserve",
            Self::Release => "release",
            Self::Commit => "commit",
            Self::Restock => "restock",
            Self::Removed => "removed",
        }
    }

    /// Kebalikan [`MovementKind::as_str`].
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "initial" => Self::Initial,
            "adjust" => Self::Adjust,
            "reserve" => Self::Reserve,
            "release" => Self::Release,
            "commit" => Self::Commit,
            "restock" => Self::Restock,
            "removed" => Self::Removed,
            _ => return None,
        })
    }
}

/// Mutasi yang akan ditulis (id dan waktu ditambahkan saat menulis).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Movement {
    /// Varian yang berubah.
    pub variant_id: VariantId,
    /// Jenis mutasi.
    pub kind: MovementKind,
    /// Perubahan `on_hand`.
    pub delta_on_hand: i64,
    /// Perubahan `reserved`.
    pub delta_reserved: i64,
    /// `on_hand` sesudah mutasi.
    pub on_hand_after: u32,
    /// `reserved` sesudah mutasi.
    pub reserved_after: u32,
    /// Pesanan pemicu, bila ada.
    pub order_id: Option<OrderId>,
    /// Admin pemicu, bila ada.
    pub admin_id: Option<AdminUserId>,
    /// Catatan admin (tidak masuk event atau log).
    pub note: Option<String>,
}

/// Mutasi yang sudah tersimpan: dengan id dan waktu catat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MovementRecord {
    /// Id mutasi (UUID v7).
    pub id: uuid::Uuid,
    /// Saat dicatat.
    pub created_at: shared_kernel::Timestamp,
    /// Isi mutasi.
    pub movement: Movement,
}
