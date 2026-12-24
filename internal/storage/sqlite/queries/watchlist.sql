-- name: UpsertWatch :exec
INSERT INTO watchlist (market, code, name, added_at, position)
VALUES (?, ?, ?, ?, (SELECT COALESCE(MAX(position), 0) + 1 FROM watchlist))
ON CONFLICT (market, code) DO UPDATE SET name = excluded.name;

-- name: DeleteWatch :execrows
DELETE FROM watchlist WHERE market = ? AND code = ?;

-- name: ListWatch :many
SELECT * FROM watchlist ORDER BY position, added_at, market, code;

-- name: PlaceWatch :execrows
UPDATE watchlist SET position = ?, group_name = ? WHERE market = ? AND code = ?;

-- name: ListWatchGroups :many
SELECT name FROM watch_groups ORDER BY position;

-- name: ClearWatchGroups :exec
DELETE FROM watch_groups;

-- name: InsertWatchGroup :exec
INSERT INTO watch_groups (name, position) VALUES (?, ?);
