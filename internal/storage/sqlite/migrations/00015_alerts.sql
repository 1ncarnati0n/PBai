-- +goose Up
-- What the server noticed. Rows are never deleted: closing or reading one only
-- stamps it. One thing has at most one open alert, so it is told once.
CREATE TABLE alerts (
    id         TEXT PRIMARY KEY,
    account_id TEXT NOT NULL, -- '' when it is not about one account
    kind       TEXT NOT NULL,
    subject    TEXT NOT NULL,
    message    TEXT NOT NULL,
    opened_at  TEXT NOT NULL,
    closed_at  TEXT,
    read_at    TEXT
) STRICT;
CREATE UNIQUE INDEX alerts_open ON alerts (account_id, kind, subject) WHERE closed_at IS NULL;
CREATE INDEX alerts_opened ON alerts (opened_at);

-- Changes that add risk, asked for during a fall. Asked again after the wait, they go through.
CREATE TABLE risk_requests (
    id           TEXT PRIMARY KEY,
    subject      TEXT NOT NULL,
    level        TEXT, -- how much risk was asked for; NULL when it could not be computed
    requested_at TEXT NOT NULL
) STRICT;

-- +goose Down
DROP TABLE risk_requests;
DROP TABLE alerts;
