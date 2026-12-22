-- +goose Up
-- What the user says a security follows. An asset of the rules table or a
-- security such as US:RGTI. Applied on read; stored snapshots do not change.
CREATE TABLE underlyings (
    market     TEXT NOT NULL CHECK (market IN ('KR', 'US')),
    code       TEXT NOT NULL CHECK (code = upper(code)),
    underlying TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    PRIMARY KEY (market, code)
) STRICT;

-- +goose Down
DROP TABLE underlyings;
