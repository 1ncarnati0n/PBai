-- +goose Up
-- One download of a security's daily bars. Append-only: a refresh stores the
-- whole window again, because a split rewrites every earlier adjusted price.
CREATE TABLE bar_sets (
    id          TEXT    PRIMARY KEY,
    market      TEXT    NOT NULL CHECK (market IN ('KR', 'US')),
    code        TEXT    NOT NULL CHECK (code = upper(code)),
    provider    TEXT    NOT NULL,
    adjusted    INTEGER NOT NULL CHECK (adjusted IN (0, 1)),
    captured_at TEXT    NOT NULL -- UTC, fixed width, so text order is time order
) STRICT;
CREATE INDEX bar_sets_latest ON bar_sets (market, code, adjusted, captured_at, id);

CREATE TABLE bars (
    set_id     TEXT NOT NULL REFERENCES bar_sets (id),
    trade_date TEXT NOT NULL, -- YYYY-MM-DD in the market's own zone
    open       TEXT NOT NULL,
    high       TEXT NOT NULL,
    low        TEXT NOT NULL,
    close      TEXT NOT NULL,
    volume     TEXT NOT NULL,
    PRIMARY KEY (set_id, trade_date)
) STRICT, WITHOUT ROWID;

-- +goose Down
DROP TABLE bars;
DROP TABLE bar_sets;
