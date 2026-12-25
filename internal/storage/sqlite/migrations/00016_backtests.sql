-- +goose Up
-- One download of a long history series, as published. Append-only: the
-- publisher may revise the past, and a backtest names the sets it read.
CREATE TABLE history_sets (
    id          TEXT PRIMARY KEY,
    key         TEXT NOT NULL,
    provider    TEXT NOT NULL,
    source      TEXT NOT NULL,
    captured_at TEXT NOT NULL, -- UTC, fixed width
    points      TEXT NOT NULL  -- lines of date,value; always read whole
) STRICT;
CREATE INDEX history_sets_latest ON history_sets (key, captured_at, id);

-- Every backtest ever run. Never updated or deleted: how many were tried is part of what a result means.
CREATE TABLE backtests (
    id         TEXT    PRIMARY KEY,
    created_at TEXT    NOT NULL,
    engine     INTEGER NOT NULL,
    spec       TEXT    NOT NULL, -- normalised JSON: equal attempts have equal text
    sets       TEXT    NOT NULL, -- JSON list of history_sets ids
    result     TEXT    NOT NULL  -- JSON
) STRICT;
CREATE INDEX backtests_newest ON backtests (created_at, id);

-- +goose Down
DROP TABLE backtests;
DROP TABLE history_sets;
