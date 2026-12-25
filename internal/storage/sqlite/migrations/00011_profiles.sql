-- +goose Up
-- Every saved version of what the user says about themselves. Append-only, as principles.
CREATE TABLE profiles (
    version     INTEGER PRIMARY KEY CHECK (version > 0),
    saved_at    TEXT NOT NULL,
    name        TEXT NOT NULL,
    birth_year  INTEGER,
    income_band TEXT NOT NULL CHECK (income_band IN ('unknown', 'low', 'high'))
) STRICT;

-- +goose Down
DROP TABLE profiles;
