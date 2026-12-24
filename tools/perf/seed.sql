-- SPEC-013 C11: katalog uji 10.000 produk × 5 varian untuk pengukuran kinerja (TC-167, TC-180, TC-181).
-- Hanya untuk basis data uji/CI. Setiap nama memuat kata "kaos" sehingga pencarian "kaos" cocok
-- dengan semua produk (kueri terburuk). Idempoten terhadap basis data kosong; jangan dijalankan di
-- produksi.

INSERT INTO catalog_categories (id, parent_id, name, slug, position, active, created_at, updated_at)
SELECT gen_random_uuid(), NULL, 'Kategori ' || n, 'kategori-' || n, n, true, now(), now()
FROM generate_series(1, 10) AS n;

INSERT INTO catalog_products (id, category_id, name, slug, description, active, price_min, price_max, created_at, updated_at)
SELECT gen_random_uuid(),
       (SELECT id FROM catalog_categories WHERE slug = 'kategori-' || (1 + n % 10)),
       'Kaos Contoh ' || n,
       'kaos-contoh-' || n,
       'Deskripsi produk contoh nomor ' || n,
       true,
       10000 + (n % 50) * 1000,
       10000 + (n % 50) * 1000 + 40000,
       now() - (n || ' seconds')::interval,
       now()
FROM generate_series(1, 10000) AS n;

-- Lima varian per produk: harga dari price_min hingga price_max dengan selisih 10.000.
INSERT INTO catalog_variants (id, product_id, sku, options, options_key, label, price, weight_gram, active, position, created_at, updated_at)
SELECT gen_random_uuid(), p.id,
       'KAOS-' || substr(p.slug, 13) || '-' || v,
       jsonb_build_array(jsonb_build_object('name', 'Ukuran', 'value', 'U' || v)),
       'ukuran=u' || v,
       'U' || v,
       p.price_min + v * 10000,
       200, true, v, now(), now()
FROM catalog_products p, generate_series(0, 4) AS v
WHERE p.slug LIKE 'kaos-contoh-%';

ANALYZE catalog_categories;
ANALYZE catalog_products;
ANALYZE catalog_variants;
