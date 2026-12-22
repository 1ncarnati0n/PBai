-- +goose Up
-- How many times its underlying a holding moves in a day, as the provider said
-- at capture: 1 for a stock, 2, -1 and so on for funds. NULL is unknown, never 1.
ALTER TABLE snapshot_holdings ADD COLUMN leverage TEXT;

-- +goose Down
ALTER TABLE snapshot_holdings DROP COLUMN leverage;
