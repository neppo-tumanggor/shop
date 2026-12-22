//! Katalog pesan error berbahasa Indonesia (SPEC-005 C2, Requirement 2.4).
//!
//! Setiap spec konteks menambah barisnya saat memperkenalkan kode baru. Pesan tidak memuat data
//! pengguna dan tidak memakai placeholder.

use shared_kernel::ErrorKind;

/// Kode → kalimat. Kode domain ditambahkan oleh spec konteks masing-masing.
pub const MESSAGES: &[(&str, &str)] = &[
    ("VALIDATION_FAILED", "Data yang dikirim tidak valid."),
    ("INVALID_JSON", "Isi permintaan bukan JSON yang valid."),
    ("NOT_FOUND", "Sumber yang diminta tidak ditemukan."),
    (
        "METHOD_NOT_ALLOWED",
        "Metode permintaan tidak diizinkan untuk alamat ini.",
    ),
    ("PAYLOAD_TOO_LARGE", "Ukuran permintaan melebihi batas."),
    (
        "UNSUPPORTED_MEDIA_TYPE",
        "Tipe konten tidak didukung; gunakan application/json.",
    ),
    ("REQUEST_TIMEOUT", "Permintaan memakan waktu terlalu lama."),
    (
        "SERVICE_OVERLOADED",
        "Layanan sedang sibuk. Coba lagi sebentar lagi.",
    ),
    ("NOT_READY", "Layanan belum siap menerima permintaan."),
    (
        "INTERNAL_ERROR",
        "Terjadi kesalahan pada server. Coba lagi nanti.",
    ),
    // Akses admin (SPEC-006).
    (
        "AUTH_REQUIRED",
        "Anda belum masuk. Silakan masuk terlebih dahulu.",
    ),
    ("AUTH_INVALID_CREDENTIALS", "Email atau kata sandi salah."),
    (
        "AUTH_INVALID_CODE",
        "Kode verifikasi salah atau sudah tidak berlaku.",
    ),
    (
        "AUTH_TOO_MANY_ATTEMPTS",
        "Terlalu banyak percobaan masuk. Coba lagi beberapa saat lagi.",
    ),
    (
        "FORBIDDEN",
        "Anda tidak memiliki izin untuk melakukan tindakan ini.",
    ),
    (
        "CSRF_INVALID",
        "Permintaan ditolak karena token keamanan tidak sah.",
    ),
    (
        "PASSWORD_CHANGE_REQUIRED",
        "Anda harus mengganti kata sandi sebelum melanjutkan.",
    ),
    (
        "PASSWORD_WEAK",
        "Kata sandi tidak memenuhi aturan keamanan.",
    ),
    (
        "ADMIN_EMAIL_TAKEN",
        "Email ini sudah dipakai akun admin lain.",
    ),
    ("LAST_OWNER", "Harus tersisa setidaknya satu Pemilik aktif."),
    (
        "SELF_CHANGE_FORBIDDEN",
        "Anda tidak dapat mengubah peran atau status akun Anda sendiri.",
    ),
    ("ADMIN_INVALID", "Data akun admin tidak valid."),
    // Katalog: kategori (SPEC-010).
    (
        "CATEGORY_NAME_TAKEN",
        "Sudah ada kategori dengan nama itu di tingkat yang sama.",
    ),
    (
        "CATEGORY_SLUG_TAKEN",
        "Alamat (slug) itu sudah dipakai kategori lain.",
    ),
    (
        "CATEGORY_PARENT_INVALID",
        "Kategori induk tidak sah. Subkategori tidak boleh punya subkategori lagi.",
    ),
    (
        "CATEGORY_NOT_EMPTY",
        "Kategori masih punya subkategori atau produk. Pindahkan atau hapus dulu, atau nonaktifkan saja.",
    ),
    (
        "CATEGORY_LIMIT_REACHED",
        "Jumlah kategori sudah mencapai batas 500.",
    ),
    // Katalog: produk dan gambar (SPEC-011).
    (
        "PRODUCT_SLUG_TAKEN",
        "Alamat (slug) itu sudah dipakai produk lain.",
    ),
    ("SKU_TAKEN", "SKU itu sudah dipakai varian produk lain."),
    // Inventori (SPEC-012).
    (
        "VARIANT_IN_USE",
        "Varian masih ditahan pesanan yang belum dibayar. Nonaktifkan saja, atau tunggu pesanan dibayar atau dibatalkan.",
    ),
    (
        "STOCK_BELOW_RESERVED",
        "Penyesuaian membuat stok lebih kecil dari jumlah yang sedang ditahan pesanan.",
    ),
    (
        "INSUFFICIENT_STOCK",
        "Stok tidak mencukupi untuk satu atau lebih barang.",
    ),
    (
        "IMAGE_INVALID",
        "Berkas bukan gambar yang sah. Gunakan JPEG, PNG, atau WebP dengan sisi paling panjang 4.000 piksel.",
    ),
];

/// Pesan umum menurut jenis error, dipakai bila kode tidak ada di katalog.
#[must_use]
pub fn generic_message(kind: ErrorKind) -> &'static str {
    match kind {
        ErrorKind::Validation => "Data yang dikirim tidak valid.",
        ErrorKind::NotFound => "Sumber yang diminta tidak ditemukan.",
        ErrorKind::Conflict => "Permintaan bertentangan dengan keadaan saat ini.",
        ErrorKind::Unauthorized => "Anda belum masuk. Silakan masuk terlebih dahulu.",
        ErrorKind::Forbidden => "Anda tidak memiliki izin untuk melakukan tindakan ini.",
        ErrorKind::RateLimited => "Terlalu banyak permintaan. Coba lagi beberapa saat lagi.",
        ErrorKind::Internal => "Terjadi kesalahan pada server. Coba lagi nanti.",
    }
}

/// Pesan untuk `code` bila ada di katalog.
#[must_use]
pub fn message_for_code(code: &str) -> Option<&'static str> {
    MESSAGES
        .iter()
        .find(|(known, _)| *known == code)
        .map(|(_, text)| *text)
}

/// Pesan untuk `code`; bila tidak ada di katalog, pesan umum untuk `kind`.
#[must_use]
pub fn message(code: &str, kind: ErrorKind) -> &'static str {
    message_for_code(code).unwrap_or_else(|| generic_message(kind))
}

#[allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).
#[cfg(test)]
mod tests {
    use super::*;

    const ALL_KINDS: [ErrorKind; 7] = [
        ErrorKind::Validation,
        ErrorKind::NotFound,
        ErrorKind::Conflict,
        ErrorKind::Unauthorized,
        ErrorKind::Forbidden,
        ErrorKind::RateLimited,
        ErrorKind::Internal,
    ];

    #[test]
    fn every_entry_is_a_clean_sentence() {
        for (code, text) in MESSAGES {
            assert!(
                code.chars().all(|c| c.is_ascii_uppercase() || c == '_'),
                "{code}"
            );
            assert!(!text.is_empty() && !text.contains(['{', '}']), "{code}");
            assert!(text.ends_with('.'), "{code}");
        }
        for kind in ALL_KINDS {
            let text = generic_message(kind);
            assert!(text.ends_with('.') && !text.contains(['{', '}']));
        }
    }

    #[test]
    fn codes_are_unique() {
        let mut codes: Vec<_> = MESSAGES.iter().map(|(c, _)| *c).collect();
        codes.sort_unstable();
        let before = codes.len();
        codes.dedup();
        assert_eq!(before, codes.len());
    }

    #[test]
    fn unknown_code_falls_back_to_the_kind_message() {
        assert_eq!(
            message("KODE_BELUM_ADA", ErrorKind::Conflict),
            "Permintaan bertentangan dengan keadaan saat ini."
        );
        assert_eq!(
            message("NOT_FOUND", ErrorKind::Internal),
            "Sumber yang diminta tidak ditemukan."
        );
    }
}
