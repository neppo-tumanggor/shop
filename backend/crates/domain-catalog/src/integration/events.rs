//! TC-123: event `KategoriDiubah` satu transaksi dengan perubahan.
#![allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).

use serde_json::{Value, json};
use sqlx::PgPool;

use super::support::{Env, env};
use crate::{CatalogError, CategoryPatch};

async fn events(e: &Env) -> Vec<(String, i16, String, Option<uuid::Uuid>, Value)> {
    sqlx::query!(
        "SELECT event_type, event_version, actor_kind, actor_id, payload
         FROM outbox_events ORDER BY id"
    )
    .fetch_all(&e.pool)
    .await
    .unwrap()
    .into_iter()
    .map(|r| {
        (
            r.event_type,
            r.event_version,
            r.actor_kind,
            r.actor_id,
            r.payload,
        )
    })
    .collect()
}

#[sqlx::test(migrations = "../../migrations")]
async fn tc123_each_operation_writes_exactly_one_event_with_an_admin_actor(pool: PgPool) {
    let e = env(pool);
    let a = e.add("A", None).await.category.id;
    let b = e.add("B", None).await.category.id;
    assert_eq!(events(&e).await.len(), 2);

    e.categories
        .update(
            e.actor,
            a,
            CategoryPatch {
                name: Some("Aa".to_owned()),
                active: Some(false),
                ..CategoryPatch::default()
            },
        )
        .await
        .unwrap();
    e.categories
        .update(
            e.actor,
            b,
            CategoryPatch {
                parent_id: Some(Some(a)),
                ..CategoryPatch::default()
            },
        )
        .await
        .unwrap();
    let c = e.add("C", None).await.category.id;
    e.categories
        .reorder(e.actor, None, vec![c, a])
        .await
        .unwrap();
    e.categories.delete(e.actor, c).await.unwrap();

    let all = events(&e).await;
    let actions: Vec<_> = all
        .iter()
        .map(|ev| ev.4["action"].as_str().unwrap())
        .collect();
    assert_eq!(
        actions,
        [
            "created",
            "created",
            "updated",
            "moved",
            "created",
            "reordered",
            "deleted"
        ]
    );
    for (kind, version, actor_kind, actor_id, _) in &all {
        assert_eq!(
            (kind.as_str(), *version, actor_kind.as_str()),
            ("KategoriDiubah", 1, "admin")
        );
        assert_eq!(*actor_id, Some(e.actor.as_uuid()));
    }
    assert_eq!(
        all[2].4["changes"],
        json!({"name": ["A", "Aa"], "active": [true, false]})
    );
    assert_eq!(
        all[3].4["changes"]["parent_id"],
        json!([null, a.to_string()])
    );
    // Satu event untuk seluruh pengaturan ulang, tanpa `changes`.
    assert_eq!(all[5].4["order"], json!([c.to_string(), a.to_string()]));
    assert!(all[5].4.get("changes").is_none());
    assert_eq!(all[6].4["changes"]["name"], json!(["C", null]));
}

#[sqlx::test(migrations = "../../migrations")]
async fn tc123_rejected_operations_write_no_event(pool: PgPool) {
    let e = env(pool);
    let a = e.add("A", None).await.category.id;
    assert!(e.try_add("a", None, None).await.is_err());
    assert!(
        e.categories
            .delete(e.actor, shared_kernel::CategoryId::new())
            .await
            .is_err()
    );
    assert!(e.categories.reorder(e.actor, None, vec![]).await.is_err());
    // Urutan yang sama dengan sekarang tidak menulis event.
    e.categories.reorder(e.actor, None, vec![a]).await.unwrap();
    assert_eq!(e.event_count().await, 1);
}

#[sqlx::test(migrations = "../../migrations")]
async fn tc123_a_failing_event_write_rolls_the_change_back(pool: PgPool) {
    let e = env(pool);
    let a = e.add("A", None).await.category.id;
    sqlx::query("DROP TABLE outbox_events CASCADE")
        .execute(&e.pool)
        .await
        .unwrap();
    let created = e.try_add("B", None, None).await;
    assert!(matches!(
        created,
        Err(CatalogError::Db(_) | CatalogError::Outbox(_))
    ));
    let renamed = e
        .categories
        .update(
            e.actor,
            a,
            CategoryPatch {
                name: Some("Z".to_owned()),
                ..CategoryPatch::default()
            },
        )
        .await;
    assert!(renamed.is_err());
    assert!(e.categories.delete(e.actor, a).await.is_err());
    // Tidak ada yang berubah.
    assert_eq!(e.names().await, ["A"]);
}
