-- SPEC-011: produk, varian, dan gambar produk. Murni penambahan (expand).

CREATE TABLE catalog_products (
    id           uuid        PRIMARY KEY,
    category_id  uuid        NOT NULL REFERENCES catalog_categories (id) ON DELETE RESTRICT,
    name         text        NOT NULL CHECK (char_length(name) BETWEEN 1 AND 120 AND name = btrim(name)),
    slug         text        NOT NULL CHECK (char_length(slug) BETWEEN 1 AND 80 AND slug ~ '^[a-z0-9]+(-[a-z0-9]+)*$'),
    description  text        CHECK (description IS NULL OR char_length(description) <= 5000),
    active       boolean     NOT NULL DEFAULT true,
    price_min    bigint      CHECK (price_min > 0),
    price_max    bigint      CHECK (price_max >= price_min),
    created_at   timestamptz NOT NULL,
    updated_at   timestamptz NOT NULL,
    CHECK ((price_min IS NULL) = (price_max IS NULL))
);

CREATE UNIQUE INDEX catalog_products_slug_uidx ON catalog_products (slug);
CREATE INDEX catalog_products_category_idx ON catalog_products (category_id, id);
CREATE INDEX catalog_products_public_new_idx ON catalog_products (created_at DESC, id DESC)
    WHERE active AND price_min IS NOT NULL;
CREATE INDEX catalog_products_public_price_idx ON catalog_products (price_min, id)
    WHERE active AND price_min IS NOT NULL;
CREATE INDEX catalog_products_admin_idx ON catalog_products (updated_at DESC, id DESC);

CREATE TABLE catalog_variants (
    id           uuid        PRIMARY KEY,
    product_id   uuid        NOT NULL REFERENCES catalog_products (id) ON DELETE CASCADE,
    sku          text        NOT NULL CHECK (sku ~ '^[A-Z0-9][A-Z0-9._-]{0,39}$'),
    -- Daftar objek {"name", "value"} menurut urutan pilihan; jsonb objek tidak menjaga urutan.
    options      jsonb       NOT NULL CHECK (jsonb_typeof(options) = 'array'),
    options_key  text        NOT NULL,
    label        text        NOT NULL CHECK (char_length(label) BETWEEN 1 AND 200),
    price        bigint      NOT NULL CHECK (price > 0),
    weight_gram  integer     NOT NULL CHECK (weight_gram BETWEEN 1 AND 100000),
    active       boolean     NOT NULL DEFAULT true,
    position     integer     NOT NULL CHECK (position >= 0),
    created_at   timestamptz NOT NULL,
    updated_at   timestamptz NOT NULL
);

CREATE UNIQUE INDEX catalog_variants_sku_uidx ON catalog_variants (sku);
CREATE UNIQUE INDEX catalog_variants_options_uidx ON catalog_variants (product_id, options_key);
CREATE INDEX catalog_variants_product_idx ON catalog_variants (product_id, position);

CREATE TABLE catalog_images (
    id            uuid        PRIMARY KEY,
    product_id    uuid        REFERENCES catalog_products (id) ON DELETE CASCADE,
    position      integer     CHECK (position >= 0),
    alt           text        CHECK (alt IS NULL OR char_length(alt) <= 125),
    content_type  text        NOT NULL CHECK (content_type IN ('image/jpeg', 'image/png')),
    file_key      text        NOT NULL,
    width         integer     NOT NULL CHECK (width BETWEEN 1 AND 2000),
    height        integer     NOT NULL CHECK (height BETWEEN 1 AND 2000),
    bytes         integer     NOT NULL CHECK (bytes > 0),
    uploaded_by   uuid        NOT NULL,
    created_at    timestamptz NOT NULL,
    CHECK ((product_id IS NULL) = (position IS NULL))
);

CREATE UNIQUE INDEX catalog_images_position_uidx ON catalog_images (product_id, position)
    WHERE product_id IS NOT NULL;
CREATE INDEX catalog_images_staged_idx ON catalog_images (created_at) WHERE product_id IS NULL;
