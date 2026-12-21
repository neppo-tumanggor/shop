-- SPEC-006: akses admin (pengguna, Session, Challenge, dan Throttle login).
-- Waktu (created_at, updated_at, dst.) selalu diisi aplikasi dari Clock, bukan DEFAULT now().
-- Tidak ada baris admin_users yang dihapus: akun hanya dinonaktifkan karena event dan audit
-- merujuk id-nya.

CREATE TABLE admin_users (
    id                    uuid        PRIMARY KEY,                  -- AdminUserId (UUID v7 dari aplikasi)
    email                 text        NOT NULL CHECK (email = lower(email) AND length(email) BETWEEN 3 AND 254),
    name                  text        NOT NULL CHECK (length(name) BETWEEN 1 AND 100),
    role                  text        NOT NULL CHECK (role IN ('owner', 'admin', 'staff')),
    active                boolean     NOT NULL DEFAULT true,
    password_hash         text        NOT NULL,                     -- Argon2id, format PHC
    must_change_password  boolean     NOT NULL DEFAULT true,
    totp_secret_sealed    bytea,                                    -- AES-256-GCM (secret-box), AAD = id
    totp_state            text        NOT NULL DEFAULT 'none' CHECK (totp_state IN ('none', 'pending', 'active')),
    totp_last_step        bigint,                                   -- anti-pakai-ulang kode TOTP
    created_at            timestamptz NOT NULL,
    updated_at            timestamptz NOT NULL,
    CHECK ((totp_state = 'none') = (totp_secret_sealed IS NULL))
);
CREATE UNIQUE INDEX admin_users_email_uidx ON admin_users (email);
CREATE INDEX admin_users_owner_idx ON admin_users (role) WHERE role = 'owner' AND active;

CREATE TABLE admin_sessions (
    id               uuid        PRIMARY KEY,
    admin_user_id    uuid        NOT NULL REFERENCES admin_users (id),
    token_hash       bytea       NOT NULL CHECK (length(token_hash) = 32),      -- SHA-256 token cookie
    csrf_token_hash  bytea       NOT NULL CHECK (length(csrf_token_hash) = 32), -- SHA-256 CSRF_Token
    ip_masked        text        NOT NULL,                                      -- tanpa oktet terakhir
    user_agent       text        NOT NULL CHECK (length(user_agent) <= 200),
    last_seen_at     timestamptz NOT NULL,
    expires_at       timestamptz NOT NULL,                                      -- batas mutlak (24 jam)
    created_at       timestamptz NOT NULL,
    updated_at       timestamptz NOT NULL
);
CREATE UNIQUE INDEX admin_sessions_token_uidx ON admin_sessions (token_hash);
CREATE INDEX admin_sessions_user_idx ON admin_sessions (admin_user_id, last_seen_at);
CREATE INDEX admin_sessions_expiry_idx ON admin_sessions (expires_at);

CREATE TABLE admin_challenges (
    id               uuid        PRIMARY KEY,
    admin_user_id    uuid        NOT NULL REFERENCES admin_users (id),
    token_hash       bytea       NOT NULL CHECK (length(token_hash) = 32),
    attempts         smallint    NOT NULL DEFAULT 0 CHECK (attempts BETWEEN 0 AND 5),
    expires_at       timestamptz NOT NULL,                                      -- 5 menit
    created_at       timestamptz NOT NULL,
    updated_at       timestamptz NOT NULL
);
CREATE UNIQUE INDEX admin_challenges_token_uidx ON admin_challenges (token_hash);
CREATE INDEX admin_challenges_user_idx ON admin_challenges (admin_user_id);
CREATE INDEX admin_challenges_expiry_idx ON admin_challenges (expires_at);

CREATE TABLE admin_login_throttle (
    key_hash         bytea       PRIMARY KEY CHECK (length(key_hash) = 33),     -- 1 byte jenis ('a' akun, 'i' IP) + SHA-256
    failures         integer     NOT NULL DEFAULT 0 CHECK (failures >= 0),
    window_start     timestamptz NOT NULL,
    locked_until     timestamptz,
    updated_at       timestamptz NOT NULL
);
CREATE INDEX admin_login_throttle_updated_idx ON admin_login_throttle (updated_at);
