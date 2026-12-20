-- Sah: hanya tabel berawalan sales_.
CREATE TABLE sales_orders (id uuid PRIMARY KEY, created_at timestamptz NOT NULL);
SELECT o.id FROM sales_orders o JOIN sales_order_items i ON i.order_id = o.id;
UPDATE sales_orders SET created_at = now() WHERE id = $1;
