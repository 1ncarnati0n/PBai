-- name: InsertPrinciples :execrows
INSERT INTO principles (version, saved_at, body) VALUES (?, ?, ?)
ON CONFLICT (version) DO NOTHING;

-- name: ListPrinciples :many
SELECT * FROM principles ORDER BY version DESC;
