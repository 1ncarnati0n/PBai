-- +goose Up
-- Two more figures of the provider for a holding, in its own currency: the
-- day's profit, and the profit left after the costs of selling. NULL is unknown.
ALTER TABLE snapshot_holdings ADD COLUMN daily_profit_loss TEXT;
ALTER TABLE snapshot_holdings ADD COLUMN profit_loss_after_cost TEXT;

-- +goose Down
ALTER TABLE snapshot_holdings DROP COLUMN profit_loss_after_cost;
ALTER TABLE snapshot_holdings DROP COLUMN daily_profit_loss;
