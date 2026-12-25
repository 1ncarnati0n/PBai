-- name: InsertPaper :execrows
INSERT INTO papers (id, added_at, by_user, body) VALUES (?, ?, ?, ?) ON CONFLICT DO NOTHING;

-- name: ListPapers :many
SELECT * FROM papers ORDER BY added_at DESC, id;

-- name: InsertPaperNote :exec
INSERT INTO paper_notes (id, paper_id, at, text) VALUES (?, ?, ?, ?);

-- name: ListPaperNotes :many
SELECT * FROM paper_notes ORDER BY at, id;

-- name: InsertPaperFetch :exec
INSERT INTO paper_fetches (id, at, added, error) VALUES (?, ?, ?, ?);

-- name: ListPaperFetches :many
SELECT * FROM paper_fetches ORDER BY at DESC, id DESC LIMIT ?;

-- name: InsertResearchRun :exec
INSERT INTO research_runs (run_id, at, read, none) VALUES (?, ?, ?, ?);

-- name: ListResearchRuns :many
SELECT * FROM research_runs ORDER BY at DESC, run_id DESC;

-- name: InsertCandidate :exec
INSERT INTO candidates (id, run_id, at, body) VALUES (?, ?, ?, ?);

-- name: ListCandidates :many
SELECT * FROM candidates ORDER BY at DESC, id;

-- name: GetCandidate :one
SELECT * FROM candidates WHERE id = ?;
