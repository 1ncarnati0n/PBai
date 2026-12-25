-- name: InsertAgentRun :exec
INSERT INTO agent_runs (id, conversation_id, account_id, topic, started_at, question) VALUES (?, ?, ?, ?, ?, ?);

-- name: GetAgentRun :one
SELECT * FROM agent_runs WHERE id = ?;

-- name: ListAgentRuns :many
SELECT * FROM agent_runs ORDER BY started_at DESC, id DESC LIMIT ?;

-- name: ListConversationRuns :many
SELECT * FROM agent_runs WHERE conversation_id = ? ORDER BY started_at, id;

-- name: InsertAgentEvent :exec
INSERT INTO agent_events (id, run_id, at, kind, body) VALUES (?, ?, ?, ?, ?);

-- name: ListAgentEvents :many
SELECT * FROM agent_events WHERE run_id = ? ORDER BY at, id;

-- name: ListAgentPayments :many
SELECT * FROM agent_events WHERE kind IN ('call', 'used') AND at >= ? ORDER BY at, id;

-- name: InsertAgentSettings :execrows
INSERT INTO agent_settings (version, saved_at, monthly_limit_usd) VALUES (?, ?, ?) ON CONFLICT DO NOTHING;

-- name: LatestAgentSettings :one
SELECT * FROM agent_settings ORDER BY version DESC LIMIT 1;

-- name: InsertLearningEvent :exec
INSERT INTO learning_events (id, topic, at, kind, body) VALUES (?, ?, ?, ?, ?);

-- name: ListLearningEvents :many
SELECT * FROM learning_events ORDER BY at, id;
