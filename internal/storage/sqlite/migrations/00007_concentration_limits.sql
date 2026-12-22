-- +goose Up
-- The user's own limits on one underlying's exposure, in percent of total
-- assets. 'default' applies to every underlying without a row of its own.
CREATE TABLE concentration_limits (
    underlying TEXT PRIMARY KEY,
    max_pct    TEXT NOT NULL,
    updated_at TEXT NOT NULL
) STRICT;

-- +goose Down
DROP TABLE concentration_limits;
