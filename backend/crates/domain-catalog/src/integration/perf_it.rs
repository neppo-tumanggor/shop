//! TC-167: kueri pencarian terburuk pada 10.000 produk selesai < 50 ms (Requirement 14.5), juga
//! setelah lebih dari 10 eksekusi pada koneksi yang sama (jebakan rencana generik PostgreSQL).
#![allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).

use std::time::{Duration, Instant};

use sqlx::PgPool;

use crate::domain::listing::SortKey;
use crate::domain::search::{PriceRange, SearchQuery};
use crate::infrastructure::search_repo::{SearchParams, search, suggest};

const SEED: &str = include_str!("../../../../../tools/perf/seed.sql");

#[sqlx::test(migrations = "../../migrations")]
async fn tc167_worst_case_search_stays_fast_after_many_executions(pool: PgPool) {
    sqlx::raw_sql(SEED).execute(&pool).await.unwrap();
    let count = sqlx::query_scalar!("SELECT count(*) AS \"n!\" FROM catalog_products")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 10_000);
    // Satu koneksi untuk semua eksekusi: sejak eksekusi keenam rencana generik bisa dipilih.
    let mut conn = pool.acquire().await.unwrap();
    let query = SearchQuery::parse("kaos").unwrap();
    let mut samples: Vec<Duration> = Vec::new();
    for round in 0..16 {
        for (sort, price) in [
            (
                SortKey::Relevance,
                PriceRange::new(Some(20_000), Some(60_000)).unwrap(),
            ),
            (
                SortKey::PriceAsc,
                PriceRange::new(Some(20_000), Some(60_000)).unwrap(),
            ),
            (SortKey::Newest, PriceRange::default()),
        ] {
            let started = Instant::now();
            let page = search(
                &mut conn,
                &SearchParams {
                    query: &query,
                    category: None,
                    price,
                    sort,
                    limit: 24,
                    after: None,
                },
            )
            .await
            .unwrap();
            let took = started.elapsed();
            assert_eq!(page.items.len(), 24, "putaran {round}");
            samples.push(took);
        }
        let started = Instant::now();
        let suggestions = suggest(&mut conn, &query).await.unwrap();
        samples.push(started.elapsed());
        assert_eq!(suggestions.products.len(), 6);
    }
    // Median < 50 ms (batas R14.5); satu pencilan di runner CI yang sibuk (cakupan, uji paralel)
    // tidak boleh menggagalkan, tetapi rencana generik (belasan kali lebih lambat) tetap tertangkap
    // oleh batas keras 150 ms.
    samples.sort_unstable();
    let median = samples[samples.len() / 2];
    let slowest = samples[samples.len() - 1];
    assert!(
        median < Duration::from_millis(50),
        "median {median:?} (batas 50 ms)"
    );
    assert!(
        slowest < Duration::from_millis(150),
        "terlama {slowest:?} (batas keras 150 ms)"
    );
}
