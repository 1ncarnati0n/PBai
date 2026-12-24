-- name: InsertProfile :execrows
INSERT INTO profiles (version, saved_at, name, birth_year, income_band) VALUES (?, ?, ?, ?, ?)
ON CONFLICT (version) DO NOTHING;

-- name: LatestProfile :one
SELECT * FROM profiles ORDER BY version DESC LIMIT 1;
