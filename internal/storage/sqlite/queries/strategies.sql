-- name: InsertStrategy :exec
INSERT INTO strategies (id, created_at, record) VALUES (?, ?, ?);

-- name: ListStrategies :many
SELECT * FROM strategies ORDER BY created_at DESC, id DESC;

-- name: InsertStrategyEvent :exec
INSERT INTO strategy_events (id, strategy_id, at, kind, body) VALUES (?, ?, ?, ?, ?);

-- name: ListStrategyEvents :many
SELECT * FROM strategy_events ORDER BY at, id;

-- name: InsertPaperDay :exec
INSERT INTO paper_days (strategy_id, date, recorded_at, levels, value) VALUES (?, ?, ?, ?, ?);

-- name: ListPaperDays :many
SELECT * FROM paper_days WHERE strategy_id = ? ORDER BY date;
