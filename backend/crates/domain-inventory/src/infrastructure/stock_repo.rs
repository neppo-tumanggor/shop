//! `SQLx`: kunci baris berurut, muat dan tulis rencana, kueri daftar dan riwayat
//! (SPEC-012 design C2, Data Models). Repositori hanya menerapkan rencana; ia tidak memutuskan.

use shared_kernel::{AdminUserId, OrderId, Timestamp, VariantId};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::domain::movement::{Movement, MovementKind, MovementRecord};
use crate::domain::quantity::{DEFAULT_LOW_STOCK_THRESHOLD, Quantity};
use crate::domain::reservation::{Reservation, ReservationStatus, StatusChange};
use crate::domain::reserve_plan::NewReservation;
use crate::domain::stock::{Stock, StockRecord, StockUpdate};
use crate::error::InventoryError;

fn corrupt() -> InventoryError {
    InventoryError::Db(sqlx::Error::Protocol(
        "data inventori tidak sesuai batasan".to_owned(),
    ))
}

fn to_u32(value: i32) -> Result<u32, InventoryError> {
    u32::try_from(value).map_err(|_| corrupt())
}

fn to_i32(value: u32) -> Result<i32, InventoryError> {
    i32::try_from(value).map_err(|_| corrupt())
}

fn uuids(ids: &[VariantId]) -> Vec<Uuid> {
    ids.iter().map(VariantId::as_uuid).collect()
}

/// Kode kesalahan PostgreSQL `deadlock_detected`.
pub(crate) fn is_deadlock(error: &InventoryError) -> bool {
    matches!(error, InventoryError::Db(sqlx::Error::Database(db)) if db.code().as_deref() == Some("40P01"))
}

/// Mengunci baris stok berurut menurut `variant_id` dan memuatnya. Varian tanpa Stock dilewati.
pub(crate) async fn lock_stocks(
    conn: &mut PgConnection,
    ids: &[VariantId],
) -> Result<Vec<Stock>, InventoryError> {
    let rows = sqlx::query!(
        "SELECT variant_id, on_hand, reserved, low_stock_threshold
         FROM inventory_stock WHERE variant_id = ANY($1) ORDER BY variant_id FOR UPDATE",
        &uuids(ids),
    )
    .fetch_all(&mut *conn)
    .await?;
    rows.into_iter()
        .map(|r| {
            Ok(Stock {
                variant_id: VariantId::from_uuid(r.variant_id),
                on_hand: to_u32(r.on_hand)?,
                reserved: to_u32(r.reserved)?,
                low_stock_threshold: r.low_stock_threshold.map(to_u32).transpose()?,
            })
        })
        .collect()
}

/// Id varian pada reservasi pesanan (tanpa kunci), untuk menentukan baris stok yang dikunci.
pub(crate) async fn reservation_variants(
    conn: &mut PgConnection,
    order: OrderId,
) -> Result<Vec<VariantId>, InventoryError> {
    let rows = sqlx::query_scalar!(
        "SELECT variant_id FROM inventory_reservations WHERE order_id = $1 ORDER BY variant_id",
        order.as_uuid(),
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows.into_iter().map(VariantId::from_uuid).collect())
}

/// Memuat reservasi pesanan dengan kunci baris.
pub(crate) async fn lock_reservations(
    conn: &mut PgConnection,
    order: OrderId,
) -> Result<Vec<Reservation>, InventoryError> {
    let rows = sqlx::query!(
        "SELECT variant_id, quantity, status FROM inventory_reservations
         WHERE order_id = $1 ORDER BY variant_id FOR UPDATE",
        order.as_uuid(),
    )
    .fetch_all(&mut *conn)
    .await?;
    rows.into_iter()
        .map(|r| {
            Ok(Reservation {
                order_id: order,
                variant_id: VariantId::from_uuid(r.variant_id),
                quantity: Quantity::new(to_u32(r.quantity)?).map_err(|_| corrupt())?,
                status: ReservationStatus::parse(&r.status).ok_or_else(corrupt)?,
            })
        })
        .collect()
}

/// Varian di antara `ids` yang punya reservasi `reserved`.
pub(crate) async fn variants_with_open_reservation(
    conn: &mut PgConnection,
    ids: &[VariantId],
) -> Result<Vec<VariantId>, InventoryError> {
    let rows = sqlx::query_scalar!(
        "SELECT DISTINCT variant_id AS \"variant_id!\" FROM inventory_reservations
         WHERE variant_id = ANY($1) AND status = 'reserved'",
        &uuids(ids),
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows.into_iter().map(VariantId::from_uuid).collect())
}

/// Menulis nilai akhir stok.
pub(crate) async fn apply_stock_updates(
    conn: &mut PgConnection,
    updates: &[StockUpdate],
    now: Timestamp,
) -> Result<(), InventoryError> {
    if updates.is_empty() {
        return Ok(());
    }
    let ids: Vec<Uuid> = updates.iter().map(|u| u.variant_id.as_uuid()).collect();
    let on_hand = updates
        .iter()
        .map(|u| to_i32(u.on_hand))
        .collect::<Result<Vec<_>, _>>()?;
    let reserved = updates
        .iter()
        .map(|u| to_i32(u.reserved))
        .collect::<Result<Vec<_>, _>>()?;
    sqlx::query!(
        "UPDATE inventory_stock s SET on_hand = u.on_hand, reserved = u.reserved, updated_at = $4
         FROM UNNEST($1::uuid[], $2::int[], $3::int[]) AS u(variant_id, on_hand, reserved)
         WHERE s.variant_id = u.variant_id",
        &ids,
        &on_hand,
        &reserved,
        now,
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Menyisipkan reservasi baru.
pub(crate) async fn insert_reservations(
    conn: &mut PgConnection,
    rows: &[NewReservation],
    now: Timestamp,
) -> Result<(), InventoryError> {
    if rows.is_empty() {
        return Ok(());
    }
    let ids: Vec<Uuid> = rows.iter().map(|_| Uuid::now_v7()).collect();
    let orders: Vec<Uuid> = rows.iter().map(|r| r.order_id.as_uuid()).collect();
    let variants: Vec<Uuid> = rows.iter().map(|r| r.variant_id.as_uuid()).collect();
    let quantities = rows
        .iter()
        .map(|r| to_i32(r.quantity.get()))
        .collect::<Result<Vec<_>, _>>()?;
    sqlx::query!(
        "INSERT INTO inventory_reservations
            (id, order_id, variant_id, quantity, status, created_at, updated_at)
         SELECT u.id, u.order_id, u.variant_id, u.quantity, 'reserved', $5, $5
         FROM UNNEST($1::uuid[], $2::uuid[], $3::uuid[], $4::int[])
              AS u(id, order_id, variant_id, quantity)",
        &ids,
        &orders,
        &variants,
        &quantities,
        now,
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Mengubah status reservasi satu pesanan.
pub(crate) async fn update_statuses(
    conn: &mut PgConnection,
    order: OrderId,
    changes: &[StatusChange],
    now: Timestamp,
) -> Result<(), InventoryError> {
    if changes.is_empty() {
        return Ok(());
    }
    let variants: Vec<Uuid> = changes.iter().map(|c| c.variant_id.as_uuid()).collect();
    let statuses: Vec<String> = changes
        .iter()
        .map(|c| c.status.as_str().to_owned())
        .collect();
    sqlx::query!(
        "UPDATE inventory_reservations r SET status = u.status, updated_at = $4
         FROM UNNEST($2::uuid[], $3::text[]) AS u(variant_id, status)
         WHERE r.order_id = $1 AND r.variant_id = u.variant_id",
        order.as_uuid(),
        &variants,
        &statuses,
        now,
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Menambahkan mutasi ke buku (hanya `INSERT`).
pub(crate) async fn insert_movements(
    conn: &mut PgConnection,
    movements: &[Movement],
    now: Timestamp,
) -> Result<(), InventoryError> {
    if movements.is_empty() {
        return Ok(());
    }
    let ids: Vec<Uuid> = movements.iter().map(|_| Uuid::now_v7()).collect();
    let variants: Vec<Uuid> = movements.iter().map(|m| m.variant_id.as_uuid()).collect();
    let kinds: Vec<String> = movements
        .iter()
        .map(|m| m.kind.as_str().to_owned())
        .collect();
    let delta_on_hand = movements
        .iter()
        .map(|m| i32::try_from(m.delta_on_hand).map_err(|_| corrupt()))
        .collect::<Result<Vec<_>, _>>()?;
    let delta_reserved = movements
        .iter()
        .map(|m| i32::try_from(m.delta_reserved).map_err(|_| corrupt()))
        .collect::<Result<Vec<_>, _>>()?;
    let on_hand_after = movements
        .iter()
        .map(|m| to_i32(m.on_hand_after))
        .collect::<Result<Vec<_>, _>>()?;
    let reserved_after = movements
        .iter()
        .map(|m| to_i32(m.reserved_after))
        .collect::<Result<Vec<_>, _>>()?;
    let orders: Vec<Option<Uuid>> = movements
        .iter()
        .map(|m| m.order_id.map(|o| o.as_uuid()))
        .collect();
    let admins: Vec<Option<Uuid>> = movements
        .iter()
        .map(|m| m.admin_id.map(|a| a.as_uuid()))
        .collect();
    let notes: Vec<Option<String>> = movements.iter().map(|m| m.note.clone()).collect();
    sqlx::query!(
        "INSERT INTO inventory_movements
            (id, variant_id, kind, delta_on_hand, delta_reserved, on_hand_after, reserved_after,
             order_id, admin_id, note, created_at)
         SELECT u.id, u.variant_id, u.kind, u.d_on_hand, u.d_reserved, u.on_hand_after,
                u.reserved_after, u.order_id, u.admin_id, u.note, $11
         FROM UNNEST($1::uuid[], $2::uuid[], $3::text[], $4::int[], $5::int[], $6::int[],
                     $7::int[], $8::uuid[], $9::uuid[], $10::text[])
              AS u(id, variant_id, kind, d_on_hand, d_reserved, on_hand_after, reserved_after,
                   order_id, admin_id, note)",
        &ids,
        &variants,
        &kinds,
        &delta_on_hand,
        &delta_reserved,
        &on_hand_after,
        &reserved_after,
        &orders as &[Option<Uuid>],
        &admins as &[Option<Uuid>],
        &notes as &[Option<String>],
        now,
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Membuat stok awal 0 untuk varian baru; mengembalikan id yang benar-benar dibuat.
pub(crate) async fn insert_initial_stock(
    conn: &mut PgConnection,
    ids: &[VariantId],
    now: Timestamp,
) -> Result<Vec<VariantId>, InventoryError> {
    let rows = sqlx::query_scalar!(
        "INSERT INTO inventory_stock (variant_id, created_at, updated_at)
         SELECT u, $2, $2 FROM UNNEST($1::uuid[]) AS u
         ON CONFLICT (variant_id) DO NOTHING
         RETURNING variant_id",
        &uuids(ids),
        now,
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows.into_iter().map(VariantId::from_uuid).collect())
}

/// Menghapus stok varian.
pub(crate) async fn delete_stocks(
    conn: &mut PgConnection,
    ids: &[VariantId],
) -> Result<(), InventoryError> {
    sqlx::query!(
        "DELETE FROM inventory_stock WHERE variant_id = ANY($1)",
        &uuids(ids)
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Mengubah batas stok menipis; `None` bila Stock tidak ada.
pub(crate) async fn set_threshold(
    conn: &mut PgConnection,
    id: VariantId,
    threshold: Option<u32>,
    now: Timestamp,
) -> Result<Option<StockRecord>, InventoryError> {
    let threshold = threshold.map(to_i32).transpose()?;
    let row = sqlx::query!(
        "UPDATE inventory_stock SET low_stock_threshold = $2, updated_at = $3
         WHERE variant_id = $1
         RETURNING variant_id, on_hand, reserved, low_stock_threshold, created_at, updated_at",
        id.as_uuid(),
        threshold,
        now,
    )
    .fetch_optional(&mut *conn)
    .await?;
    row.map(|r| {
        record(
            r.variant_id,
            r.on_hand,
            r.reserved,
            r.low_stock_threshold,
            r.created_at,
            r.updated_at,
        )
    })
    .transpose()
}

fn record(
    variant_id: Uuid,
    on_hand: i32,
    reserved: i32,
    threshold: Option<i32>,
    created_at: Timestamp,
    updated_at: Timestamp,
) -> Result<StockRecord, InventoryError> {
    Ok(StockRecord {
        stock: Stock {
            variant_id: VariantId::from_uuid(variant_id),
            on_hand: to_u32(on_hand)?,
            reserved: to_u32(reserved)?,
            low_stock_threshold: threshold.map(to_u32).transpose()?,
        },
        created_at,
        updated_at,
    })
}

/// Membaca satu Stock (tanpa kunci).
pub(crate) async fn get_stock(
    conn: &mut PgConnection,
    id: VariantId,
) -> Result<Option<StockRecord>, InventoryError> {
    let rows = get_stocks(conn, &[id]).await?;
    Ok(rows.into_iter().next())
}

/// Membaca beberapa Stock menurut `variant_id` (tanpa kunci).
pub(crate) async fn get_stocks(
    conn: &mut PgConnection,
    ids: &[VariantId],
) -> Result<Vec<StockRecord>, InventoryError> {
    let rows = sqlx::query!(
        "SELECT variant_id, on_hand, reserved, low_stock_threshold, created_at, updated_at
         FROM inventory_stock WHERE variant_id = ANY($1) ORDER BY variant_id",
        &uuids(ids),
    )
    .fetch_all(&mut *conn)
    .await?;
    rows.into_iter()
        .map(|r| {
            record(
                r.variant_id,
                r.on_hand,
                r.reserved,
                r.low_stock_threshold,
                r.created_at,
                r.updated_at,
            )
        })
        .collect()
}

/// Stok tersedia per varian (varian tanpa Stock tidak ada di hasil).
pub(crate) async fn available(
    conn: &mut PgConnection,
    ids: &[VariantId],
) -> Result<Vec<(VariantId, u32)>, InventoryError> {
    let rows = sqlx::query!(
        "SELECT variant_id, available AS \"available!\" FROM inventory_stock
         WHERE variant_id = ANY($1)",
        &uuids(ids),
    )
    .fetch_all(&mut *conn)
    .await?;
    rows.into_iter()
        .map(|r| Ok((VariantId::from_uuid(r.variant_id), to_u32(r.available)?)))
        .collect()
}

/// Kueri daftar stok (keyset menurut (`available`, `variant_id`) menaik).
#[derive(Debug, Clone)]
pub(crate) struct ListQuery {
    /// Batasi ke varian ini bila diisi.
    pub variants: Option<Vec<VariantId>>,
    /// `low` atau `out` bila diisi.
    pub status: Option<&'static str>,
    /// Jumlah baris (sudah ditambah satu untuk mengetahui halaman berikutnya).
    pub limit: i64,
    /// Posisi sesudah (`available`, `variant_id`).
    pub after: Option<(i32, VariantId)>,
}

/// Menjalankan [`ListQuery`].
pub(crate) async fn list_stock(
    conn: &mut PgConnection,
    query: &ListQuery,
) -> Result<Vec<StockRecord>, InventoryError> {
    let variants: Option<Vec<Uuid>> = query.variants.as_deref().map(uuids);
    let after_available = query.after.map(|(available, _)| available);
    let after_id = query.after.map(|(_, id)| id.as_uuid());
    let rows = sqlx::query!(
        "SELECT variant_id, on_hand, reserved, low_stock_threshold, created_at, updated_at
         FROM inventory_stock
         WHERE ($1::uuid[] IS NULL OR variant_id = ANY($1))
           AND ($2::text IS NULL
                OR ($2 = 'out' AND available = 0)
                OR ($2 = 'low' AND available <= COALESCE(low_stock_threshold, $3)))
           AND ($4::int IS NULL OR (available, variant_id) > ($4, $5))
         ORDER BY available, variant_id
         LIMIT $6",
        variants.as_deref(),
        query.status,
        to_i32(DEFAULT_LOW_STOCK_THRESHOLD)?,
        after_available,
        after_id,
        query.limit,
    )
    .fetch_all(&mut *conn)
    .await?;
    rows.into_iter()
        .map(|r| {
            record(
                r.variant_id,
                r.on_hand,
                r.reserved,
                r.low_stock_threshold,
                r.created_at,
                r.updated_at,
            )
        })
        .collect()
}

/// Riwayat mutasi satu varian, terbaru lebih dulu; `after` berisi (`created_at`, `id`).
pub(crate) async fn list_movements(
    conn: &mut PgConnection,
    id: VariantId,
    after: Option<(Timestamp, Uuid)>,
    limit: i64,
) -> Result<Vec<MovementRecord>, InventoryError> {
    let rows = sqlx::query!(
        "SELECT id, variant_id, kind, delta_on_hand, delta_reserved, on_hand_after,
                reserved_after, order_id, admin_id, note, created_at
         FROM inventory_movements
         WHERE variant_id = $1
           AND ($2::timestamptz IS NULL OR (created_at, id) < ($2, $3))
         ORDER BY created_at DESC, id DESC
         LIMIT $4",
        id.as_uuid(),
        after.map(|(at, _)| at),
        after.map(|(_, id)| id),
        limit,
    )
    .fetch_all(&mut *conn)
    .await?;
    rows.into_iter()
        .map(|r| {
            Ok(MovementRecord {
                id: r.id,
                created_at: r.created_at,
                movement: Movement {
                    variant_id: VariantId::from_uuid(r.variant_id),
                    kind: MovementKind::parse(&r.kind).ok_or_else(corrupt)?,
                    delta_on_hand: i64::from(r.delta_on_hand),
                    delta_reserved: i64::from(r.delta_reserved),
                    on_hand_after: to_u32(r.on_hand_after)?,
                    reserved_after: to_u32(r.reserved_after)?,
                    order_id: r.order_id.map(OrderId::from_uuid),
                    admin_id: r.admin_id.map(AdminUserId::from_uuid),
                    note: r.note,
                },
            })
        })
        .collect()
}
