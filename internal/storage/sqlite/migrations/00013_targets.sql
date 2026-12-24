-- +goose Up
-- Every saved version of an account's target weights. Append-only, as principles.
CREATE TABLE targets (
    account_id TEXT NOT NULL REFERENCES accounts (id),
    version    INTEGER NOT NULL CHECK (version > 0),
    saved_at   TEXT NOT NULL,
    body       TEXT NOT NULL CHECK (json_valid(body)),
    PRIMARY KEY (account_id, version)
) STRICT;

-- +goose Down
DROP TABLE targets;
