//! Penulis: menyisipkan Event di transaksi milik pemanggil (SPEC-004 C2, Requirement 3).

use shared_kernel::EventId;
use sqlx::PgConnection;

use crate::error::OutboxError;
use crate::event::NewEvent;

/// SQLSTATE pelanggaran kunci unik.
const UNIQUE_VIOLATION: &str = "23505";

/// Menyisipkan `event` di transaksi pemanggil dan mengirim sinyal `pg_notify` pada kanal
/// `outbox_events`; sinyal baru diterima Dispatcher setelah `COMMIT`.
///
/// Menerima `&mut PgConnection` (dari transaksi pemanggil lewat `&mut *tx`), sehingga fungsi ini
/// tidak mungkin membuka koneksi atau transaksi sendiri: Event dan perubahan data di-commit atau
/// di-rollback bersama (ADR-009). Dipanggil dari lapisan `application/` setiap konteks.
///
/// # Errors
///
/// - [`OutboxError::EventIdDuplicate`] bila `EventId` sudah ada; baris lama tidak berubah.
/// - [`OutboxError::Db`] untuk kegagalan database lain.
///
/// # Contoh
///
/// ```no_run
/// # use outbox::{Actor, NewEvent, OutboxError, write_event};
/// # async fn demo(pool: sqlx::PgPool, clock: &dyn shared_kernel::Clock) -> Result<(), OutboxError> {
/// let mut tx = pool.begin().await?;
/// // ... ubah agregat di `tx` ...
/// let event = NewEvent::new(clock, "OrderPlaced", 1, Actor::system(), serde_json::json!({}))?;
/// write_event(&mut tx, event).await?;
/// tx.commit().await?;
/// # Ok(())
/// # }
/// ```
pub async fn write_event(conn: &mut PgConnection, event: NewEvent) -> Result<EventId, OutboxError> {
    let id = event.id;
    // Penjadwalan pertama jatuh tempo saat kejadian; created_at dan updated_at ikut Clock.
    let inserted = sqlx::query!(
        "INSERT INTO outbox_events
            (id, event_type, event_version, occurred_at, actor_kind, actor_id, payload,
             next_attempt_at, created_at, updated_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $4, $4, $4)",
        id.as_uuid(),
        event.event_type,
        i16::try_from(event.version).map_err(|_| OutboxError::EventVersionInvalid)?,
        event.occurred_at,
        event.actor.kind.as_str(),
        event.actor.id,
        event.payload,
    )
    .execute(&mut *conn)
    .await;
    if let Err(error) = inserted {
        return Err(map_insert_error(error));
    }
    sqlx::query!("SELECT pg_notify('outbox_events', '')::text AS \"signal!\"")
        .fetch_one(&mut *conn)
        .await?;
    Ok(id)
}

fn map_insert_error(error: sqlx::Error) -> OutboxError {
    let duplicate = error
        .as_database_error()
        .and_then(sqlx::error::DatabaseError::code)
        .is_some_and(|code| code == UNIQUE_VIOLATION);
    if duplicate {
        OutboxError::EventIdDuplicate
    } else {
        OutboxError::Db(error)
    }
}
