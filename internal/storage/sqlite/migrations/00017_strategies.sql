-- +goose Up
-- What was written down before a strategy was judged. Never updated: a changed card is another strategy.
CREATE TABLE strategies (
    id         TEXT PRIMARY KEY,
    created_at TEXT NOT NULL,
    record     TEXT NOT NULL -- JSON
) STRICT;

-- Everything that happened to them, append-only. Where each stands is read from here.
CREATE TABLE strategy_events (
    id          TEXT PRIMARY KEY,
    strategy_id TEXT NOT NULL REFERENCES strategies (id),
    at          TEXT NOT NULL,
    kind        TEXT NOT NULL,
    body        TEXT NOT NULL -- JSON
) STRICT;
CREATE INDEX strategy_events_order ON strategy_events (at, id);

-- Prices as they were seen, and what the run was worth, one row a trading day.
CREATE TABLE paper_days (
    strategy_id TEXT NOT NULL REFERENCES strategies (id),
    date        TEXT NOT NULL,
    recorded_at TEXT NOT NULL,
    levels      TEXT NOT NULL, -- JSON: asset to price
    value       REAL NOT NULL,
    PRIMARY KEY (strategy_id, date)
) STRICT;

-- +goose Down
DROP TABLE paper_days;
DROP TABLE strategy_events;
DROP TABLE strategies;
