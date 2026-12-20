//! Kontrak Consumer: pendengar Event (SPEC-004 C3, Requirement 4).

use std::future::Future;
use std::pin::Pin;

use crate::error::ConsumerError;
use crate::event::Event;

/// Langganan sebuah Consumer: tipe Event dan versi tertinggi yang didukung.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Subscription {
    /// Tipe Event yang didengarkan, mis. `OrderPlaced`.
    pub event_type: &'static str,
    /// Versi skema tertinggi yang dipahami; Event yang lebih baru gagal permanen
    /// (`EVENT_VERSION_UNSUPPORTED`).
    pub max_version: u16,
}

/// Future hasil [`EventConsumer::handle`].
pub type HandleFuture<'a> = Pin<Box<dyn Future<Output = Result<(), ConsumerError>> + Send + 'a>>;

/// Pendengar Event, mis. Notifikasi atau Audit. Dipasang di `app-worker` lewat
/// `Arc<dyn EventConsumer>`.
///
/// # Kontrak idempotensi
///
/// Pengiriman bersifat **minimal sekali** (*at-least-once*): [`EventConsumer::handle`] bisa
/// dipanggil lebih dari sekali untuk Event yang sama, mis. setelah Dispatcher berhenti tepat
/// sebelum menyimpan hasil. Implementasi **harus idempoten berdasarkan `event.id`** supaya
/// efeknya tetap sekali. Urutan antar-Event tidak dijamin.
///
/// # Contoh
///
/// ```
/// use outbox::{ConsumerError, Event, EventConsumer, HandleFuture, Subscription};
///
/// struct Audit;
///
/// impl EventConsumer for Audit {
///     fn name(&self) -> &'static str { "audit" }
///     fn subscriptions(&self) -> &'static [Subscription] {
///         &[Subscription { event_type: "OrderPlaced", max_version: 1 }]
///     }
///     fn handle<'a>(&'a self, event: &'a Event) -> HandleFuture<'a> {
///         Box::pin(async move {
///             // Simpan jejak dengan kunci unik `event.id` (INSERT ... ON CONFLICT DO NOTHING).
///             let _ = event.id;
///             Ok::<(), ConsumerError>(())
///         })
///     }
/// }
/// ```
pub trait EventConsumer: Send + Sync + 'static {
    /// Nama unik Consumer: `snake_case`, paling banyak 32 karakter. Disimpan di `delivered_to`.
    fn name(&self) -> &'static str;

    /// Tipe dan versi Event yang didengarkan.
    fn subscriptions(&self) -> &'static [Subscription];

    /// Memproses satu Event. Harus idempoten berdasarkan `event.id` (lihat kontrak di atas).
    fn handle<'a>(&'a self, event: &'a Event) -> HandleFuture<'a>;
}
