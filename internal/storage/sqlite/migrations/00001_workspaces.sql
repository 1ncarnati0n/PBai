-- +goose Up
-- Dockview layouts, saved by the frontend. The layout JSON format belongs to
-- the frontend; the backend only checks its schema version and that it is JSON.
CREATE TABLE workspaces (
    id             TEXT    PRIMARY KEY CHECK (length(id) BETWEEN 1 AND 64),
    schema_version INTEGER NOT NULL,
    layout         TEXT    NOT NULL CHECK (json_valid(layout)),
    updated_at     TEXT    NOT NULL
) STRICT;

-- +goose Down
DROP TABLE workspaces;
