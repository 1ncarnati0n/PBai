-- name: InsertTargets :execrows
INSERT INTO targets (account_id, version, saved_at, body) VALUES (?, ?, ?, ?)
ON CONFLICT (account_id, version) DO NOTHING;

-- name: LatestTargets :one
SELECT * FROM targets WHERE account_id = ? ORDER BY version DESC LIMIT 1;
