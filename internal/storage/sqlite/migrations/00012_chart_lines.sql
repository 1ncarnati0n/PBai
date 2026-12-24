-- +goose Up
-- Lines the user drew on a security's chart. Prices are as adjusted when it was
-- drawn: ref_close is the close of ref_date then, which tells how far a later
-- split has moved the past.
CREATE TABLE chart_lines (
    id         TEXT PRIMARY KEY,
    market     TEXT NOT NULL CHECK (market IN ('KR', 'US')),
    code       TEXT NOT NULL CHECK (code = upper(code)),
    kind       TEXT NOT NULL CHECK (kind IN ('horizontal', 'trend')),
    date1      TEXT NOT NULL,
    price1     TEXT NOT NULL,
    date2      TEXT,
    price2     TEXT,
    ref_date   TEXT NOT NULL,
    ref_close  TEXT NOT NULL,
    created_at TEXT NOT NULL, -- UTC, fixed width; the list order
    CHECK ((kind = 'trend') = (date2 IS NOT NULL) AND (date2 IS NULL) = (price2 IS NULL))
) STRICT;
CREATE INDEX chart_lines_security ON chart_lines (market, code, created_at);

-- +goose Down
DROP TABLE chart_lines;
