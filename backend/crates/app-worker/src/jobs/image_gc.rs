//! Job `image_gc` (SPEC-011 Requirement 7.6, 7.7): menghapus `Staged_Image` berusia lebih dari
//! 24 jam beserta berkasnya, dan berkas yatim, tiap jam. Gagal-aman dan idempoten: kegagalan satu
//! berkas hanya dihitung, dan putaran berikutnya mencoba lagi.

use std::sync::Arc;
use std::time::Duration;

use domain_catalog::Images;
use file_store::FileStore;
use shared_kernel::Clock;
use sqlx::PgPool;
use supervisor::{JobError, RestartPolicy, SupervisorHandle, spawn_supervised};

use crate::WorkerError;
use crate::scheduler::periodic;

/// Nama job pembersihan gambar.
pub const IMAGE_GC_JOB: &str = "image_gc";
/// Selang job pembersihan gambar.
pub const IMAGE_GC_EVERY: Duration = Duration::from_hours(1);

/// Mendaftarkan `image_gc` dengan kebijakan restart bawaan.
///
/// # Errors
///
/// [`WorkerError`] bila nama job sudah terdaftar atau Supervisor sedang berhenti.
pub fn register(
    handle: &SupervisorHandle,
    pool: PgPool,
    clock: Arc<dyn Clock>,
    files: Arc<dyn FileStore>,
) -> Result<(), WorkerError> {
    let images = Images::new(pool, clock, files);
    spawn_supervised(
        handle,
        IMAGE_GC_JOB,
        RestartPolicy::default(),
        periodic(IMAGE_GC_EVERY, move |_ctx| {
            let images = images.clone();
            async move {
                let report = images
                    .gc()
                    .await
                    .map_err(|error| JobError::with_source("IMAGE_GC_FAILED", error))?;
                // Nama berkas tidak dicatat; hanya hitungan.
                tracing::info!(
                    event = "image_gc",
                    staged_removed = report.staged_removed,
                    files_removed = report.files_removed,
                    failures = report.failures,
                    "pembersihan gambar selesai"
                );
                Ok(())
            }
        }),
    )?;
    Ok(())
}
