-- name: InsertHistorySet :exec
INSERT INTO history_sets (id, key, provider, source, captured_at, points) VALUES (?, ?, ?, ?, ?, ?);

-- name: LatestHistorySet :one
SELECT * FROM history_sets WHERE key = ? ORDER BY captured_at DESC, id DESC LIMIT 1;

-- name: InsertBacktest :exec
INSERT INTO backtests (id, created_at, engine, spec, sets, result) VALUES (?, ?, ?, ?, ?, ?);

-- name: GetBacktest :one
SELECT * FROM backtests WHERE id = ?;

-- name: ListBacktests :many
SELECT * FROM backtests ORDER BY created_at DESC, id DESC LIMIT ?;

-- name: CountBacktestSpecs :one
SELECT count(DISTINCT spec) FROM backtests;
