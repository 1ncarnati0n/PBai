-- name: UpsertChartLine :execrows
-- A line keeps its security and its place in the list.
INSERT INTO chart_lines (id, market, code, kind, date1, price1, date2, price2, ref_date, ref_close, created_at)
VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
ON CONFLICT (id) DO UPDATE SET
    date1 = excluded.date1, price1 = excluded.price1, date2 = excluded.date2, price2 = excluded.price2,
    ref_date = excluded.ref_date, ref_close = excluded.ref_close
WHERE market = excluded.market AND code = excluded.code AND kind = excluded.kind;

-- name: DeleteChartLine :execrows
DELETE FROM chart_lines WHERE id = ? AND market = ? AND code = ?;

-- name: ListChartLines :many
SELECT * FROM chart_lines WHERE market = ? AND code = ? ORDER BY created_at, id;
