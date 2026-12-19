//! Local SQLite persistence for portfolio snapshots, IPS rules, asset classification overrides,
//! and hierarchical Daily/Weekly/Monthly/Quarterly strategy reports and action checklists.

use std::path::Path;

use chrono::{DateTime, Utc};
use pbai_core::{
    ActionKind, ActionPriority, ActionStatus, AgentRoutingPolicy, AgentTaskRun, AssetClass,
    AssetClassificationOverride, BacktestResult, ChatMessage, Currency, DataSource, FxExposure,
    InvestmentMemory, IpsPolicy, MemoryCategory, PortfolioSnapshot, RebalancePlan, StrategyAction,
    StrategyHorizon, StrategyReport, Track, UiPreferences, WatchlistItem,
};
use rusqlite::{params, Connection, OptionalExtension};
use rust_decimal::Decimal;
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("SQLite 오류: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("JSON 직렬화/역직렬화 오류: {0}")]
    Json(#[from] serde_json::Error),
    #[error("I/O 오류: {0}")]
    Io(#[from] std::io::Error),
    #[error("대상을 찾을 수 없습니다: {0}")]
    NotFound(String),
    #[error("ID 접두사가 모호합니다 ({0}건 일치)")]
    AmbiguousId(usize),
    #[error("저장 거부: {0}")]
    Rejected(String),
}

/// Summary row for listing stored strategy reports.
#[derive(Debug, Clone)]
pub struct ReportSummary {
    pub id: Uuid,
    pub horizon: StrategyHorizon,
    pub period_key: String,
    pub created_at: DateTime<Utc>,
    pub model_used: String,
    pub summary: String,
}

/// Most rows `latest_complete_snapshot` reads before giving up. `portfolio` and a non-dry-run
/// `analyze` each store one snapshot, so at one run a day 500 rows is more than a year of
/// consecutive partial snapshots; past that the comparison base is reported as absent instead of
/// scanning the whole table.
pub const COMPLETE_SNAPSHOT_SCAN_LIMIT: usize = 500;

/// SQLite-backed repository for PBai.
pub struct Storage {
    conn: Connection,
}

impl Storage {
    /// Opens or creates the SQLite database at `path` and ensures schema initialization.
    pub fn open(path: &Path) -> Result<Self, StorageError> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let conn = Connection::open(path)?;
        let storage = Self { conn };
        storage.init_schema()?;
        Ok(storage)
    }

    /// Creates an isolated in-memory SQLite database (primarily for tests).
    pub fn open_in_memory() -> Result<Self, StorageError> {
        let conn = Connection::open_in_memory()?;
        let storage = Self { conn };
        storage.init_schema()?;
        Ok(storage)
    }

    fn init_schema(&self) -> Result<(), StorageError> {
        self.conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA foreign_keys = ON;

            CREATE TABLE IF NOT EXISTS portfolio_snapshots (
                id TEXT PRIMARY KEY,
                captured_at TEXT NOT NULL,
                fx_usd_krw TEXT NOT NULL,
                total_krw TEXT NOT NULL,
                track_a_krw TEXT NOT NULL,
                track_b_krw TEXT NOT NULL,
                payload_json TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_snapshots_captured_at
                ON portfolio_snapshots(captured_at DESC);

            CREATE TABLE IF NOT EXISTS ips_policies (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                updated_at TEXT NOT NULL,
                payload_json TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS agent_routing_policies (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                updated_at TEXT NOT NULL,
                payload_json TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS ui_preferences (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                updated_at TEXT NOT NULL,
                payload_json TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS asset_overrides (
                symbol TEXT PRIMARY KEY,
                track TEXT NOT NULL,
                asset_class TEXT NOT NULL,
                fx_exposure TEXT NOT NULL,
                note TEXT,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS strategy_reports (
                id TEXT PRIMARY KEY,
                horizon TEXT NOT NULL,
                period_key TEXT NOT NULL,
                created_at TEXT NOT NULL,
                model_used TEXT NOT NULL,
                input_tokens INTEGER NOT NULL,
                output_tokens INTEGER NOT NULL,
                summary TEXT NOT NULL,
                payload_json TEXT NOT NULL,
                raw_markdown TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_reports_horizon_created
                ON strategy_reports(horizon, created_at DESC);

            CREATE TABLE IF NOT EXISTS strategy_actions (
                id TEXT PRIMARY KEY,
                report_id TEXT NOT NULL REFERENCES strategy_reports(id) ON DELETE CASCADE,
                horizon TEXT NOT NULL,
                track TEXT,
                symbol TEXT,
                action_kind TEXT NOT NULL,
                suggested_amount_krw TEXT,
                suggested_amount_usd TEXT,
                rationale TEXT NOT NULL,
                priority TEXT NOT NULL,
                status TEXT NOT NULL,
                user_note TEXT,
                updated_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_actions_status_updated
                ON strategy_actions(status, updated_at DESC);

            CREATE TABLE IF NOT EXISTS watchlist_items (
                symbol TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                track TEXT NOT NULL,
                note TEXT,
                added_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS rebalance_plans (
                id TEXT PRIMARY KEY,
                created_at TEXT NOT NULL,
                mode TEXT NOT NULL,
                new_cash_krw TEXT NOT NULL,
                drift_before_pct TEXT NOT NULL,
                drift_after_pct TEXT NOT NULL,
                payload_json TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_rebalance_created
                ON rebalance_plans(created_at DESC);

            CREATE TABLE IF NOT EXISTS backtest_runs (
                id TEXT PRIMARY KEY,
                created_at TEXT NOT NULL,
                schedule_label TEXT NOT NULL,
                start_date TEXT NOT NULL,
                end_date TEXT NOT NULL,
                cagr_pct TEXT NOT NULL,
                sharpe_ratio TEXT NOT NULL,
                max_drawdown_pct TEXT NOT NULL,
                payload_json TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_backtest_created
                ON backtest_runs(created_at DESC);

            CREATE TABLE IF NOT EXISTS agent_task_runs (
                id TEXT PRIMARY KEY,
                kind TEXT NOT NULL,
                title TEXT NOT NULL,
                is_finished INTEGER NOT NULL,
                is_error INTEGER NOT NULL,
                started_at TEXT NOT NULL,
                elapsed_ms INTEGER NOT NULL,
                payload_json TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_agent_tasks_started
                ON agent_task_runs(started_at DESC);

            CREATE TABLE IF NOT EXISTS investment_memories (
                id TEXT PRIMARY KEY,
                slug TEXT NOT NULL UNIQUE,
                title TEXT NOT NULL,
                category TEXT NOT NULL,
                symbol TEXT,
                content_md TEXT NOT NULL,
                enabled INTEGER NOT NULL DEFAULT 1,
                updated_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_memories_updated
                ON investment_memories(updated_at DESC);

            CREATE TABLE IF NOT EXISTS advisor_threads (
                thread_key TEXT PRIMARY KEY,
                updated_at TEXT NOT NULL,
                messages_json TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_advisor_threads_updated
                ON advisor_threads(updated_at DESC);
            ",
        )?;
        Ok(())
    }

    /// Saves a `PortfolioSnapshot` along with precomputed total/track KRW summary columns.
    ///
    /// The summary columns are NOT NULL and read by nothing in this codebase. When a cash balance
    /// is missing they hold a partial sum without it; `payload_json` keeps the cash entry absent,
    /// so reloading the snapshot still reports the cash as missing.
    ///
    /// A snapshot without a recorded source (LIVE/MOCK) is rejected: it would be returned by
    /// neither source's lookups and so could never serve as a comparison base.
    pub fn save_snapshot(&self, snapshot: &PortfolioSnapshot) -> Result<(), StorageError> {
        if snapshot.source.is_none() {
            return Err(StorageError::Rejected(
                "출처(LIVE/MOCK)가 기록되지 않은 스냅샷은 저장하지 않습니다".to_string(),
            ));
        }
        let fx = snapshot.fx_usd_krw;
        let mut track_a_krw = snapshot.cash_for(Currency::Krw).unwrap_or(Decimal::ZERO);
        let mut track_b_krw = snapshot.cash_for(Currency::Usd).unwrap_or(Decimal::ZERO) * fx;

        for h in &snapshot.holdings {
            let val_krw = match h.currency {
                Currency::Krw => h.evaluation_amount,
                Currency::Usd => h.evaluation_amount * fx,
            };
            match h.track {
                Track::KrwTrack => track_a_krw += val_krw,
                Track::UsdDirectTrack => track_b_krw += val_krw,
            }
        }
        let total_krw = (track_a_krw + track_b_krw).round_dp(2);
        let payload_json = serde_json::to_string(snapshot)?;

        self.conn.execute(
            "INSERT OR REPLACE INTO portfolio_snapshots
             (id, captured_at, fx_usd_krw, total_krw, track_a_krw, track_b_krw, payload_json)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                snapshot.id.to_string(),
                snapshot.captured_at.to_rfc3339(),
                fx.to_string(),
                total_krw.to_string(),
                track_a_krw.round_dp(2).to_string(),
                track_b_krw.round_dp(2).to_string(),
                payload_json
            ],
        )?;
        Ok(())
    }

    /// Fetches the most recent stored snapshot of `source`, complete or not.
    ///
    /// The source lives only inside `payload_json` (no column, no index), so opening an existing
    /// database changes nothing. Rows stored before sources were recorded have no `$.source` and
    /// are returned for neither LIVE nor MOCK.
    pub fn latest_snapshot(
        &self,
        source: DataSource,
    ) -> Result<Option<PortfolioSnapshot>, StorageError> {
        let row: Option<String> = self
            .conn
            .query_row(
                "SELECT payload_json FROM portfolio_snapshots
                 WHERE json_extract(payload_json, '$.source') = ?1
                 ORDER BY captured_at DESC LIMIT 1",
                params![source.as_str()],
                |r| r.get(0),
            )
            .optional()?;
        match row {
            Some(json) => Ok(Some(serde_json::from_str(&json)?)),
            None => Ok(None),
        }
    }

    /// Fetches the most recent snapshot of `source` that can serve as a comparison base: every
    /// cash balance present and a fetched FX rate. A newer partial snapshot does not replace it.
    /// Reads at most `COMPLETE_SNAPSHOT_SCAN_LIMIT` newest rows of that source.
    pub fn latest_complete_snapshot(
        &self,
        source: DataSource,
    ) -> Result<Option<PortfolioSnapshot>, StorageError> {
        let mut stmt = self.conn.prepare(
            "SELECT payload_json FROM portfolio_snapshots
             WHERE json_extract(payload_json, '$.source') = ?1
             ORDER BY captured_at DESC
             LIMIT ?2",
        )?;
        let rows = stmt.query_map(
            params![source.as_str(), COMPLETE_SNAPSHOT_SCAN_LIMIT as i64],
            |r| r.get::<_, String>(0),
        )?;
        for row in rows {
            let snap: PortfolioSnapshot = serde_json::from_str(&row?)?;
            if snap.is_complete() {
                return Ok(Some(snap));
            }
        }
        Ok(None)
    }

    /// Fetches the most recent snapshot of `source` captured strictly before `before_dt`.
    pub fn snapshot_before(
        &self,
        source: DataSource,
        before_dt: DateTime<Utc>,
    ) -> Result<Option<PortfolioSnapshot>, StorageError> {
        let row: Option<String> = self
            .conn
            .query_row(
                "SELECT payload_json FROM portfolio_snapshots
                 WHERE json_extract(payload_json, '$.source') = ?1 AND captured_at < ?2
                 ORDER BY captured_at DESC LIMIT 1",
                params![source.as_str(), before_dt.to_rfc3339()],
                |r| r.get(0),
            )
            .optional()?;
        match row {
            Some(json) => Ok(Some(serde_json::from_str(&json)?)),
            None => Ok(None),
        }
    }

    /// Lists up to `limit` snapshots in reverse chronological order, across all sources
    /// (used only to count stored snapshots).
    pub fn list_snapshots(&self, limit: usize) -> Result<Vec<PortfolioSnapshot>, StorageError> {
        let mut stmt = self.conn.prepare(
            "SELECT payload_json FROM portfolio_snapshots ORDER BY captured_at DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |r| r.get::<_, String>(0))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(serde_json::from_str(&row?)?);
        }
        Ok(out)
    }

    /// Loads the stored IPS policy, returning `IpsPolicy::default()` if none is saved yet.
    pub fn get_ips_policy(&self) -> Result<IpsPolicy, StorageError> {
        let row: Option<String> = self
            .conn
            .query_row(
                "SELECT payload_json FROM ips_policies WHERE id = 1",
                [],
                |r| r.get(0),
            )
            .optional()?;
        match row {
            Some(json) => Ok(serde_json::from_str(&json)?),
            None => Ok(IpsPolicy::default()),
        }
    }

    /// Persists the singleton IPS policy.
    pub fn save_ips_policy(&self, policy: &IpsPolicy) -> Result<(), StorageError> {
        let payload_json = serde_json::to_string(policy)?;
        self.conn.execute(
            "INSERT OR REPLACE INTO ips_policies (id, updated_at, payload_json) VALUES (1, ?1, ?2)",
            params![Utc::now().to_rfc3339(), payload_json],
        )?;
        Ok(())
    }

    /// Loads the stored multi-agent routing policy, returning `AgentRoutingPolicy::default()` if unset.
    pub fn get_agent_routing_policy(&self) -> Result<AgentRoutingPolicy, StorageError> {
        let row: Option<String> = self
            .conn
            .query_row(
                "SELECT payload_json FROM agent_routing_policies WHERE id = 1",
                [],
                |r| r.get(0),
            )
            .optional()?;
        match row {
            Some(json) => {
                let mut policy: AgentRoutingPolicy = serde_json::from_str(&json)?;
                policy.sanitize_subagent_roles();
                Ok(policy)
            }
            None => Ok(AgentRoutingPolicy::default()),
        }
    }

    /// Persists the singleton multi-agent routing policy.
    pub fn save_agent_routing_policy(
        &self,
        policy: &AgentRoutingPolicy,
    ) -> Result<(), StorageError> {
        let payload_json = serde_json::to_string(policy)?;
        self.conn.execute(
            "INSERT OR REPLACE INTO agent_routing_policies (id, updated_at, payload_json) VALUES (1, ?1, ?2)",
            params![Utc::now().to_rfc3339(), payload_json],
        )?;
        Ok(())
    }

    /// Loads persisted UI/UX preferences, defaulting to Light + Korea market colors when unset.
    pub fn get_ui_preferences(&self) -> Result<UiPreferences, StorageError> {
        let row: Option<String> = self
            .conn
            .query_row(
                "SELECT payload_json FROM ui_preferences WHERE id = 1",
                [],
                |r| r.get(0),
            )
            .optional()?;
        match row {
            Some(json) => Ok(serde_json::from_str(&json)?),
            None => Ok(UiPreferences::default()),
        }
    }

    /// Persists the singleton UI/UX preferences.
    pub fn save_ui_preferences(&self, prefs: &UiPreferences) -> Result<(), StorageError> {
        let payload_json = serde_json::to_string(prefs)?;
        self.conn.execute(
            "INSERT OR REPLACE INTO ui_preferences (id, updated_at, payload_json) VALUES (1, ?1, ?2)",
            params![Utc::now().to_rfc3339(), payload_json],
        )?;
        Ok(())
    }

    /// Upserts a custom symbol classification override.
    pub fn upsert_asset_override(
        &self,
        item: &AssetClassificationOverride,
    ) -> Result<(), StorageError> {
        self.conn.execute(
            "INSERT OR REPLACE INTO asset_overrides
             (symbol, track, asset_class, fx_exposure, note, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                item.symbol.trim().to_uppercase(),
                serde_json::to_string(&item.track)?,
                serde_json::to_string(&item.asset_class)?,
                serde_json::to_string(&item.fx_exposure)?,
                item.note,
                Utc::now().to_rfc3339()
            ],
        )?;
        Ok(())
    }

    /// Lists all custom symbol classification overrides.
    pub fn list_asset_overrides(&self) -> Result<Vec<AssetClassificationOverride>, StorageError> {
        let mut stmt = self.conn.prepare(
            "SELECT symbol, track, asset_class, fx_exposure, note FROM asset_overrides ORDER BY symbol ASC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, Option<String>>(4)?,
            ))
        })?;

        let mut out = Vec::new();
        for row in rows {
            let (symbol, track_s, class_s, fx_s, note) = row?;
            let track: Track = serde_json::from_str(&track_s)?;
            let asset_class: AssetClass = serde_json::from_str(&class_s)?;
            let fx_exposure: FxExposure = serde_json::from_str(&fx_s)?;
            out.push(AssetClassificationOverride {
                symbol,
                track,
                asset_class,
                fx_exposure,
                note,
            });
        }
        Ok(out)
    }

    /// Saves a `StrategyReport` and its normalized `StrategyAction` items in a single transaction.
    pub fn save_strategy_report(&mut self, report: &StrategyReport) -> Result<(), StorageError> {
        let tx = self.conn.transaction()?;
        let payload_json = serde_json::to_string(report)?;
        let now = Utc::now().to_rfc3339();

        tx.execute(
            "INSERT OR REPLACE INTO strategy_reports
             (id, horizon, period_key, created_at, model_used, input_tokens, output_tokens, summary, payload_json, raw_markdown)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                report.id.to_string(),
                report.horizon.as_str(),
                report.period_key,
                report.created_at.to_rfc3339(),
                report.model_used,
                report.input_tokens as i64,
                report.output_tokens as i64,
                report.summary,
                payload_json,
                report.raw_markdown
            ],
        )?;

        for action in &report.actions {
            let track_s = action.track.map(|t| serde_json::to_string(&t)).transpose()?;
            tx.execute(
                "INSERT OR REPLACE INTO strategy_actions
                 (id, report_id, horizon, track, symbol, action_kind, suggested_amount_krw, suggested_amount_usd, rationale, priority, status, user_note, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
                params![
                    action.id.to_string(),
                    report.id.to_string(),
                    action.horizon.as_str(),
                    track_s,
                    action.symbol,
                    action.action_kind.as_str(),
                    action.suggested_amount_krw.map(|d| d.to_string()),
                    action.suggested_amount_usd.map(|d| d.to_string()),
                    action.rationale,
                    action.priority.as_str(),
                    action.status.as_str(),
                    action.user_note,
                    now
                ],
            )?;
        }

        tx.commit()?;
        Ok(())
    }

    /// Saves a standalone action proposed from the AI Side Panel into `strategy_actions`
    /// using an internal sentinel report row that is excluded from `list_reports`.
    pub fn save_standalone_action(&mut self, action: &StrategyAction) -> Result<(), StorageError> {
        const SIDEPANEL_TASK_REPORT_ID: &str = "00000000-0000-0000-0000-000000000001";
        const SIDEPANEL_TASK_HORIZON: &str = "sidepanel_task";

        let now = Utc::now().to_rfc3339();
        let track_s = action.track.map(|t| serde_json::to_string(&t)).transpose()?;
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT OR IGNORE INTO strategy_reports
             (id, horizon, period_key, created_at, model_used, input_tokens, output_tokens, summary, payload_json, raw_markdown)
             VALUES (?1, ?2, 'sidepanel', '1970-01-01T00:00:00Z', 'advisor', 0, 0, 'Side Panel Tasks', '{}', '')",
            params![SIDEPANEL_TASK_REPORT_ID, SIDEPANEL_TASK_HORIZON],
        )?;
        tx.execute(
            "INSERT OR REPLACE INTO strategy_actions
             (id, report_id, horizon, track, symbol, action_kind, suggested_amount_krw, suggested_amount_usd, rationale, priority, status, user_note, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            params![
                action.id.to_string(),
                SIDEPANEL_TASK_REPORT_ID,
                action.horizon.as_str(),
                track_s,
                action.symbol,
                action.action_kind.as_str(),
                action.suggested_amount_krw.map(|d| d.to_string()),
                action.suggested_amount_usd.map(|d| d.to_string()),
                action.rationale,
                action.priority.as_str(),
                action.status.as_str(),
                action.user_note,
                now
            ],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Loads the most recent `StrategyReport` for the specified horizon.
    pub fn latest_report_for_horizon(
        &self,
        horizon: StrategyHorizon,
    ) -> Result<Option<StrategyReport>, StorageError> {
        let row: Option<String> = self
            .conn
            .query_row(
                "SELECT payload_json FROM strategy_reports
                 WHERE horizon = ?1
                 ORDER BY created_at DESC LIMIT 1",
                params![horizon.as_str()],
                |r| r.get(0),
            )
            .optional()?;
        match row {
            Some(json) => Ok(Some(serde_json::from_str(&json)?)),
            None => Ok(None),
        }
    }

    /// Lists report summaries optionally filtered by horizon.
    pub fn list_reports(
        &self,
        horizon: Option<StrategyHorizon>,
        limit: usize,
    ) -> Result<Vec<ReportSummary>, StorageError> {
        let sql = if horizon.is_some() {
            "SELECT id, horizon, period_key, created_at, model_used, summary
             FROM strategy_reports WHERE horizon = ?1 ORDER BY created_at DESC LIMIT ?2"
        } else {
            "SELECT id, horizon, period_key, created_at, model_used, summary
             FROM strategy_reports WHERE horizon != 'sidepanel_task' ORDER BY created_at DESC LIMIT ?1"
        };

        let mut stmt = self.conn.prepare(sql)?;
        let map_row = |r: &rusqlite::Row<'_>| -> rusqlite::Result<(String, String, String, String, String, String)> {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
            ))
        };

        let mut out = Vec::new();
        let rows: Vec<_> = match horizon {
            Some(h) => stmt
                .query_map(params![h.as_str(), limit as i64], map_row)?
                .collect::<Result<Vec<_>, _>>()?,
            None => stmt
                .query_map(params![limit as i64], map_row)?
                .collect::<Result<Vec<_>, _>>()?,
        };

        for (id_s, hor_s, period_key, created_s, model_used, summary) in rows {
            if let (Ok(id), Some(hor), Ok(dt)) = (
                Uuid::parse_str(&id_s),
                parse_horizon(&hor_s),
                DateTime::parse_from_rfc3339(&created_s),
            ) {
                out.push(ReportSummary {
                    id,
                    horizon: hor,
                    period_key,
                    created_at: dt.with_timezone(&Utc),
                    model_used,
                    summary,
                });
            }
        }
        Ok(out)
    }

    /// Lists strategy actions optionally filtered by status.
    pub fn list_actions(
        &self,
        status: Option<ActionStatus>,
        limit: usize,
    ) -> Result<Vec<StrategyAction>, StorageError> {
        let sql = if status.is_some() {
            "SELECT id, horizon, track, symbol, action_kind, suggested_amount_krw, suggested_amount_usd, rationale, priority, status, user_note
             FROM strategy_actions WHERE status = ?1 ORDER BY updated_at DESC LIMIT ?2"
        } else {
            "SELECT id, horizon, track, symbol, action_kind, suggested_amount_krw, suggested_amount_usd, rationale, priority, status, user_note
             FROM strategy_actions ORDER BY updated_at DESC LIMIT ?1"
        };

        let mut stmt = self.conn.prepare(sql)?;
        type ActionRow = (
            String,
            String,
            Option<String>,
            Option<String>,
            String,
            Option<String>,
            Option<String>,
            String,
            String,
            String,
            Option<String>,
        );
        let map_row = |r: &rusqlite::Row<'_>| -> rusqlite::Result<ActionRow> {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
                r.get(6)?,
                r.get(7)?,
                r.get(8)?,
                r.get(9)?,
                r.get(10)?,
            ))
        };

        let rows: Vec<ActionRow> = match status {
            Some(st) => stmt
                .query_map(params![st.as_str(), limit as i64], map_row)?
                .collect::<Result<Vec<_>, _>>()?,
            None => stmt
                .query_map(params![limit as i64], map_row)?
                .collect::<Result<Vec<_>, _>>()?,
        };

        let mut out = Vec::new();
        for (id_s, hor_s, track_s, symbol, kind_s, amt_krw_s, amt_usd_s, rationale, prio_s, st_s, user_note) in rows {
            let id = Uuid::parse_str(&id_s).unwrap_or_else(|_| Uuid::nil());
            let horizon = parse_horizon(&hor_s).unwrap_or(StrategyHorizon::Daily);
            let track = track_s.and_then(|s| serde_json::from_str(&s).ok());
            let action_kind = parse_action_kind(&kind_s);
            let suggested_amount_krw = amt_krw_s.and_then(|s| s.parse::<Decimal>().ok());
            let suggested_amount_usd = amt_usd_s.and_then(|s| s.parse::<Decimal>().ok());
            let priority = parse_priority(&prio_s);
            let status = parse_status(&st_s);

            out.push(StrategyAction {
                id,
                horizon,
                track,
                symbol,
                action_kind,
                suggested_amount_krw,
                suggested_amount_usd,
                rationale,
                priority,
                status,
                user_note,
            });
        }
        Ok(out)
    }

    /// Updates status and optional user note for an action identified by full UUID or unique prefix.
    pub fn update_action_status(
        &self,
        id_prefix: &str,
        status: ActionStatus,
        note: Option<&str>,
    ) -> Result<Uuid, StorageError> {
        let prefix = format!("{}%", id_prefix.trim());
        let mut stmt = self
            .conn
            .prepare("SELECT id FROM strategy_actions WHERE id LIKE ?1")?;
        let matches: Vec<String> = stmt
            .query_map(params![prefix], |r| r.get(0))?
            .collect::<Result<Vec<_>, _>>()?;

        if matches.is_empty() {
            return Err(StorageError::NotFound(format!("action id '{id_prefix}'")));
        }
        if matches.len() > 1 {
            return Err(StorageError::AmbiguousId(matches.len()));
        }

        let target_id_str = &matches[0];
        let now = Utc::now().to_rfc3339();
        self.conn.execute(
            "UPDATE strategy_actions
             SET status = ?1, user_note = COALESCE(?2, user_note), updated_at = ?3
             WHERE id = ?4",
            params![status.as_str(), note, now, target_id_str],
        )?;

        Ok(Uuid::parse_str(target_id_str).unwrap_or_else(|_| Uuid::nil()))
    }

    /// Inserts or updates a tracked watchlist item.
    pub fn upsert_watchlist_item(&self, item: &WatchlistItem) -> Result<(), StorageError> {
        let track_json = serde_json::to_string(&item.track)?;
        self.conn.execute(
            "INSERT INTO watchlist_items (symbol, name, track, note, added_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(symbol) DO UPDATE SET
                name = excluded.name,
                track = excluded.track,
                note = excluded.note,
                added_at = excluded.added_at",
            params![
                item.symbol.trim().to_uppercase(),
                item.name,
                track_json,
                item.note,
                item.added_at.to_rfc3339()
            ],
        )?;
        Ok(())
    }

    /// Removes a watchlist item by symbol. Returns `true` if a row was deleted.
    pub fn remove_watchlist_item(&self, symbol: &str) -> Result<bool, StorageError> {
        let deleted = self.conn.execute(
            "DELETE FROM watchlist_items WHERE symbol = ?1",
            params![symbol.trim().to_uppercase()],
        )?;
        Ok(deleted > 0)
    }

    /// Lists all watchlist items ordered by `added_at DESC`.
    pub fn list_watchlist_items(&self) -> Result<Vec<WatchlistItem>, StorageError> {
        let mut stmt = self.conn.prepare(
            "SELECT symbol, name, track, note, added_at
             FROM watchlist_items
             ORDER BY added_at DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            let symbol: String = r.get(0)?;
            let name: String = r.get(1)?;
            let track_s: String = r.get(2)?;
            let note: Option<String> = r.get(3)?;
            let added_s: String = r.get(4)?;
            Ok((symbol, name, track_s, note, added_s))
        })?;

        let mut out = Vec::new();
        for row in rows {
            let (symbol, name, track_s, note, added_s) = row?;
            let track: Track = serde_json::from_str(&track_s).unwrap_or(Track::KrwTrack);
            let added_at = DateTime::parse_from_rfc3339(&added_s)
                .map(|dt| dt.with_timezone(&Utc))
                .unwrap_or_else(|_| Utc::now());
            out.push(WatchlistItem {
                symbol,
                name,
                track,
                note,
                added_at,
            });
        }
        Ok(out)
    }

    /// Persists a simulated rebalancing plan and returns its generated UUID.
    ///
    /// Only plans computed with a fetched FX rate are stored; an estimated-rate plan is rejected
    /// so it can never be reopened later as a confirmed plan.
    pub fn save_rebalance_plan(&self, plan: &RebalancePlan) -> Result<Uuid, StorageError> {
        if !plan.fx_source.is_fetched() {
            return Err(StorageError::Rejected(format!(
                "USD/KRW 환율이 {}인 계획은 저장하지 않습니다",
                plan.fx_source.label_ko()
            )));
        }
        let id = Uuid::new_v4();
        let now = Utc::now().to_rfc3339();
        let mode_json = serde_json::to_string(&plan.mode)?;
        let payload_json = serde_json::to_string(plan)?;
        self.conn.execute(
            "INSERT INTO rebalance_plans
             (id, created_at, mode, new_cash_krw, drift_before_pct, drift_after_pct, payload_json)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                id.to_string(),
                now,
                mode_json,
                plan.new_cash_krw.to_string(),
                plan.drift_l1_before_pct.to_string(),
                plan.drift_l1_after_pct.to_string(),
                payload_json
            ],
        )?;
        Ok(id)
    }

    /// Lists recent persisted rebalancing plans (`limit` newest first).
    pub fn list_rebalance_plans(
        &self,
        limit: usize,
    ) -> Result<Vec<(Uuid, DateTime<Utc>, RebalancePlan)>, StorageError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, created_at, payload_json
             FROM rebalance_plans
             ORDER BY created_at DESC
             LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |r| {
            let id_s: String = r.get(0)?;
            let created_s: String = r.get(1)?;
            let payload_s: String = r.get(2)?;
            Ok((id_s, created_s, payload_s))
        })?;

        let mut out = Vec::new();
        for row in rows {
            let (id_s, created_s, payload_s) = row?;
            let id = Uuid::parse_str(&id_s).unwrap_or_else(|_| Uuid::nil());
            let created_at = DateTime::parse_from_rfc3339(&created_s)
                .map(|dt| dt.with_timezone(&Utc))
                .unwrap_or_else(|_| Utc::now());
            let plan: RebalancePlan = serde_json::from_str(&payload_s)?;
            out.push((id, created_at, plan));
        }
        Ok(out)
    }

    /// Persists a completed backtest run and returns its generated UUID.
    ///
    /// Only runs with a recorded provider and a fetched FX rate are stored, so a stored run can
    /// never be reopened later as if it were confirmed.
    pub fn save_backtest_run(&self, result: &BacktestResult) -> Result<Uuid, StorageError> {
        if let Some(reason) = result.save_blocker() {
            return Err(StorageError::Rejected(reason));
        }
        let id = Uuid::new_v4();
        let now = Utc::now().to_rfc3339();
        let payload_json = serde_json::to_string(result)?;
        self.conn.execute(
            "INSERT INTO backtest_runs
             (id, created_at, schedule_label, start_date, end_date, cagr_pct, sharpe_ratio, max_drawdown_pct, payload_json)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                id.to_string(),
                now,
                result.schedule.label_ko(),
                result.start_date,
                result.end_date,
                result.cagr_pct.to_string(),
                result.sharpe_ratio.to_string(),
                result.max_drawdown_pct.to_string(),
                payload_json
            ],
        )?;
        Ok(id)
    }

    /// The newest stored backtest run of `source`, returned only when it may go into an AI prompt
    /// for that source (`BacktestResult::usable_as_input_for`). Runs without a recorded source are
    /// never returned. The source lives only inside `payload_json`; no column is added.
    pub fn latest_backtest_for_prompt(
        &self,
        source: DataSource,
    ) -> Result<Option<BacktestResult>, StorageError> {
        let row: Option<String> = self
            .conn
            .query_row(
                "SELECT payload_json FROM backtest_runs
                 WHERE json_extract(payload_json, '$.source') = ?1
                 ORDER BY created_at DESC LIMIT 1",
                params![source.as_str()],
                |r| r.get(0),
            )
            .optional()?;
        match row {
            Some(json) => {
                let run: BacktestResult = serde_json::from_str(&json)?;
                Ok(run.usable_as_input_for(source).then_some(run))
            }
            None => Ok(None),
        }
    }

    /// Lists recent persisted backtest runs (`limit` newest first), across all sources.
    pub fn list_backtest_runs(
        &self,
        limit: usize,
    ) -> Result<Vec<(Uuid, DateTime<Utc>, BacktestResult)>, StorageError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, created_at, payload_json
             FROM backtest_runs
             ORDER BY created_at DESC
             LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |r| {
            let id_s: String = r.get(0)?;
            let created_s: String = r.get(1)?;
            let payload_s: String = r.get(2)?;
            Ok((id_s, created_s, payload_s))
        })?;

        let mut out = Vec::new();
        for row in rows {
            let (id_s, created_s, payload_s) = row?;
            let id = Uuid::parse_str(&id_s).unwrap_or_else(|_| Uuid::nil());
            let created_at = DateTime::parse_from_rfc3339(&created_s)
                .map(|dt| dt.with_timezone(&Utc))
                .unwrap_or_else(|_| Utc::now());
            let run: BacktestResult = serde_json::from_str(&payload_s)?;
            out.push((id, created_at, run));
        }
        Ok(out)
    }

    /// Inserts or updates an `AgentTaskRun` record for persistent Agent Activity tracking.
    pub fn upsert_agent_task_run(&self, run: &AgentTaskRun) -> Result<(), StorageError> {
        let kind_s = serde_json::to_string(&run.kind)?;
        let payload_json = serde_json::to_string(run)?;
        self.conn.execute(
            "INSERT INTO agent_task_runs
             (id, kind, title, is_finished, is_error, started_at, elapsed_ms, payload_json)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(id) DO UPDATE SET
                 kind = excluded.kind,
                 title = excluded.title,
                 is_finished = excluded.is_finished,
                 is_error = excluded.is_error,
                 started_at = excluded.started_at,
                 elapsed_ms = excluded.elapsed_ms,
                 payload_json = excluded.payload_json",
            params![
                run.id.to_string(),
                kind_s,
                run.title,
                if run.is_finished { 1i64 } else { 0i64 },
                if run.is_error { 1i64 } else { 0i64 },
                run.started_at.to_rfc3339(),
                run.elapsed_ms as i64,
                payload_json,
            ],
        )?;
        Ok(())
    }

    /// Lists recent `AgentTaskRun` entries ordered newest first.
    pub fn list_agent_task_runs(&self, limit: usize) -> Result<Vec<AgentTaskRun>, StorageError> {
        let mut stmt = self.conn.prepare(
            "SELECT payload_json
             FROM agent_task_runs
             ORDER BY started_at DESC
             LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |r| r.get::<_, String>(0))?;
        let mut out = Vec::new();
        for row in rows {
            let json = row?;
            if let Ok(run) = serde_json::from_str::<AgentTaskRun>(&json) {
                out.push(run);
            }
        }
        Ok(out)
    }

    /// Deletes all finished `AgentTaskRun` records and returns the count removed.
    pub fn clear_finished_agent_task_runs(&self) -> Result<usize, StorageError> {
        let count = self
            .conn
            .execute("DELETE FROM agent_task_runs WHERE is_finished = 1", [])?;
        Ok(count)
    }

    /// Seeds default Markdown investment memories if `investment_memories` is empty.
    pub fn seed_default_memories_if_empty(&self) -> Result<(), StorageError> {
        let count: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM investment_memories", [], |r| r.get(0))?;
        if count == 0 {
            for note in InvestmentMemory::default_seed_notes(Utc::now()) {
                self.upsert_investment_memory(&note)?;
            }
        }
        Ok(())
    }

    /// Lists all investment memories ordered by most recently updated first.
    pub fn list_investment_memories(&self) -> Result<Vec<InvestmentMemory>, StorageError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, slug, title, category, symbol, content_md, enabled, updated_at
             FROM investment_memories
             ORDER BY updated_at DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, Option<String>>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, i64>(6)?,
                r.get::<_, String>(7)?,
            ))
        })?;

        let mut out = Vec::new();
        for row in rows {
            let (id_s, slug, title, cat_s, symbol, content_md, enabled_i, upd_s) = row?;
            let id = Uuid::parse_str(&id_s).unwrap_or_else(|_| Uuid::new_v4());
            let updated_at = DateTime::parse_from_rfc3339(&upd_s)
                .map(|dt| dt.with_timezone(&Utc))
                .unwrap_or_else(|_| Utc::now());
            out.push(InvestmentMemory {
                id,
                slug,
                title,
                category: MemoryCategory::from_str_lossy(&cat_s),
                symbol,
                content_md,
                enabled: enabled_i != 0,
                updated_at,
            });
        }
        Ok(out)
    }

    /// Inserts or updates an `InvestmentMemory` entry.
    pub fn upsert_investment_memory(&self, mem: &InvestmentMemory) -> Result<(), StorageError> {
        self.conn.execute(
            "INSERT INTO investment_memories
             (id, slug, title, category, symbol, content_md, enabled, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(id) DO UPDATE SET
                 slug = excluded.slug,
                 title = excluded.title,
                 category = excluded.category,
                 symbol = excluded.symbol,
                 content_md = excluded.content_md,
                 enabled = excluded.enabled,
                 updated_at = excluded.updated_at",
            params![
                mem.id.to_string(),
                mem.slug,
                mem.title,
                mem.category.as_str(),
                mem.symbol,
                mem.content_md,
                if mem.enabled { 1i64 } else { 0i64 },
                mem.updated_at.to_rfc3339(),
            ],
        )?;
        Ok(())
    }

    /// Deletes an `InvestmentMemory` entry by ID.
    pub fn delete_investment_memory(&self, id: Uuid) -> Result<bool, StorageError> {
        let rows = self.conn.execute(
            "DELETE FROM investment_memories WHERE id = ?1",
            params![id.to_string()],
        )?;
        Ok(rows > 0)
    }

    /// Loads all persisted AI Side Panel conversation threads.
    pub fn load_all_advisor_threads(
        &self,
    ) -> Result<Vec<(String, Vec<ChatMessage>)>, StorageError> {
        let mut stmt = self.conn.prepare(
            "SELECT thread_key, messages_json
             FROM advisor_threads
             ORDER BY updated_at DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (key, json) = row?;
            if let Ok(msgs) = serde_json::from_str::<Vec<ChatMessage>>(&json) {
                out.push((key, msgs));
            }
        }
        Ok(out)
    }

    /// Persists a conversation thread keyed by `thread_key`.
    pub fn save_advisor_thread(
        &self,
        thread_key: &str,
        messages: &[ChatMessage],
    ) -> Result<(), StorageError> {
        let json = serde_json::to_string(messages)?;
        self.conn.execute(
            "INSERT INTO advisor_threads (thread_key, updated_at, messages_json)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(thread_key) DO UPDATE SET
                 updated_at = excluded.updated_at,
                 messages_json = excluded.messages_json",
            params![thread_key, Utc::now().to_rfc3339(), json],
        )?;
        Ok(())
    }

    /// Deletes a persisted conversation thread by `thread_key`.
    pub fn delete_advisor_thread(&self, thread_key: &str) -> Result<(), StorageError> {
        self.conn.execute(
            "DELETE FROM advisor_threads WHERE thread_key = ?1",
            params![thread_key],
        )?;
        Ok(())
    }
}

fn parse_horizon(s: &str) -> Option<StrategyHorizon> {
    match s {
        "daily" => Some(StrategyHorizon::Daily),
        "weekly" => Some(StrategyHorizon::Weekly),
        "monthly" => Some(StrategyHorizon::Monthly),
        "quarterly" => Some(StrategyHorizon::Quarterly),
        _ => None,
    }
}

fn parse_action_kind(s: &str) -> ActionKind {
    match s {
        "buy" => ActionKind::Buy,
        "sell" => ActionKind::Sell,
        "rebalance" => ActionKind::Rebalance,
        "hold" => ActionKind::Hold,
        "fx_convert" => ActionKind::FxConvert,
        _ => ActionKind::Watch,
    }
}

fn parse_priority(s: &str) -> ActionPriority {
    match s {
        "high" => ActionPriority::High,
        "low" => ActionPriority::Low,
        _ => ActionPriority::Medium,
    }
}

fn parse_status(s: &str) -> ActionStatus {
    match s {
        "completed" => ActionStatus::Completed,
        "skipped" => ActionStatus::Skipped,
        _ => ActionStatus::Pending,
    }
}

#[cfg(test)]
mod tests {
    use pbai_core::{
        AssetClass, CashBalance, Currency, FxExposure, Holding, Track,
    };
    use rust_decimal::Decimal;

    use super::*;

    #[test]
    fn round_trips_snapshot_ips_overrides_and_reports() {
        let mut store = Storage::open_in_memory().expect("open memory db");

        // IPS defaults
        let ips = store.get_ips_policy().expect("default ips");
        assert_eq!(ips.target_track_a_pct, Decimal::from(50));

        let mut updated_ips = ips.clone();
        updated_ips.monthly_contribution_krw = Decimal::from(2_000_000);
        store.save_ips_policy(&updated_ips).expect("save ips");
        assert_eq!(
            store.get_ips_policy().unwrap().monthly_contribution_krw,
            Decimal::from(2_000_000)
        );

        // Snapshot
        let snap = PortfolioSnapshot::new(
            Uuid::new_v4(),
            Utc::now(),
            1,
            "1234***8901".to_string(),
            pbai_core::FxRate::fetched(Decimal::from(1410)),
            vec![Holding {
                symbol: "005930".to_string(),
                name: "삼성전자".to_string(),
                currency: Currency::Krw,
                track: Track::KrwTrack,
                asset_class: AssetClass::KrEquity,
                fx_exposure: FxExposure::KrwPure,
                quantity: Decimal::from(10),
                avg_purchase_price: Decimal::from(70000),
                last_price: Decimal::from(75000),
                evaluation_amount: Decimal::from(750000),
                purchase_amount: Decimal::from(700000),
                profit_loss: Decimal::from(50000),
                profit_loss_rate: Decimal::from(7),
            }],
            vec![
                CashBalance {
                    currency: Currency::Krw,
                    buying_power: Decimal::from(1000000),
                },
                CashBalance {
                    currency: Currency::Usd,
                    buying_power: Decimal::ZERO,
                },
            ],
        )
        .with_source(DataSource::Live);
        store.save_snapshot(&snap).expect("save snapshot");
        let loaded_snap = store.list_snapshots(1).expect("load latest").remove(0);
        assert_eq!(loaded_snap.id, snap.id);

        // Overrides
        store
            .upsert_asset_override(&AssetClassificationOverride {
                symbol: "069500".to_string(),
                track: Track::KrwTrack,
                asset_class: AssetClass::KrEquity,
                fx_exposure: FxExposure::KrwPure,
                note: Some("KOSPI".to_string()),
            })
            .expect("upsert override");
        assert_eq!(store.list_asset_overrides().unwrap().len(), 1);

        // Report + Action
        let action_id = Uuid::new_v4();
        let report = StrategyReport {
            id: Uuid::new_v4(),
            horizon: StrategyHorizon::Daily,
            period_key: "2026-12-07".to_string(),
            created_at: Utc::now(),
            model_used: "claude-sonnet-4-6".to_string(),
            input_tokens: 1000,
            output_tokens: 500,
            summary: "오늘의 요약".to_string(),
            integrated_analysis: "통합 분석".to_string(),
            track_a_analysis: "Track A".to_string(),
            track_b_analysis: "Track B".to_string(),
            fx_guidance: "환율 중립".to_string(),
            risk_alerts: vec!["주의 없음".to_string()],
            actions: vec![StrategyAction {
                id: action_id,
                horizon: StrategyHorizon::Daily,
                track: Some(Track::KrwTrack),
                symbol: Some("360750".to_string()),
                action_kind: ActionKind::Buy,
                suggested_amount_krw: Some(Decimal::from(500000)),
                suggested_amount_usd: None,
                rationale: "적립식 매수".to_string(),
                priority: ActionPriority::High,
                status: ActionStatus::Pending,
                user_note: None,
            }],
            raw_markdown: "# Daily".to_string(),
        };

        store.save_strategy_report(&report).expect("save report");
        assert!(store
            .latest_report_for_horizon(StrategyHorizon::Daily)
            .unwrap()
            .is_some());

        let prefix = &action_id.to_string()[..8];
        let updated = store
            .update_action_status(prefix, ActionStatus::Completed, Some("직접 매수함"))
            .expect("update action");
        assert_eq!(updated, action_id);
        let completed = store
            .list_actions(Some(ActionStatus::Completed), 10)
            .unwrap();
        assert_eq!(completed.len(), 1);
        assert_eq!(completed[0].user_note.as_deref(), Some("직접 매수함"));

        // Standalone Side Panel action persistence & sentinel exclusion from list_reports
        let standalone_id = Uuid::new_v4();
        let standalone_act = StrategyAction {
            id: standalone_id,
            horizon: StrategyHorizon::Daily,
            track: Some(Track::UsdDirectTrack),
            symbol: Some("NVDA".to_string()),
            action_kind: ActionKind::Watch,
            suggested_amount_krw: None,
            suggested_amount_usd: Some(Decimal::from(500)),
            rationale: "AI Side Panel 제안 점검".to_string(),
            priority: ActionPriority::Medium,
            status: ActionStatus::Pending,
            user_note: None,
        };
        store.save_standalone_action(&standalone_act).unwrap();
        let all_actions = store.list_actions(None, 20).unwrap();
        assert!(all_actions.iter().any(|a| a.id == standalone_id));
        let listed_reports = store.list_reports(None, 20).unwrap();
        assert_eq!(listed_reports.len(), 1);

        // AgentRoutingPolicy
        let mut agent_policy = store.get_agent_routing_policy().unwrap();
        assert_eq!(
            agent_policy.active_preset,
            Some(pbai_core::AgentPreset::Balanced)
        );
        agent_policy.set_profile_model(
            pbai_core::AgentRole::QuarterlyCio,
            "claude-fable-5-2".to_string(),
        );
        store.save_agent_routing_policy(&agent_policy).unwrap();
        let reloaded_policy = store.get_agent_routing_policy().unwrap();
        assert_eq!(
            reloaded_policy
                .profile_for(pbai_core::AgentRole::QuarterlyCio)
                .model_id,
            "claude-fable-5-2"
        );

        // UiPreferences
        let default_ui = store.get_ui_preferences().unwrap();
        assert_eq!(default_ui, pbai_core::UiPreferences::default());
        let custom_ui = pbai_core::UiPreferences {
            theme: pbai_core::ThemePreference::System,
            market_color: pbai_core::MarketColorMode::Global,
            density: pbai_core::UiDensity::Compact,
            high_contrast: true,
            color_blind_safe: false,
            sidebar_collapsed: true,
            side_panel_open: false,
            side_panel_scope: pbai_core::SidePanelScope::Shared,
        };
        store.save_ui_preferences(&custom_ui).unwrap();
        assert_eq!(store.get_ui_preferences().unwrap(), custom_ui);

        // Legacy UiPreferences JSON without side_panel_open / side_panel_scope
        store
            .conn
            .execute(
                "INSERT OR REPLACE INTO ui_preferences (id, updated_at, payload_json) VALUES (1, ?1, ?2)",
                params![
                    Utc::now().to_rfc3339(),
                    r#"{"theme":"dark","sidebar_collapsed":true}"#,
                ],
            )
            .unwrap();
        let legacy_ui = store.get_ui_preferences().unwrap();
        assert_eq!(legacy_ui.theme, pbai_core::ThemePreference::Dark);
        assert!(legacy_ui.sidebar_collapsed);
        assert!(legacy_ui.side_panel_open);
        assert_eq!(legacy_ui.side_panel_scope, pbai_core::SidePanelScope::PerView);

        // Watchlist
        store
            .upsert_watchlist_item(&WatchlistItem {
                symbol: "qqq".to_string(),
                name: "Invesco QQQ".to_string(),
                track: Track::UsdDirectTrack,
                note: Some("Core tech".to_string()),
                added_at: Utc::now(),
            })
            .unwrap();
        let wl = store.list_watchlist_items().unwrap();
        assert_eq!(wl.len(), 1);
        assert_eq!(wl[0].symbol, "QQQ");
        assert!(store.remove_watchlist_item("QQQ").unwrap());
        assert!(store.list_watchlist_items().unwrap().is_empty());

        // RebalancePlan + BacktestResult round-trip
        let analytics = pbai_core::compute_analytics(&snap, &updated_ips, None);
        let plan = pbai_core::simulate_rebalance(
            &analytics,
            &updated_ips,
            &pbai_core::RebalanceRequest {
                new_cash_krw: Decimal::from(1_000_000),
                ..Default::default()
            },
        )
        .expect("complete snapshot yields a plan");
        let plan_id = store.save_rebalance_plan(&plan).unwrap();
        let plans = store.list_rebalance_plans(5).unwrap();
        assert_eq!(plans.len(), 1);
        assert_eq!(plans[0].0, plan_id);
        assert_eq!(plans[0].2.new_cash_krw, Decimal::from(1_000_000));

        let bt = sample_backtest(Some(DataSource::Live), pbai_core::FxSource::Fetched);
        let bt_id = store.save_backtest_run(&bt).unwrap();
        let runs = store.list_backtest_runs(5).unwrap();
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].0, bt_id);
        assert_eq!(runs[0].2.rebalance_count, 4);

        // AgentTaskRun round-trip
        let task_done = AgentTaskRun {
            id: Uuid::new_v4(),
            kind: pbai_core::PipelineKind::StrategyAnalysis,
            title: "일간 전략 파이프라인".to_string(),
            horizon: Some(StrategyHorizon::Daily),
            model_used: Some("claude-sonnet-5-5".to_string()),
            subagent_model: Some("gpt-6.1-terra".to_string()),
            subagent_brief: Some("서브에이전트 사전 브리프".to_string()),
            input_tokens: 1500,
            output_tokens: 420,
            subagent_input_tokens: 300,
            subagent_output_tokens: 90,
            percent: 100,
            active_label: "완료".to_string(),
            detail: Some("액션 2건 생성".to_string()),
            stages: Vec::new(),
            is_finished: true,
            is_error: false,
            started_at: Utc::now(),
            finished_at: Some(Utc::now()),
            elapsed_ms: 2100,
            summary: Some("일간 전략 완료".to_string()),
            related_report_id: None,
        };
        let task_running = AgentTaskRun {
            id: Uuid::new_v4(),
            kind: pbai_core::PipelineKind::AdvisorChat,
            title: "AI 어드바이저 질의응답".to_string(),
            horizon: None,
            model_used: Some("claude-sonnet-5-5".to_string()),
            subagent_model: None,
            subagent_brief: None,
            input_tokens: 0,
            output_tokens: 0,
            subagent_input_tokens: 0,
            subagent_output_tokens: 0,
            percent: 45,
            active_label: "응답 생성 중".to_string(),
            detail: None,
            stages: Vec::new(),
            is_finished: false,
            is_error: false,
            started_at: Utc::now(),
            finished_at: None,
            elapsed_ms: 500,
            summary: None,
            related_report_id: None,
        };
        store.upsert_agent_task_run(&task_done).unwrap();
        store.upsert_agent_task_run(&task_running).unwrap();
        let listed_tasks = store.list_agent_task_runs(10).unwrap();
        assert_eq!(listed_tasks.len(), 2);
        let removed = store.clear_finished_agent_task_runs().unwrap();
        assert_eq!(removed, 1);
        let remaining_tasks = store.list_agent_task_runs(10).unwrap();
        assert_eq!(remaining_tasks.len(), 1);
        assert_eq!(remaining_tasks[0].id, task_running.id);

        // InvestmentMemory seed / upsert / delete round-trip
        store.seed_default_memories_if_empty().unwrap();
        let seeded = store.list_investment_memories().unwrap();
        assert_eq!(seeded.len(), 3);
        let custom_mem = InvestmentMemory {
            id: Uuid::new_v4(),
            slug: "nvda-memo".to_string(),
            title: "NVDA 메모".to_string(),
            category: MemoryCategory::Thesis,
            symbol: Some("NVDA".to_string()),
            content_md: "# NVDA\n- AI 인프라 장기 보유".to_string(),
            enabled: true,
            updated_at: Utc::now(),
        };
        store.upsert_investment_memory(&custom_mem).unwrap();
        assert_eq!(store.list_investment_memories().unwrap().len(), 4);
        assert!(store.delete_investment_memory(custom_mem.id).unwrap());
        assert_eq!(store.list_investment_memories().unwrap().len(), 3);

        // Advisor threads save / load / delete round-trip
        let thread_msgs = vec![ChatMessage {
            role: "user".to_string(),
            content: "Track A vs Track B 점검".to_string(),
            mode: pbai_core::SidePanelMode::Chat,
            context_labels: vec!["화면: 개요".to_string()],
            proposals: Vec::new(),
        }];
        store
            .save_advisor_thread("page:dashboard", &thread_msgs)
            .unwrap();
        let loaded_threads = store.load_all_advisor_threads().unwrap();
        assert_eq!(loaded_threads.len(), 1);
        assert_eq!(loaded_threads[0].0, "page:dashboard");
        assert_eq!(loaded_threads[0].1.len(), 1);
        store.delete_advisor_thread("page:dashboard").unwrap();
        assert!(store.load_all_advisor_threads().unwrap().is_empty());
    }

    fn snapshot_with_cash(cash: Vec<CashBalance>) -> PortfolioSnapshot {
        PortfolioSnapshot::new(
            Uuid::new_v4(),
            Utc::now(),
            1,
            "1234***8901".to_string(),
            pbai_core::FxRate::fetched(Decimal::from(1410)),
            Vec::new(),
            cash,
        )
        .with_source(DataSource::Live)
    }

    /// Writes a snapshot row the way an older build did, bypassing the source check.
    fn insert_raw_snapshot(store: &Storage, captured_at: &str, payload: &serde_json::Value) {
        store
            .conn
            .execute(
                "INSERT INTO portfolio_snapshots
                 (id, captured_at, fx_usd_krw, total_krw, track_a_krw, track_b_krw, payload_json)
                 VALUES (?1, ?2, '1410', '0', '0', '0', ?3)",
                params![payload["id"].as_str().unwrap(), captured_at, payload.to_string()],
            )
            .unwrap();
    }

    #[test]
    fn snapshot_without_source_is_rejected() {
        let store = Storage::open_in_memory().unwrap();
        let mut snap = snapshot_with_cash(complete_cash());
        snap.source = None;
        assert!(matches!(
            store.save_snapshot(&snap),
            Err(StorageError::Rejected(_))
        ));
        assert!(store.list_snapshots(5).unwrap().is_empty());
    }

    fn stored_payload(store: &Storage, id: Uuid) -> serde_json::Value {
        let json: String = store
            .conn
            .query_row(
                "SELECT payload_json FROM portfolio_snapshots WHERE id = ?1",
                params![id.to_string()],
                |r| r.get(0),
            )
            .unwrap();
        serde_json::from_str(&json).unwrap()
    }

    #[test]
    fn missing_cash_survives_save_and_reload_while_real_zero_stays_zero() {
        let store = Storage::open_in_memory().unwrap();
        let snap = snapshot_with_cash(vec![CashBalance {
            currency: Currency::Krw,
            buying_power: Decimal::ZERO,
        }]);
        store.save_snapshot(&snap).unwrap();

        let loaded = store.list_snapshots(1).unwrap().remove(0);
        assert_eq!(loaded.cash_status(Currency::Usd), pbai_core::CashStatus::Missing);
        assert_eq!(loaded.cash_for(Currency::Usd), None);
        assert_eq!(loaded.cash_for(Currency::Krw), Some(Decimal::ZERO));

        // Stored shape older builds can read: the missing entry is absent, never null.
        let payload = stored_payload(&store, snap.id);
        let cash = payload["cash"].as_array().unwrap();
        assert_eq!(cash.len(), 1);
        assert_eq!(cash[0]["currency"], "KRW");
        assert!(!payload["cash"].to_string().contains("null"));
    }

    #[test]
    fn fx_source_is_always_written_and_legacy_rows_read_as_unknown() {
        let store = Storage::open_in_memory().unwrap();
        let snap = snapshot_with_cash(Vec::new());
        assert_eq!(snap.fx_source, pbai_core::FxSource::Fetched);
        store.save_snapshot(&snap).unwrap();
        assert_eq!(stored_payload(&store, snap.id)["fx_source"], "fetched");
        assert_eq!(
            store.list_snapshots(1).unwrap()[0].fx_source,
            pbai_core::FxSource::Fetched
        );

        let mut fallback = snapshot_with_cash(Vec::new());
        fallback.fx_source = pbai_core::FxSource::ConfigFallback;
        store.save_snapshot(&fallback).unwrap();
        assert_eq!(stored_payload(&store, fallback.id)["fx_source"], "config_fallback");

        // A row written before the field existed.
        let mut legacy = serde_json::to_value(snapshot_with_cash(Vec::new())).unwrap();
        legacy.as_object_mut().unwrap().remove("fx_source");
        let legacy: PortfolioSnapshot = serde_json::from_value(legacy).unwrap();
        assert_eq!(legacy.fx_source, pbai_core::FxSource::Unknown);
    }

    #[test]
    fn estimated_fx_plan_is_not_saved_and_legacy_plans_read_unknown() {
        let store = Storage::open_in_memory().unwrap();
        let snap = snapshot_with_cash(vec![
            CashBalance {
                currency: Currency::Krw,
                buying_power: Decimal::from(1_000_000),
            },
            CashBalance {
                currency: Currency::Usd,
                buying_power: Decimal::from(100),
            },
        ]);
        let ips = IpsPolicy::default();
        let analytics = pbai_core::compute_analytics(&snap, &ips, None);
        let mut plan =
            pbai_core::simulate_rebalance(&analytics, &ips, &pbai_core::RebalanceRequest::default())
                .unwrap();
        plan.fx_source = pbai_core::FxSource::ConfigFallback;
        assert!(matches!(
            store.save_rebalance_plan(&plan),
            Err(StorageError::Rejected(_))
        ));
        assert!(store.list_rebalance_plans(5).unwrap().is_empty());

        plan.fx_source = pbai_core::FxSource::Fetched;
        store.save_rebalance_plan(&plan).unwrap();
        let mut legacy = serde_json::to_value(&plan).unwrap();
        legacy.as_object_mut().unwrap().remove("fx_source");
        let legacy: RebalancePlan = serde_json::from_value(legacy).unwrap();
        assert_eq!(legacy.fx_source, pbai_core::FxSource::Unknown);
    }

    fn complete_cash() -> Vec<CashBalance> {
        vec![
            CashBalance {
                currency: Currency::Krw,
                buying_power: Decimal::from(1),
            },
            CashBalance {
                currency: Currency::Usd,
                buying_power: Decimal::from(1),
            },
        ]
    }

    fn snap_at(
        minutes: i64,
        source: Option<DataSource>,
        cash: Vec<CashBalance>,
    ) -> PortfolioSnapshot {
        let mut snap = snapshot_with_cash(cash);
        snap.captured_at = DateTime::parse_from_rfc3339("2026-12-19T00:00:00Z")
            .unwrap()
            .with_timezone(&Utc)
            + chrono::Duration::minutes(minutes);
        snap.source = source;
        snap
    }

    #[test]
    fn bundled_sqlite_supports_json_extract() {
        let store = Storage::open_in_memory().unwrap();
        let v: String = store
            .conn
            .query_row(r#"SELECT json_extract('{"source":"live"}', '$.source')"#, [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(v, "live");
    }

    #[test]
    fn latest_snapshot_never_crosses_sources_or_returns_unsourced_rows() {
        let store = Storage::open_in_memory().unwrap();
        let live = snap_at(1, Some(DataSource::Live), complete_cash());
        let mock = snap_at(2, Some(DataSource::Mock), complete_cash());
        // Newest row overall, stored before sources were recorded ("source": null).
        let legacy = snap_at(3, None, complete_cash());
        for s in [&live, &mock] {
            store.save_snapshot(s).unwrap();
        }
        let legacy_json = serde_json::to_value(&legacy).unwrap();
        insert_raw_snapshot(&store, "2026-12-19T00:03:00+00:00", &legacy_json);
        assert!(stored_payload(&store, legacy.id)["source"].is_null());

        assert_eq!(store.latest_snapshot(DataSource::Live).unwrap().unwrap().id, live.id);
        assert_eq!(store.latest_snapshot(DataSource::Mock).unwrap().unwrap().id, mock.id);
        assert_eq!(
            store.latest_complete_snapshot(DataSource::Live).unwrap().unwrap().id,
            live.id
        );

        let only_legacy = Storage::open_in_memory().unwrap();
        insert_raw_snapshot(&only_legacy, "2026-12-19T00:03:00+00:00", &legacy_json);
        assert!(only_legacy.latest_snapshot(DataSource::Live).unwrap().is_none());
        assert!(only_legacy.latest_snapshot(DataSource::Mock).unwrap().is_none());
        assert!(only_legacy.latest_complete_snapshot(DataSource::Live).unwrap().is_none());

        // A row whose JSON predates the field entirely (no "source" key).
        let mut raw = serde_json::to_value(snap_at(4, None, complete_cash())).unwrap();
        raw.as_object_mut().unwrap().remove("source");
        insert_raw_snapshot(&only_legacy, "2026-12-19T00:04:00+00:00", &raw);
        assert!(only_legacy.latest_snapshot(DataSource::Live).unwrap().is_none());
    }

    #[test]
    fn latest_complete_snapshot_skips_newer_partial_rows() {
        let store = Storage::open_in_memory().unwrap();
        let complete = snap_at(1, Some(DataSource::Live), complete_cash());
        let missing_cash = snap_at(2, Some(DataSource::Live), complete_cash()[..1].to_vec());
        let mut fallback_fx = snap_at(3, Some(DataSource::Live), complete_cash());
        fallback_fx.fx_source = pbai_core::FxSource::ConfigFallback;
        let mock_complete = snap_at(4, Some(DataSource::Mock), complete_cash());
        for s in [&complete, &missing_cash, &fallback_fx, &mock_complete] {
            store.save_snapshot(s).unwrap();
        }
        assert_eq!(
            store.latest_snapshot(DataSource::Live).unwrap().unwrap().id,
            fallback_fx.id
        );
        assert_eq!(
            store.latest_complete_snapshot(DataSource::Live).unwrap().unwrap().id,
            complete.id
        );
    }

    #[test]
    fn snapshot_before_filters_by_source() {
        let store = Storage::open_in_memory().unwrap();
        let live = snap_at(1, Some(DataSource::Live), complete_cash());
        let mock = snap_at(2, Some(DataSource::Mock), complete_cash());
        store.save_snapshot(&live).unwrap();
        store.save_snapshot(&mock).unwrap();
        let cutoff = mock.captured_at + chrono::Duration::minutes(1);
        assert_eq!(
            store.snapshot_before(DataSource::Live, cutoff).unwrap().unwrap().id,
            live.id
        );
        assert_eq!(
            store.snapshot_before(DataSource::Mock, cutoff).unwrap().unwrap().id,
            mock.id
        );
        assert!(store
            .snapshot_before(DataSource::Mock, mock.captured_at)
            .unwrap()
            .is_none());
    }

    fn sample_backtest(
        source: Option<DataSource>,
        fx_source: pbai_core::FxSource,
    ) -> BacktestResult {
        BacktestResult {
                schedule: pbai_core::RebalanceSchedule::Monthly,
                start_date: "2026-01-01".to_string(),
                end_date: "2026-06-01".to_string(),
                trading_days: 100,
                initial_capital_krw: Decimal::from(10_000_000),
                total_contributed_krw: Decimal::from(10_000_000),
                final_equity_krw: Decimal::from(10_850_000),
                total_return_pct: Decimal::from(85) / Decimal::from(10),
                cagr_pct: Decimal::from(22),
                annualized_volatility_pct: Decimal::from(14),
                sharpe_ratio: Decimal::from(13) / Decimal::from(10),
                sortino_ratio: Decimal::from(18) / Decimal::from(10),
                calmar_ratio: Decimal::from(21) / Decimal::from(10),
                max_drawdown_pct: Decimal::from(-7),
                rebalance_count: 4,
                total_fees_krw: Decimal::from(4500),
                turnover_pct: Decimal::from(18),
                equity_curve: Vec::new(),
            source,
            fx_source,
        }
    }

    fn insert_raw_backtest(store: &Storage, created_at: &str, run: serde_json::Value) {
        store
            .conn
            .execute(
                "INSERT INTO backtest_runs
                 (id, created_at, schedule_label, start_date, end_date, cagr_pct, sharpe_ratio, max_drawdown_pct, payload_json)
                 VALUES (?1, ?2, 'x', 'a', 'b', '0', '0', '0', ?3)",
                params![Uuid::new_v4().to_string(), created_at, run.to_string()],
            )
            .unwrap();
    }

    #[test]
    fn backtest_without_source_or_with_estimated_fx_is_not_saved() {
        let store = Storage::open_in_memory().unwrap();
        for (source, fx) in [
            (Some(DataSource::Live), pbai_core::FxSource::ConfigFallback),
            (Some(DataSource::Live), pbai_core::FxSource::Unknown),
            (None, pbai_core::FxSource::Fetched),
        ] {
            assert!(matches!(
                store.save_backtest_run(&sample_backtest(source, fx)),
                Err(StorageError::Rejected(_))
            ));
        }
        assert!(store.list_backtest_runs(5).unwrap().is_empty());

        store
            .save_backtest_run(&sample_backtest(
                Some(DataSource::Mock),
                pbai_core::FxSource::Fetched,
            ))
            .unwrap();
        let payload: String = store
            .conn
            .query_row("SELECT payload_json FROM backtest_runs", [], |r| r.get(0))
            .unwrap();
        let payload: serde_json::Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(payload["source"], "mock");
        assert_eq!(payload["fx_source"], "fetched");
    }

    #[test]
    fn prompt_backtest_matches_source_and_needs_a_fetched_rate() {
        let store = Storage::open_in_memory().unwrap();
        // Legacy run: neither field present.
        let mut legacy =
            serde_json::to_value(sample_backtest(None, pbai_core::FxSource::Fetched)).unwrap();
        legacy.as_object_mut().unwrap().remove("source");
        legacy.as_object_mut().unwrap().remove("fx_source");
        let legacy_read: BacktestResult = serde_json::from_value(legacy.clone()).unwrap();
        assert_eq!(legacy_read.source, None);
        assert_eq!(legacy_read.fx_source, pbai_core::FxSource::Unknown);
        insert_raw_backtest(&store, "2026-12-19T00:01:00+00:00", legacy);
        assert!(store.latest_backtest_for_prompt(DataSource::Live).unwrap().is_none());
        assert!(store.latest_backtest_for_prompt(DataSource::Mock).unwrap().is_none());

        // A MOCK run never reaches a LIVE prompt.
        let mock = serde_json::to_value(sample_backtest(
            Some(DataSource::Mock),
            pbai_core::FxSource::Fetched,
        ))
        .unwrap();
        insert_raw_backtest(&store, "2026-12-19T00:02:00+00:00", mock);
        assert!(store.latest_backtest_for_prompt(DataSource::Live).unwrap().is_none());
        assert!(store.latest_backtest_for_prompt(DataSource::Mock).unwrap().is_some());

        // A LIVE run on an estimated rate (e.g. written by other code) is left out.
        let estimated = serde_json::to_value(sample_backtest(
            Some(DataSource::Live),
            pbai_core::FxSource::ConfigFallback,
        ))
        .unwrap();
        insert_raw_backtest(&store, "2026-12-19T00:03:00+00:00", estimated);
        assert!(store.latest_backtest_for_prompt(DataSource::Live).unwrap().is_none());

        // A matching, fetched LIVE run goes in.
        store
            .save_backtest_run(&sample_backtest(
                Some(DataSource::Live),
                pbai_core::FxSource::Fetched,
            ))
            .unwrap();
        let got = store.latest_backtest_for_prompt(DataSource::Live).unwrap().unwrap();
        assert_eq!(got.source, Some(DataSource::Live));
        assert_eq!(got.fx_source, pbai_core::FxSource::Fetched);
    }

    #[test]
    fn latest_complete_snapshot_reads_at_most_the_scan_limit() {
        let store = Storage::open_in_memory().unwrap();
        // The only complete row sits just past the limit, behind partial rows.
        let complete = snap_at(0, Some(DataSource::Live), complete_cash());
        store.save_snapshot(&complete).unwrap();
        for i in 1..=COMPLETE_SNAPSHOT_SCAN_LIMIT as i64 {
            let partial = snap_at(i, Some(DataSource::Live), complete_cash()[..1].to_vec());
            store.save_snapshot(&partial).unwrap();
        }
        assert!(store.latest_complete_snapshot(DataSource::Live).unwrap().is_none());

        // One more complete row inside the window is found.
        let newer = snap_at(10_000, Some(DataSource::Live), complete_cash());
        store.save_snapshot(&newer).unwrap();
        assert_eq!(
            store.latest_complete_snapshot(DataSource::Live).unwrap().unwrap().id,
            newer.id
        );
    }

    /// `init_schema` SQL exactly as it was at db2c958, before any of the data-quality changes.
    const SCHEMA_AT_DB2C958: &str = "
        PRAGMA journal_mode = WAL;
        PRAGMA foreign_keys = ON;

        CREATE TABLE IF NOT EXISTS portfolio_snapshots (
            id TEXT PRIMARY KEY,
            captured_at TEXT NOT NULL,
            fx_usd_krw TEXT NOT NULL,
            total_krw TEXT NOT NULL,
            track_a_krw TEXT NOT NULL,
            track_b_krw TEXT NOT NULL,
            payload_json TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_snapshots_captured_at
            ON portfolio_snapshots(captured_at DESC);

        CREATE TABLE IF NOT EXISTS ips_policies (
            id INTEGER PRIMARY KEY CHECK (id = 1),
            updated_at TEXT NOT NULL,
            payload_json TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS agent_routing_policies (
            id INTEGER PRIMARY KEY CHECK (id = 1),
            updated_at TEXT NOT NULL,
            payload_json TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS ui_preferences (
            id INTEGER PRIMARY KEY CHECK (id = 1),
            updated_at TEXT NOT NULL,
            payload_json TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS asset_overrides (
            symbol TEXT PRIMARY KEY,
            track TEXT NOT NULL,
            asset_class TEXT NOT NULL,
            fx_exposure TEXT NOT NULL,
            note TEXT,
            updated_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS strategy_reports (
            id TEXT PRIMARY KEY,
            horizon TEXT NOT NULL,
            period_key TEXT NOT NULL,
            created_at TEXT NOT NULL,
            model_used TEXT NOT NULL,
            input_tokens INTEGER NOT NULL,
            output_tokens INTEGER NOT NULL,
            summary TEXT NOT NULL,
            payload_json TEXT NOT NULL,
            raw_markdown TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_reports_horizon_created
            ON strategy_reports(horizon, created_at DESC);

        CREATE TABLE IF NOT EXISTS strategy_actions (
            id TEXT PRIMARY KEY,
            report_id TEXT NOT NULL REFERENCES strategy_reports(id) ON DELETE CASCADE,
            horizon TEXT NOT NULL,
            track TEXT,
            symbol TEXT,
            action_kind TEXT NOT NULL,
            suggested_amount_krw TEXT,
            suggested_amount_usd TEXT,
            rationale TEXT NOT NULL,
            priority TEXT NOT NULL,
            status TEXT NOT NULL,
            user_note TEXT,
            updated_at TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_actions_status_updated
            ON strategy_actions(status, updated_at DESC);

        CREATE TABLE IF NOT EXISTS watchlist_items (
            symbol TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            track TEXT NOT NULL,
            note TEXT,
            added_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS rebalance_plans (
            id TEXT PRIMARY KEY,
            created_at TEXT NOT NULL,
            mode TEXT NOT NULL,
            new_cash_krw TEXT NOT NULL,
            drift_before_pct TEXT NOT NULL,
            drift_after_pct TEXT NOT NULL,
            payload_json TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_rebalance_created
            ON rebalance_plans(created_at DESC);

        CREATE TABLE IF NOT EXISTS backtest_runs (
            id TEXT PRIMARY KEY,
            created_at TEXT NOT NULL,
            schedule_label TEXT NOT NULL,
            start_date TEXT NOT NULL,
            end_date TEXT NOT NULL,
            cagr_pct TEXT NOT NULL,
            sharpe_ratio TEXT NOT NULL,
            max_drawdown_pct TEXT NOT NULL,
            payload_json TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_backtest_created
            ON backtest_runs(created_at DESC);

        CREATE TABLE IF NOT EXISTS agent_task_runs (
            id TEXT PRIMARY KEY,
            kind TEXT NOT NULL,
            title TEXT NOT NULL,
            is_finished INTEGER NOT NULL,
            is_error INTEGER NOT NULL,
            started_at TEXT NOT NULL,
            elapsed_ms INTEGER NOT NULL,
            payload_json TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_agent_tasks_started
            ON agent_task_runs(started_at DESC);

        CREATE TABLE IF NOT EXISTS investment_memories (
            id TEXT PRIMARY KEY,
            slug TEXT NOT NULL UNIQUE,
            title TEXT NOT NULL,
            category TEXT NOT NULL,
            symbol TEXT,
            content_md TEXT NOT NULL,
            enabled INTEGER NOT NULL DEFAULT 1,
            updated_at TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_memories_updated
            ON investment_memories(updated_at DESC);

        CREATE TABLE IF NOT EXISTS advisor_threads (
            thread_key TEXT PRIMARY KEY,
            updated_at TEXT NOT NULL,
            messages_json TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_advisor_threads_updated
            ON advisor_threads(updated_at DESC);
    ";

    /// A snapshot payload in the pre-change format: no `source`, no `fx_source`, cash filled with 0.
    fn legacy_snapshot_payload(id: Uuid, captured_at: &str) -> String {
        format!(
            r#"{{"id":"{id}","captured_at":"{captured_at}","account_seq":1,"account_no_masked":"1234***8901","fx_usd_krw":"1400","holdings":[],"cash":[{{"currency":"KRW","buying_power":"0"}},{{"currency":"USD","buying_power":"0"}}]}}"#
        )
    }

    fn schema_rows(conn: &Connection) -> Vec<(String, String, String, Option<String>)> {
        let mut stmt = conn
            .prepare("SELECT type, name, tbl_name, sql FROM sqlite_master ORDER BY type, name")
            .unwrap();
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .unwrap()
            .map(|r| r.unwrap())
            .collect()
    }

    fn payload_bytes(conn: &Connection, id: Uuid) -> Vec<u8> {
        conn.query_row(
            "SELECT CAST(payload_json AS BLOB) FROM portfolio_snapshots WHERE id = ?1",
            params![id.to_string()],
            |r| r.get(0),
        )
        .unwrap()
    }

    #[test]
    fn opening_an_old_database_keeps_its_schema_and_rows_byte_for_byte() {
        let dir = std::env::temp_dir().join(format!("pbai-legacy-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("pbai.db");

        // An old database: old schema, old-format rows.
        let legacy_ids = [Uuid::new_v4(), Uuid::new_v4()];
        let schema_before;
        let payloads_before: Vec<Vec<u8>>;
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(SCHEMA_AT_DB2C958).unwrap();
            for (i, id) in legacy_ids.iter().enumerate() {
                let at = format!("2026-12-1{}T00:00:00+00:00", i + 1);
                let payload = legacy_snapshot_payload(*id, &at);
                // The old format still parses with the new code.
                let parsed: PortfolioSnapshot = serde_json::from_str(&payload).unwrap();
                assert_eq!(parsed.source, None);
                assert_eq!(parsed.fx_source, pbai_core::FxSource::Unknown);
                assert_eq!(parsed.cash_for(Currency::Usd), Some(Decimal::ZERO));
                conn.execute(
                    "INSERT INTO portfolio_snapshots
                     (id, captured_at, fx_usd_krw, total_krw, track_a_krw, track_b_krw, payload_json)
                     VALUES (?1, ?2, '1400', '0', '0', '0', ?3)",
                    params![id.to_string(), at, payload],
                )
                .unwrap();
            }
            schema_before = schema_rows(&conn);
            payloads_before = legacy_ids.iter().map(|id| payload_bytes(&conn, *id)).collect();
        }

        // Open with the new code, run the source lookups, store one new snapshot.
        {
            let store = Storage::open(&path).unwrap();
            for source in [DataSource::Live, DataSource::Mock] {
                assert!(store.latest_snapshot(source).unwrap().is_none());
                assert!(store.latest_complete_snapshot(source).unwrap().is_none());
            }
            store
                .save_snapshot(&snap_at(10, Some(DataSource::Live), complete_cash()))
                .unwrap();
            assert!(store.latest_snapshot(DataSource::Live).unwrap().is_some());
        }

        let conn = Connection::open(&path).unwrap();
        assert_eq!(schema_rows(&conn), schema_before, "table definitions changed");
        for (id, before) in legacy_ids.iter().zip(&payloads_before) {
            assert_eq!(&payload_bytes(&conn, *id), before, "legacy payload {id} changed");
        }
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM portfolio_snapshots", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 3);
        drop(conn);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
