-- +goose Up
-- The user's groups of watched securities. An item without one has ''.
CREATE TABLE watch_groups (
    name     TEXT PRIMARY KEY CHECK (name <> ''),
    position INTEGER NOT NULL
) STRICT;
ALTER TABLE watchlist ADD COLUMN group_name TEXT NOT NULL DEFAULT '';

-- +goose Down
ALTER TABLE watchlist DROP COLUMN group_name;
DROP TABLE watch_groups;
