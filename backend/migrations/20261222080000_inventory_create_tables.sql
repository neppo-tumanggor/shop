-- SPEC-012: inventori (stok, reservasi, buku mutasi). Murni penambahan (expand).
-- Tanpa kunci asing lintas konteks; keterkaitan dijaga lewat VariantLifecycle di aplikasi.

CREATE TABLE inventory_stock (
    variant_id           uuid        PRIMARY KEY,
    on_hand              integer     NOT NULL DEFAULT 0 CHECK (on_hand >= 0 AND on_hand <= 100000000),
    reserved             integer     NOT NULL DEFAULT 0 CHECK (reserved >= 0),
    available            integer     GENERATED ALWAYS AS (on_hand - reserved) STORED,
    low_stock_threshold  integer     CHECK (low_stock_threshold IS NULL OR low_stock_threshold BETWEEN 0 AND 100000),
    created_at           timestamptz NOT NULL,
    updated_at           timestamptz NOT NULL,
    CONSTRAINT inventory_stock_reserved_le_on_hand CHECK (reserved <= on_hand)
);
CREATE INDEX inventory_stock_available_idx ON inventory_stock (available, variant_id);

CREATE TABLE inventory_reservations (
    id           uuid        PRIMARY KEY,
    order_id     uuid        NOT NULL,
    variant_id   uuid        NOT NULL,
    quantity     integer     NOT NULL CHECK (quantity BETWEEN 1 AND 1000),
    status       text        NOT NULL CHECK (status IN ('reserved', 'committed', 'released', 'restocked')),
    created_at   timestamptz NOT NULL,
    updated_at   timestamptz NOT NULL,
    CONSTRAINT inventory_reservations_order_variant_uidx UNIQUE (order_id, variant_id)
);
CREATE INDEX inventory_reservations_open_idx ON inventory_reservations (variant_id) WHERE status = 'reserved';

CREATE TABLE inventory_movements (
    id              uuid        PRIMARY KEY,
    variant_id      uuid        NOT NULL,
    kind            text        NOT NULL CHECK (kind IN ('initial', 'adjust', 'reserve', 'release', 'commit', 'restock', 'removed')),
    delta_on_hand   integer     NOT NULL,
    delta_reserved  integer     NOT NULL,
    on_hand_after   integer     NOT NULL CHECK (on_hand_after >= 0),
    reserved_after  integer     NOT NULL CHECK (reserved_after >= 0),
    order_id        uuid,
    admin_id        uuid,
    note            text        CHECK (note IS NULL OR char_length(note) <= 200),
    created_at      timestamptz NOT NULL
);
CREATE INDEX inventory_movements_variant_idx ON inventory_movements (variant_id, created_at DESC, id DESC);

-- Data awal (R3.5, R14.3): stok 0 untuk setiap varian yang sudah ada. Satu-satunya tempat berkas ini
-- membaca tabel konteks lain; hanya menyalin id, tanpa kunci asing (pengecualian tercatat di
-- tests/architecture.rs).
INSERT INTO inventory_stock (variant_id, created_at, updated_at)
SELECT id, now(), now() FROM catalog_variants;
INSERT INTO inventory_movements (id, variant_id, kind, delta_on_hand, delta_reserved, on_hand_after, reserved_after, created_at)
SELECT gen_random_uuid(), id, 'initial', 0, 0, 0, 0, now() FROM catalog_variants;
