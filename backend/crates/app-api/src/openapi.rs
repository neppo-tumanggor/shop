//! Dokumen `OpenAPI` 3.1 dari kode (SPEC-005 C8, Requirement 8).

use serde::Serialize;
use utoipa::openapi::path::Operation;
use utoipa::openapi::{
    ContentBuilder, OpenApi as OpenApiDoc, Ref, RefOr, Response, ResponseBuilder,
};
use utoipa::{Modify, OpenApi, ToSchema};

use crate::errors::{ErrorBody, ErrorDetails, FieldErrorBody};

/// Permintaan satu halaman (parameter kueri paginasi kursor; cermin `shared_kernel::PageRequest`).
#[derive(Debug, Serialize, ToSchema)]
pub struct PageRequest {
    /// Jumlah item, 1–100 (bawaan 20).
    #[schema(minimum = 1, maximum = 100, default = 20)]
    pub limit: Option<u16>,
    /// Kursor dari `next_cursor` halaman sebelumnya.
    pub after: Option<String>,
}

/// Bentuk satu halaman hasil (cermin `shared_kernel::Page`); `items` diganti tipe item tiap endpoint.
#[derive(Debug, Serialize, ToSchema)]
pub struct Page {
    /// Item pada halaman ini.
    pub items: Vec<serde_json::Value>,
    /// Kursor halaman berikutnya; `null` bila sudah habis.
    pub next_cursor: Option<String>,
}

/// Status error standar yang ditambahkan ke setiap operasi.
const STANDARD_ERRORS: [(&str, &str); 5] = [
    ("400", "Permintaan tidak dapat dibaca (JSON rusak)."),
    ("422", "Data tidak valid."),
    ("429", "Terlalu banyak permintaan."),
    ("500", "Kesalahan internal server."),
    ("503", "Layanan sibuk atau belum siap."),
];

fn error_response(description: &str) -> RefOr<Response> {
    RefOr::T(
        ResponseBuilder::new()
            .description(description)
            .content(
                "application/json",
                ContentBuilder::new()
                    .schema(Some(Ref::from_schema_name("ApiError")))
                    .build(),
            )
            .build(),
    )
}

/// Menambahkan respons error standar (`400`, `422`, `429`, `500`, `503`) ke setiap operasi.
struct StandardErrors;

impl Modify for StandardErrors {
    fn modify(&self, openapi: &mut OpenApiDoc) {
        for item in openapi.paths.paths.values_mut() {
            let operations = [
                &mut item.get,
                &mut item.put,
                &mut item.post,
                &mut item.delete,
                &mut item.options,
                &mut item.head,
                &mut item.patch,
                &mut item.trace,
            ];
            for operation in operations.into_iter().flatten() {
                add_standard_errors(operation);
            }
        }
    }
}

fn add_standard_errors(operation: &mut Operation) {
    for (status, description) in STANDARD_ERRORS {
        operation
            .responses
            .responses
            .entry(status.to_owned())
            .or_insert_with(|| error_response(description));
    }
}

/// Dokumen `OpenAPI` proses ini.
#[derive(OpenApi)]
#[openapi(
    info(title = "Toko Online API", version = env!("CARGO_PKG_VERSION")),
    servers((url = "/api/v1")),
    tags(
        (name = "system", description = "Pemeriksaan proses"),
        (name = "admin-auth", description = "Masuk dan keluar admin (dua langkah, TOTP wajib)"),
        (name = "admin-users", description = "Profil sendiri dan manajemen pengguna admin"),
        (name = "admin-categories", description = "Kelola kategori produk (izin products.read dan products.write)"),
        (name = "categories", description = "Kategori produk untuk toko (publik)"),
        (name = "admin-inventory", description = "Stok, penyesuaian, ambang stok menipis, dan riwayat (izin products.read dan products.write)"),
    ),
    components(schemas(ErrorBody, ErrorDetails, FieldErrorBody, PageRequest, Page)),
)]
pub struct ApiDoc;

/// Dokumen lengkap: semua operasi terdaftar di [`crate::routes::api_router`] ditambah respons
/// error standar. Modifier dijalankan di sini (bukan di `#[openapi]`) karena operasi baru ada
/// setelah rute dihimpun.
#[must_use]
pub fn document() -> OpenApiDoc {
    let mut document = crate::routes::api_router().split_for_parts().1;
    StandardErrors.modify(&mut document);
    document
}

/// Dokumen sebagai JSON berindentasi dua spasi dengan kunci terurut dan baris baru di akhir.
///
#[must_use]
pub fn openapi_json() -> String {
    let mut text = document()
        .to_pretty_json()
        .unwrap_or_else(|_| String::from("{}"));
    text.push('\n');
    text
}
