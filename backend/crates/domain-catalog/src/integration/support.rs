//! Alat bantu uji integrasi.
#![allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).

use std::sync::Arc;

use shared_kernel::{AdminUserId, CategoryId, ManualClock, Timestamp};
use sqlx::PgPool;

use crate::{AdminCategory, CatalogError, Categories, NewCategory};

/// Waktu awal semua uji: 2026-12-21 08:00 UTC.
pub(super) fn t0() -> Timestamp {
    Timestamp::from_unix_timestamp(1_797_840_000).expect("waktu sah")
}

pub(super) struct Env {
    pub categories: Categories,
    pub clock: ManualClock,
    pub pool: PgPool,
    pub actor: AdminUserId,
}

pub(super) fn env(pool: PgPool) -> Env {
    let clock = ManualClock::at(t0());
    Env {
        categories: Categories::new(pool.clone(), Arc::new(clock.clone())),
        clock,
        pool,
        actor: AdminUserId::new(),
    }
}

pub(super) fn input(name: &str) -> NewCategory {
    NewCategory {
        name: name.to_owned(),
        slug: None,
        description: None,
        parent_id: None,
        active: true,
    }
}

impl Env {
    pub async fn add(&self, name: &str, parent: Option<CategoryId>) -> AdminCategory {
        self.categories
            .create(
                self.actor,
                NewCategory {
                    parent_id: parent,
                    ..input(name)
                },
            )
            .await
            .unwrap()
    }

    pub async fn try_add(
        &self,
        name: &str,
        slug: Option<&str>,
        parent: Option<CategoryId>,
    ) -> Result<AdminCategory, CatalogError> {
        self.categories
            .create(
                self.actor,
                NewCategory {
                    slug: slug.map(str::to_owned),
                    parent_id: parent,
                    ..input(name)
                },
            )
            .await
    }

    /// Nama kategori dalam urutan daftar admin.
    pub async fn names(&self) -> Vec<String> {
        self.categories
            .list()
            .await
            .unwrap()
            .into_iter()
            .map(|c| c.category.name)
            .collect()
    }

    pub async fn event_count(&self) -> i64 {
        sqlx::query!("SELECT count(*) AS \"n!\" FROM outbox_events")
            .fetch_one(&self.pool)
            .await
            .unwrap()
            .n
    }
}
