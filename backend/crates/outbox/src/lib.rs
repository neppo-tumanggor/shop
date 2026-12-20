//! Transactional outbox dan amplop event (SPEC-004, ADR-009).
//!
//! Dua sisi yang sengaja dipisah:
//!
//! - **Tulis**: [`write_event`] dipanggil crate domain di dalam transaksinya sendiri, sehingga
//!   Event dan perubahan datanya di-commit atau di-rollback bersama.
//! - **Antar**: [`Dispatcher`] (dijalankan `app-worker`) meminjam Event yang jatuh tempo dan
//!   memanggil [`EventConsumer`] di luar transaksi. Pengiriman minimal sekali (*at-least-once*);
//!   Consumer idempoten berdasarkan `event.id`.
//!
//! Crate ini hanya bergantung pada `shared-kernel`, hanya menyentuh tabel `outbox_*`, dan tidak
//! membuat task sendiri: pemanggil memberi [`tokio_util::sync::CancellationToken`].

mod consumer;
mod dispatcher;
mod error;
mod event;
mod maintenance;
pub mod retry;
mod writer;

#[cfg(test)]
mod integration;

pub use consumer::{EventConsumer, HandleFuture, Subscription};
pub use dispatcher::{DispatchStats, Dispatcher, DispatcherConfig};
pub use error::{ConsumerError, OutboxError};
pub use event::{Actor, ActorKind, Event, MAX_PAYLOAD_BYTES, NewEvent};
pub use maintenance::{QueueStats, purge_processed, queue_stats};
pub use writer::write_event;
