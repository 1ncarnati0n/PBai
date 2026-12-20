-- name: GetWorkspace :one
SELECT id, schema_version, layout, updated_at
FROM workspaces
WHERE id = ?;

-- name: UpsertWorkspace :exec
INSERT INTO workspaces (id, schema_version, layout, updated_at)
VALUES (?, ?, ?, ?)
ON CONFLICT (id) DO UPDATE SET
    schema_version = excluded.schema_version,
    layout         = excluded.layout,
    updated_at     = excluded.updated_at;
