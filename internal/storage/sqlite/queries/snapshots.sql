-- name: InitSource :exec
INSERT INTO meta (id, source) VALUES (1, ?) ON CONFLICT (id) DO NOTHING;

-- name: GetSource :one
SELECT source FROM meta WHERE id = 1;

-- name: InsertAccount :exec
INSERT INTO accounts (id, provider_ref, masked, created_at)
VALUES (?, ?, ?, ?)
ON CONFLICT (provider_ref) DO NOTHING;

-- name: ListAccounts :many
SELECT id, provider_ref, masked, created_at FROM accounts ORDER BY created_at, id;

-- name: GetAccount :one
SELECT id, provider_ref, masked, created_at FROM accounts WHERE id = ?;

-- name: InsertSnapshot :exec
INSERT INTO snapshots (id, account_id, captured_at) VALUES (?, ?, ?);

-- name: InsertHolding :exec
INSERT INTO snapshot_holdings (
    snapshot_id, position, market, code, name, currency,
    quantity, avg_price, last_price, evaluation, purchase, profit_loss, leverage,
    daily_profit_loss, profit_loss_after_cost
) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?);

-- name: InsertItem :exec
INSERT INTO snapshot_items (snapshot_id, item, status, value, detail) VALUES (?, ?, ?, ?, ?);

-- name: GetSnapshot :one
SELECT s.id, s.account_id, s.captured_at, a.masked
FROM snapshots s JOIN accounts a ON a.id = s.account_id
WHERE s.id = ?;

-- name: LatestSnapshotID :one
SELECT id FROM snapshots WHERE account_id = ? ORDER BY captured_at DESC, id DESC LIMIT 1;

-- name: ListHoldings :many
SELECT * FROM snapshot_holdings WHERE snapshot_id = ? ORDER BY position;

-- name: ListItems :many
SELECT * FROM snapshot_items WHERE snapshot_id = ? ORDER BY item;

-- name: UpsertClassification :exec
INSERT INTO classifications (market, code, asset_class, fx_exposure, updated_at)
VALUES (?, ?, ?, ?, ?)
ON CONFLICT (market, code) DO UPDATE SET
    asset_class = excluded.asset_class,
    fx_exposure = excluded.fx_exposure,
    updated_at  = excluded.updated_at;

-- name: DeleteClassification :execrows
DELETE FROM classifications WHERE market = ? AND code = ?;

-- name: ListClassifications :many
SELECT * FROM classifications ORDER BY market, code;

-- name: ListItemsBefore :many
SELECT s.id, s.captured_at, i.item, i.status, i.value, i.detail
FROM snapshots s LEFT JOIN snapshot_items i ON i.snapshot_id = s.id
WHERE s.account_id = @account_id
  AND (s.captured_at < @captured_at OR (s.captured_at = @captured_at AND s.id < @id))
ORDER BY s.captured_at DESC, s.id DESC, i.item;
