-- name: UpsertConcentrationLimit :exec
INSERT INTO concentration_limits (underlying, max_pct, updated_at) VALUES (?, ?, ?)
ON CONFLICT (underlying) DO UPDATE SET max_pct = excluded.max_pct, updated_at = excluded.updated_at;

-- name: DeleteConcentrationLimit :execrows
DELETE FROM concentration_limits WHERE underlying = ?;

-- name: ListConcentrationLimits :many
SELECT * FROM concentration_limits ORDER BY underlying;
