-- Reporting boleh membaca tabel mana saja, tetapi tidak boleh menulis ke tabel konteks lain.
SELECT count(*) FROM sales_orders;
CREATE VIEW report_daily AS SELECT 1;
UPDATE sales_orders SET created_at = now();
