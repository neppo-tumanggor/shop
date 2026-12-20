-- SPEC-004: tabel outbox untuk pola transactional outbox (ADR-009).
-- Waktu (created_at, updated_at, dst.) selalu diisi aplikasi dari Clock, bukan DEFAULT now().

CREATE TABLE outbox_events (
    id               uuid        PRIMARY KEY,                       -- EventId (UUID v7 dari aplikasi); kunci idempotensi Consumer
    event_type       text        NOT NULL CHECK (event_type ~ '^[A-Z][A-Za-z0-9]{2,63}$'),
    event_version    smallint    NOT NULL CHECK (event_version >= 1),
    occurred_at      timestamptz NOT NULL,
    actor_kind       text        NOT NULL CHECK (actor_kind IN ('admin', 'customer', 'system')),
    actor_id         uuid,
    payload          jsonb       NOT NULL CHECK (jsonb_typeof(payload) = 'object'),
    delivered_to     text[]      NOT NULL DEFAULT '{}',             -- nama Consumer yang sudah berhasil
    attempts         integer     NOT NULL DEFAULT 0 CHECK (attempts >= 0),
    next_attempt_at  timestamptz NOT NULL,
    locked_until     timestamptz,                                   -- Lease
    last_error_code  text,
    processed_at     timestamptz,
    dead_at          timestamptz,
    created_at       timestamptz NOT NULL,
    updated_at       timestamptz NOT NULL,
    CHECK ((actor_kind = 'system') = (actor_id IS NULL)),
    CHECK (NOT (processed_at IS NOT NULL AND dead_at IS NOT NULL))
);

-- Antrean kerja: hanya baris yang masih menunggu.
CREATE INDEX outbox_events_pending_idx ON outbox_events (next_attempt_at, id)
    WHERE processed_at IS NULL AND dead_at IS NULL;
-- Pembersihan dan statistik.
CREATE INDEX outbox_events_processed_idx ON outbox_events (processed_at) WHERE processed_at IS NOT NULL;
CREATE INDEX outbox_events_dead_idx      ON outbox_events (dead_at)      WHERE dead_at IS NOT NULL;
