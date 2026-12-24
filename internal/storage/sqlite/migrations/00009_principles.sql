-- +goose Up
-- Every saved version of the user's investment principles. Append-only: a
-- change is a new row, so what applied on a past day stays readable. The body is
-- JSON because it is always read and written whole.
CREATE TABLE principles (
    version  INTEGER PRIMARY KEY CHECK (version > 0),
    saved_at TEXT NOT NULL,
    body     TEXT NOT NULL CHECK (json_valid(body))
) STRICT;

-- +goose Down
DROP TABLE principles;
