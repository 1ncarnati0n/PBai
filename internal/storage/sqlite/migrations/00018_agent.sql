-- +goose Up
-- One question to the agent each.
CREATE TABLE agent_runs (
    id              TEXT PRIMARY KEY,
    conversation_id TEXT NOT NULL,
    account_id      TEXT NOT NULL,
    topic           TEXT NOT NULL,
    started_at      TEXT NOT NULL,
    question        TEXT NOT NULL
) STRICT;
CREATE INDEX agent_runs_conversation ON agent_runs (conversation_id, started_at);

-- What was sent, called, paid and answered, append-only. A month's spending is read from here.
CREATE TABLE agent_events (
    id     TEXT PRIMARY KEY,
    run_id TEXT NOT NULL REFERENCES agent_runs (id),
    at     TEXT NOT NULL,
    kind   TEXT NOT NULL,
    body   TEXT NOT NULL -- JSON
) STRICT;
CREATE INDEX agent_events_run ON agent_events (run_id, at, id);
CREATE INDEX agent_events_kind ON agent_events (kind, at);

CREATE TABLE agent_settings (
    version           INTEGER PRIMARY KEY,
    saved_at          TEXT NOT NULL,
    monthly_limit_usd TEXT NOT NULL
) STRICT;

-- What the user did with each lesson, append-only. How well one is known is read from here.
CREATE TABLE learning_events (
    id    TEXT PRIMARY KEY,
    topic TEXT NOT NULL,
    at    TEXT NOT NULL,
    kind  TEXT NOT NULL,
    body  TEXT NOT NULL -- JSON, or empty
) STRICT;
CREATE INDEX learning_events_order ON learning_events (at, id);

-- +goose Down
DROP TABLE learning_events;
DROP TABLE agent_settings;
DROP TABLE agent_events;
DROP TABLE agent_runs;
