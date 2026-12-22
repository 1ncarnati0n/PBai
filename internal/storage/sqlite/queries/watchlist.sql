-- name: UpsertWatch :exec
INSERT INTO watchlist (market, code, name, added_at) VALUES (?, ?, ?, ?)
ON CONFLICT (market, code) DO UPDATE SET name = excluded.name;

-- name: DeleteWatch :execrows
DELETE FROM watchlist WHERE market = ? AND code = ?;

-- name: ListWatch :many
SELECT * FROM watchlist ORDER BY added_at, market, code;
