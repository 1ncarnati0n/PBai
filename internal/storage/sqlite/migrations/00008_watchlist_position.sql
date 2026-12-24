-- +goose Up
-- The user's own order. Existing items keep the order they were added in.
ALTER TABLE watchlist ADD COLUMN position INTEGER NOT NULL DEFAULT 0;
UPDATE watchlist SET position = (
    SELECT COUNT(*) FROM watchlist AS w
    WHERE (w.added_at, w.market, w.code) <= (watchlist.added_at, watchlist.market, watchlist.code)
);

-- +goose Down
ALTER TABLE watchlist DROP COLUMN position;
