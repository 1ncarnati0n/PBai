-- name: UpsertUnderlying :exec
INSERT INTO underlyings (market, code, underlying, updated_at) VALUES (?, ?, ?, ?)
ON CONFLICT (market, code) DO UPDATE SET underlying = excluded.underlying, updated_at = excluded.updated_at;

-- name: DeleteUnderlying :execrows
DELETE FROM underlyings WHERE market = ? AND code = ?;

-- name: ListUnderlyings :many
SELECT * FROM underlyings ORDER BY market, code;
