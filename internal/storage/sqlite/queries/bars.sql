-- name: InsertBarSet :exec
INSERT INTO bar_sets (id, market, code, provider, adjusted, captured_at) VALUES (?, ?, ?, ?, ?, ?);

-- name: InsertBar :exec
INSERT INTO bars (set_id, trade_date, open, high, low, close, volume) VALUES (?, ?, ?, ?, ?, ?, ?);

-- name: GetBarSet :one
SELECT * FROM bar_sets WHERE id = ?;

-- name: LatestAdjustedBarSetID :one
SELECT id FROM bar_sets WHERE market = ? AND code = ? AND adjusted = 1 ORDER BY captured_at DESC, id DESC LIMIT 1;

-- name: ListBars :many
SELECT * FROM bars WHERE set_id = ? ORDER BY trade_date;
