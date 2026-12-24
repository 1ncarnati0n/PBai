-- name: UpsertWatch :exec
INSERT INTO watchlist (market, code, name, added_at, position)
VALUES (?, ?, ?, ?, (SELECT COALESCE(MAX(position), 0) + 1 FROM watchlist))
ON CONFLICT (market, code) DO UPDATE SET name = excluded.name;

-- name: DeleteWatch :execrows
DELETE FROM watchlist WHERE market = ? AND code = ?;

-- name: ListWatch :many
SELECT * FROM watchlist ORDER BY position, added_at, market, code;

-- name: SetWatchPosition :execrows
UPDATE watchlist SET position = ? WHERE market = ? AND code = ?;
