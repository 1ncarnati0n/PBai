-- +goose Up
-- Securities the user follows. The name is the listed one when it was added.
CREATE TABLE watchlist (
    market   TEXT NOT NULL CHECK (market IN ('KR', 'US')),
    code     TEXT NOT NULL CHECK (code = upper(code)),
    name     TEXT NOT NULL,
    added_at TEXT NOT NULL, -- UTC, fixed width; the list order
    PRIMARY KEY (market, code)
) STRICT;

-- +goose Down
DROP TABLE watchlist;
