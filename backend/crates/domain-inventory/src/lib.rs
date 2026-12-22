//! Konteks Inventori: stok, reservasi, buku mutasi, dan stok menipis (SPEC-012).
//!
//! Tiga gagasan menjaga kebenaran stok (risiko TR-01):
//!
//! - **Kunci baris berurut.** Setiap operasi mengunci baris `inventory_stock` yang terlibat
//!   dengan `SELECT … FOR UPDATE ORDER BY variant_id` (isolasi `READ COMMITTED`), lalu
//!   menghitung rencana dengan fungsi murni di [`domain`] dan menulisnya. Urutan tetap membuat
//!   dua pesanan yang memuat himpunan varian sama dalam urutan berbeda tidak pernah deadlock.
//! - **Reservasi adalah baris.** `inventory_reservations` memberi idempotensi per `order_id` dan
//!   mesin status `reserved → committed | released`, `committed → restocked`. Pemeriksaan
//!   keberadaan reservasi dilakukan **setelah** kunci baris diambil, sehingga panggilan serentak
//!   dengan `order_id` sama aman.
//! - **Buku mutasi append-only.** Setiap perubahan menulis satu `Movement` dengan nilai
//!   sesudahnya; jumlah mutasi selalu sama dengan keadaan stok.
//!
//! `reserve`, `commit_reservation`, `release_reservation`, dan `restock` memakai transaksi milik
//! pemanggil (konteks Penjualan) dan tidak pernah `COMMIT` sendiri. Semuanya idempoten per
//! `order_id`. Katalog memanggil [`Inventory`] lewat antarmuka `VariantLifecycle` (stok awal dan
//! penjaga hapus varian) tanpa membuat Katalog bergantung pada crate ini.

pub mod application;
pub mod domain;
mod error;
pub mod infrastructure;

pub use application::inventory::{Inventory, MovementPage, StockFilter, StockPage, StockStatus};
pub use domain::events::{LOW_STOCK, STOCK_CHANGED};
pub use domain::movement::{Movement, MovementKind};
pub use domain::quantity::{
    DEFAULT_LOW_STOCK_THRESHOLD, FieldIssue, MAX_LOW_STOCK_THRESHOLD, MAX_ON_HAND, MAX_RESERVE_QTY,
    Quantity,
};
pub use domain::reservation::{Reservation, ReservationStatus};
pub use domain::reserve_plan::{ReserveItem, Shortage};
pub use domain::stock::{AdjustItem, Stock, StockRecord};
pub use error::InventoryError;

#[cfg(test)]
mod integration;
