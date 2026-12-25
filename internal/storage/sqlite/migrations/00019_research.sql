-- +goose Up
-- Sources of ideas for strategies: metadata only, never a full text. Everything here is append-only.
CREATE TABLE papers (
    id       TEXT PRIMARY KEY, -- doi:…, arxiv:… or isbn:…
    added_at TEXT NOT NULL,
    by_user  INTEGER NOT NULL,
    body     TEXT NOT NULL -- JSON
) STRICT;
CREATE INDEX papers_added ON papers (added_at);

CREATE TABLE paper_notes (
    id       TEXT PRIMARY KEY,
    paper_id TEXT NOT NULL REFERENCES papers (id),
    at       TEXT NOT NULL,
    text     TEXT NOT NULL
) STRICT;

CREATE TABLE paper_fetches (
    id    TEXT PRIMARY KEY,
    at    TEXT NOT NULL,
    added INTEGER NOT NULL,
    error TEXT NOT NULL
) STRICT;

CREATE TABLE research_runs (
    run_id TEXT PRIMARY KEY REFERENCES agent_runs (id),
    at     TEXT NOT NULL,
    read   TEXT NOT NULL, -- JSON list of paper ids
    none   TEXT NOT NULL
) STRICT;

-- Screened-out ones too: what was made up is part of the record.
CREATE TABLE candidates (
    id     TEXT PRIMARY KEY,
    run_id TEXT NOT NULL REFERENCES research_runs (run_id),
    at     TEXT NOT NULL,
    body   TEXT NOT NULL -- JSON
) STRICT;

-- +goose Down
DROP TABLE candidates;
DROP TABLE research_runs;
DROP TABLE paper_fetches;
DROP TABLE paper_notes;
DROP TABLE papers;
