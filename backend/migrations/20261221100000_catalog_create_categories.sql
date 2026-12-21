-- SPEC-010: tabel kategori produk (hierarki dua tingkat). Murni penambahan (expand).

CREATE TABLE catalog_categories (
    id           uuid        PRIMARY KEY,
    parent_id    uuid        REFERENCES catalog_categories (id) ON DELETE RESTRICT,
    name         text        NOT NULL CHECK (char_length(name) BETWEEN 1 AND 80 AND name = btrim(name)),
    slug         text        NOT NULL CHECK (char_length(slug) BETWEEN 1 AND 80 AND slug ~ '^[a-z0-9]+(-[a-z0-9]+)*$'),
    description  text        CHECK (description IS NULL OR char_length(description) <= 500),
    position     integer     NOT NULL CHECK (position >= 0),
    active       boolean     NOT NULL DEFAULT true,
    created_at   timestamptz NOT NULL,
    updated_at   timestamptz NOT NULL,
    CHECK (parent_id IS DISTINCT FROM id)
);

CREATE UNIQUE INDEX catalog_categories_slug_uidx ON catalog_categories (slug);
CREATE UNIQUE INDEX catalog_categories_sibling_name_uidx
    ON catalog_categories (COALESCE(parent_id, '00000000-0000-0000-0000-000000000000'::uuid), lower(name));
CREATE INDEX catalog_categories_parent_idx ON catalog_categories (parent_id, position, id);

-- Pengaman kedalaman: induk harus kategori utama, dan kategori yang punya anak tidak boleh berinduk.
CREATE FUNCTION catalog_categories_check_depth() RETURNS trigger AS $$
BEGIN
    IF NEW.parent_id IS NOT NULL THEN
        IF EXISTS (SELECT 1 FROM catalog_categories WHERE id = NEW.parent_id AND parent_id IS NOT NULL) THEN
            RAISE EXCEPTION 'catalog_category_depth' USING ERRCODE = 'P0001';
        END IF;
        IF EXISTS (SELECT 1 FROM catalog_categories WHERE parent_id = NEW.id) THEN
            RAISE EXCEPTION 'catalog_category_depth' USING ERRCODE = 'P0001';
        END IF;
    END IF;
    RETURN NEW;
END $$ LANGUAGE plpgsql;

CREATE TRIGGER catalog_categories_depth BEFORE INSERT OR UPDATE OF parent_id ON catalog_categories
    FOR EACH ROW EXECUTE FUNCTION catalog_categories_check_depth();
