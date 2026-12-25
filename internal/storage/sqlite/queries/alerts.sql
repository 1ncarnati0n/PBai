-- name: InsertAlert :exec
INSERT INTO alerts (id, account_id, kind, subject, message, opened_at) VALUES (?, ?, ?, ?, ?, ?)
ON CONFLICT DO NOTHING;

-- name: OpenAlerts :many
SELECT * FROM alerts WHERE closed_at IS NULL ORDER BY opened_at DESC, id DESC;

-- name: RecentAlerts :many
SELECT * FROM alerts ORDER BY closed_at IS NOT NULL, opened_at DESC, id DESC LIMIT ?;

-- name: CloseAlert :exec
UPDATE alerts SET closed_at = ? WHERE id = ? AND closed_at IS NULL;

-- name: ReadAlert :exec
UPDATE alerts SET read_at = ? WHERE id = ? AND read_at IS NULL;

-- name: CountUnreadAlerts :one
SELECT count(*) FROM alerts WHERE read_at IS NULL;

-- name: InsertRiskRequest :exec
INSERT INTO risk_requests (id, subject, level, requested_at) VALUES (?, ?, ?, ?);

-- name: RiskRequests :many
SELECT * FROM risk_requests WHERE subject = ? ORDER BY requested_at;
