-- +goose Up
-- The one data source this file belongs to; a server of another source refuses to open it.
CREATE TABLE meta (
    id     INTEGER PRIMARY KEY CHECK (id = 1),
    source TEXT    NOT NULL CHECK (source IN ('mock', 'live'))
) STRICT;

-- provider_ref is the provider's own handle, never the raw account number.
CREATE TABLE accounts (
    id           TEXT PRIMARY KEY,
    provider_ref TEXT NOT NULL UNIQUE,
    masked       TEXT NOT NULL,
    created_at   TEXT NOT NULL
) STRICT;

-- Append-only: a snapshot and its rows are inserted together and never changed.
CREATE TABLE snapshots (
    id          TEXT PRIMARY KEY,
    account_id  TEXT NOT NULL REFERENCES accounts (id),
    captured_at TEXT NOT NULL -- UTC, fixed width, so text order is time order
) STRICT;
CREATE INDEX snapshots_latest ON snapshots (account_id, captured_at, id);

-- Amounts are decimal text. No classification columns: it is applied on read.
CREATE TABLE snapshot_holdings (
    snapshot_id TEXT    NOT NULL REFERENCES snapshots (id),
    position    INTEGER NOT NULL,
    market      TEXT    NOT NULL CHECK (market IN ('KR', 'US')),
    code        TEXT    NOT NULL,
    name        TEXT    NOT NULL,
    currency    TEXT    NOT NULL CHECK (currency IN ('KRW', 'USD')),
    quantity    TEXT    NOT NULL,
    avg_price   TEXT    NOT NULL,
    last_price  TEXT    NOT NULL,
    evaluation  TEXT    NOT NULL,
    purchase    TEXT    NOT NULL,
    profit_loss TEXT    NOT NULL,
    PRIMARY KEY (snapshot_id, position),
    UNIQUE (snapshot_id, market, code)
) STRICT;

-- One row per lookup. A failed cash lookup has a NULL value, never '0';
-- a failed fx lookup keeps the fallback rate that was used.
CREATE TABLE snapshot_items (
    snapshot_id TEXT NOT NULL REFERENCES snapshots (id),
    item        TEXT NOT NULL CHECK (item IN ('cash:KRW', 'cash:USD', 'fx')),
    status      TEXT NOT NULL CHECK (status IN ('ok', 'failed', 'duplicate')),
    value       TEXT,
    detail      TEXT NOT NULL,
    PRIMARY KEY (snapshot_id, item),
    CHECK (status <> 'ok' OR value IS NOT NULL)
) STRICT;

-- The user's manual classifications. The track follows the asset class, so it is not stored.
CREATE TABLE classifications (
    market      TEXT NOT NULL CHECK (market IN ('KR', 'US')),
    code        TEXT NOT NULL CHECK (code = upper(code)),
    asset_class TEXT NOT NULL,
    fx_exposure TEXT NOT NULL,
    updated_at  TEXT NOT NULL,
    PRIMARY KEY (market, code)
) STRICT;

-- +goose Down
DROP TABLE classifications;
DROP TABLE snapshot_items;
DROP TABLE snapshot_holdings;
DROP TABLE snapshots;
DROP TABLE accounts;
DROP TABLE meta;
