-- Tidak sah: menyentuh tabel konteks lain dan tabel tanpa awalan.
SELECT p.id FROM catalog_products p;
INSERT INTO orders (id) VALUES ($1);
UPDATE inventory_stock SET quantity = quantity - 1;
