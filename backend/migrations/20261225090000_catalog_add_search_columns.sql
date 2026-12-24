-- SPEC-013: kolom turunan untuk pencarian toko. Murni penambahan (expand); tidak pernah muncul di API.
-- Dijaga PostgreSQL sehingga mengganti nama kategori langsung berlaku tanpa menyelaraskan produk.
-- Penambahan kolom turunan menulis ulang tabel sambil menguncinya (di bawah satu detik pada 10.000 baris).

ALTER TABLE catalog_products
    ADD COLUMN name_search text GENERATED ALWAYS AS (lower(normalize(name, NFKC))) STORED;

ALTER TABLE catalog_categories
    ADD COLUMN name_search text GENERATED ALWAYS AS (lower(normalize(name, NFKC))) STORED;
