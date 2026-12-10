use std::sync::Arc;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::domain::StrategyHorizon;

/// High-level pipeline category tracked by `ProcessTracker`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PipelineKind {
    PortfolioSync,
    StrategyAnalysis,
    AdvisorChat,
    ModelSync,
}

impl PipelineKind {
    pub fn label_ko(&self) -> &'static str {
        match self {
            PipelineKind::PortfolioSync => "계좌 조회",
            PipelineKind::StrategyAnalysis => "전략 분석",
            PipelineKind::AdvisorChat => "AI 어드바이저",
            PipelineKind::ModelSync => "모델 조회",
        }
    }
}

/// Execution state of an individual pipeline stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StageStatus {
    Pending,
    Running,
    Completed,
    Skipped,
    Failed,
}

/// Single step within a tracked pipeline.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PipelineStage {
    pub id: String,
    pub label: String,
    pub status: StageStatus,
    pub detail: Option<String>,
}

/// Immutable snapshot emitted to `ProgressHook` whenever a pipeline advances.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProgressSnapshot {
    pub pipeline_id: Uuid,
    pub kind: PipelineKind,
    pub title: String,
    pub current_step: usize,
    pub total_steps: usize,
    pub percent: u8,
    pub active_label: String,
    pub detail: Option<String>,
    pub stages: Vec<PipelineStage>,
    pub is_finished: bool,
    pub is_error: bool,
    pub started_at: DateTime<Utc>,
    pub elapsed_ms: u64,
}

/// Persistent execution record for a tracked agent/pipeline run (`Agent Activity`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentTaskRun {
    pub id: Uuid,
    pub kind: PipelineKind,
    pub title: String,
    #[serde(default)]
    pub horizon: Option<StrategyHorizon>,
    #[serde(default)]
    pub model_used: Option<String>,
    #[serde(default)]
    pub subagent_model: Option<String>,
    #[serde(default)]
    pub subagent_brief: Option<String>,
    #[serde(default)]
    pub input_tokens: u64,
    #[serde(default)]
    pub output_tokens: u64,
    #[serde(default)]
    pub subagent_input_tokens: u64,
    #[serde(default)]
    pub subagent_output_tokens: u64,
    pub percent: u8,
    pub active_label: String,
    pub detail: Option<String>,
    pub stages: Vec<PipelineStage>,
    pub is_finished: bool,
    pub is_error: bool,
    pub started_at: DateTime<Utc>,
    #[serde(default)]
    pub finished_at: Option<DateTime<Utc>>,
    pub elapsed_ms: u64,
    #[serde(default)]
    pub summary: Option<String>,
    #[serde(default)]
    pub related_report_id: Option<Uuid>,
}

impl AgentTaskRun {
    pub fn from_snapshot(snap: &ProgressSnapshot) -> Self {
        Self {
            id: snap.pipeline_id,
            kind: snap.kind,
            title: snap.title.clone(),
            horizon: None,
            model_used: None,
            subagent_model: None,
            subagent_brief: None,
            input_tokens: 0,
            output_tokens: 0,
            subagent_input_tokens: 0,
            subagent_output_tokens: 0,
            percent: snap.percent,
            active_label: snap.active_label.clone(),
            detail: snap.detail.clone(),
            stages: snap.stages.clone(),
            is_finished: snap.is_finished,
            is_error: snap.is_error,
            started_at: snap.started_at,
            finished_at: snap.is_finished.then(Utc::now),
            elapsed_ms: snap.elapsed_ms,
            summary: None,
            related_report_id: None,
        }
    }

    pub fn apply_snapshot(&mut self, snap: &ProgressSnapshot) {
        self.kind = snap.kind;
        self.title = snap.title.clone();
        self.percent = snap.percent;
        self.active_label = snap.active_label.clone();
        self.detail = snap.detail.clone();
        self.stages = snap.stages.clone();
        self.is_finished = snap.is_finished;
        self.is_error = snap.is_error;
        self.elapsed_ms = snap.elapsed_ms;
        if snap.is_finished && self.finished_at.is_none() {
            self.finished_at = Some(Utc::now());
        }
    }

    pub fn status_label_ko(&self) -> &'static str {
        if self.is_error {
            "실패"
        } else if self.is_finished {
            "완료"
        } else {
            "실행 중"
        }
    }

    pub fn total_tokens(&self) -> u64 {
        self.input_tokens
            + self.output_tokens
            + self.subagent_input_tokens
            + self.subagent_output_tokens
    }
}

/// Hook invoked on every stage transition or streaming progress update.
pub trait ProgressHook: Send + Sync {
    fn on_progress(&self, snapshot: ProgressSnapshot);
}

/// Silent progress hook used when no progress listener is attached.
#[derive(Debug, Default)]
pub struct NoopProgressHook;

impl ProgressHook for NoopProgressHook {
    fn on_progress(&self, _snapshot: ProgressSnapshot) {}
}

/// Closure-backed progress hook helper.
pub struct FnProgressHook<F>(pub F)
where
    F: Fn(ProgressSnapshot) + Send + Sync + 'static;

impl<F> ProgressHook for FnProgressHook<F>
where
    F: Fn(ProgressSnapshot) + Send + Sync + 'static,
{
    fn on_progress(&self, snapshot: ProgressSnapshot) {
        (self.0)(snapshot);
    }
}

/// Stateful helper that manages stage transitions and emits `ProgressSnapshot`s to a `ProgressHook`.
pub struct ProcessTracker {
    pipeline_id: Uuid,
    kind: PipelineKind,
    title: String,
    stages: Vec<PipelineStage>,
    current_step: usize,
    percent: u8,
    active_label: String,
    detail: Option<String>,
    is_finished: bool,
    is_error: bool,
    started_at: DateTime<Utc>,
    hook: Arc<dyn ProgressHook>,
}

impl ProcessTracker {
    pub fn new(
        kind: PipelineKind,
        title: impl Into<String>,
        stages: &[(&str, &str)],
        hook: Arc<dyn ProgressHook>,
    ) -> Self {
        let title_str = title.into();
        let stage_items = stages
            .iter()
            .map(|(id, label)| PipelineStage {
                id: (*id).to_string(),
                label: (*label).to_string(),
                status: StageStatus::Pending,
                detail: None,
            })
            .collect::<Vec<_>>();

        let tracker = Self {
            pipeline_id: Uuid::new_v4(),
            kind,
            title: title_str.clone(),
            stages: stage_items,
            current_step: 0,
            percent: 0,
            active_label: title_str,
            detail: Some("파이프라인 시작".to_string()),
            is_finished: false,
            is_error: false,
            started_at: Utc::now(),
            hook,
        };
        tracker.emit();
        tracker
    }

    pub fn pipeline_id(&self) -> Uuid {
        self.pipeline_id
    }

    pub fn start_stage(&mut self, idx: usize, detail: impl Into<Option<String>>) {
        let detail_opt = detail.into();
        if let Some(stage) = self.stages.get_mut(idx) {
            stage.status = StageStatus::Running;
            if let Some(d) = detail_opt.as_ref() {
                stage.detail = Some(d.clone());
            }
            self.current_step = idx + 1;
            self.active_label = stage.label.clone();
            self.detail = detail_opt;
            self.percent = self.base_percent_for_stage(idx, 0.05);
            self.emit();
        }
    }

    /// Interpolates progress smoothly within stage `idx` (`intra_ratio` in `0.0..=1.0`).
    pub fn update_stage_progress(
        &mut self,
        idx: usize,
        intra_ratio: f32,
        detail: impl Into<Option<String>>,
    ) {
        let detail_opt = detail.into();
        if let Some(stage) = self.stages.get_mut(idx) {
            if stage.status == StageStatus::Pending {
                stage.status = StageStatus::Running;
            }
            if let Some(d) = detail_opt.as_ref() {
                stage.detail = Some(d.clone());
                self.detail = Some(d.clone());
            }
            self.current_step = idx + 1;
            self.active_label = stage.label.clone();
            self.percent = self.base_percent_for_stage(idx, intra_ratio.clamp(0.0, 0.98));
            self.emit();
        }
    }

    pub fn complete_stage(&mut self, idx: usize, detail: impl Into<Option<String>>) {
        let detail_opt = detail.into();
        if let Some(stage) = self.stages.get_mut(idx) {
            stage.status = StageStatus::Completed;
            if let Some(d) = detail_opt.as_ref() {
                stage.detail = Some(d.clone());
            }
            self.current_step = idx + 1;
            self.active_label = stage.label.clone();
            self.detail = detail_opt;
            self.percent = self.base_percent_for_stage(idx, 1.0);
            self.emit();
        }
    }

    pub fn skip_stage(&mut self, idx: usize, reason: impl Into<String>) {
        let reason_str = reason.into();
        if let Some(stage) = self.stages.get_mut(idx) {
            stage.status = StageStatus::Skipped;
            stage.detail = Some(reason_str.clone());
            self.current_step = idx + 1;
            self.active_label = format!("{} (건너뜀)", stage.label);
            self.detail = Some(reason_str);
            self.percent = self.base_percent_for_stage(idx, 1.0);
            self.emit();
        }
    }

    pub fn fail_stage(&mut self, idx: usize, error: impl Into<String>) {
        let err_str = error.into();
        if let Some(stage) = self.stages.get_mut(idx) {
            stage.status = StageStatus::Failed;
            stage.detail = Some(err_str.clone());
            self.current_step = idx + 1;
            self.active_label = format!("{} 실패", stage.label);
        }
        self.detail = Some(err_str);
        self.is_finished = true;
        self.is_error = true;
        self.emit();
    }

    pub fn finish(&mut self, detail: impl Into<Option<String>>) {
        self.percent = 100;
        self.current_step = self.stages.len();
        self.active_label = format!("{} 완료", self.title);
        self.detail = detail.into();
        self.is_finished = true;
        self.is_error = false;
        self.emit();
    }

    fn base_percent_for_stage(&self, idx: usize, intra: f32) -> u8 {
        let total = self.stages.len().max(1) as f32;
        let raw = ((idx as f32 + intra) / total) * 100.0;
        raw.round().clamp(0.0, 100.0) as u8
    }

    fn emit(&self) {
        let elapsed_ms = (Utc::now() - self.started_at).num_milliseconds().max(0) as u64;
        self.hook.on_progress(ProgressSnapshot {
            pipeline_id: self.pipeline_id,
            kind: self.kind,
            title: self.title.clone(),
            current_step: self.current_step,
            total_steps: self.stages.len(),
            percent: self.percent,
            active_label: self.active_label.clone(),
            detail: self.detail.clone(),
            stages: self.stages.clone(),
            is_finished: self.is_finished,
            is_error: self.is_error,
            started_at: self.started_at,
            elapsed_ms,
        });
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    #[test]
    fn tracker_emits_monotonic_progress_and_handles_skip_and_fail() {
        let events: Arc<Mutex<Vec<ProgressSnapshot>>> = Arc::new(Mutex::new(Vec::new()));
        let events_ref = events.clone();
        let hook = Arc::new(FnProgressHook(move |snap| {
            events_ref.lock().unwrap().push(snap);
        }));

        let mut tracker = ProcessTracker::new(
            PipelineKind::StrategyAnalysis,
            "전략 분석",
            &[
                ("fetch", "계좌 조회"),
                ("subagent", "GPT 서브에이전트"),
                ("claude", "Claude 메인 전략"),
            ],
            hook,
        );

        tracker.start_stage(0, Some("토스 조회".to_string()));
        tracker.complete_stage(0, None);
        tracker.skip_stage(1, "OPENAI_API_KEY 미설정");
        tracker.start_stage(2, None);
        tracker.update_stage_progress(2, 0.5, Some("스트리밍 중".to_string()));
        tracker.complete_stage(2, None);
        tracker.finish(Some("완료".to_string()));

        let list = events.lock().unwrap();
        assert!(list.len() >= 7);
        assert_eq!(list.first().unwrap().percent, 0);
        assert_eq!(list.last().unwrap().percent, 100);
        assert!(list.last().unwrap().is_finished);
        assert!(!list.last().unwrap().is_error);
        assert_eq!(list.last().unwrap().stages[1].status, StageStatus::Skipped);
    }

    #[test]
    fn tracker_marks_failed_stage() {
        let events: Arc<Mutex<Vec<ProgressSnapshot>>> = Arc::new(Mutex::new(Vec::new()));
        let events_ref = events.clone();
        let hook = Arc::new(FnProgressHook(move |snap| {
            events_ref.lock().unwrap().push(snap);
        }));

        let mut tracker = ProcessTracker::new(
            PipelineKind::PortfolioSync,
            "계좌 조회",
            &[("fetch", "토스 연결")],
            hook,
        );
        tracker.start_stage(0, None);
        tracker.fail_stage(0, "403 Forbidden");

        let last = events.lock().unwrap().last().unwrap().clone();
        assert!(last.is_finished);
        assert!(last.is_error);
        assert_eq!(last.stages[0].status, StageStatus::Failed);
    }

    #[test]
    fn agent_task_run_tracks_snapshots_and_tokens() {
        let events: Arc<Mutex<Vec<ProgressSnapshot>>> = Arc::new(Mutex::new(Vec::new()));
        let events_ref = events.clone();
        let hook = Arc::new(FnProgressHook(move |snap| {
            events_ref.lock().unwrap().push(snap);
        }));

        let mut tracker = ProcessTracker::new(
            PipelineKind::StrategyAnalysis,
            "일간 전략 분석",
            &[("subagent", "서브에이전트"), ("claude", "Claude")],
            hook,
        );
        let pid = tracker.pipeline_id();
        let first = events.lock().unwrap().first().unwrap().clone();
        let mut run = AgentTaskRun::from_snapshot(&first);
        assert_eq!(run.id, pid);
        assert_eq!(run.status_label_ko(), "실행 중");
        assert!(run.finished_at.is_none());

        tracker.start_stage(0, None);
        tracker.complete_stage(0, None);
        tracker.finish(Some("완료".to_string()));
        let last = events.lock().unwrap().last().unwrap().clone();
        run.apply_snapshot(&last);
        run.input_tokens = 1200;
        run.output_tokens = 350;
        run.subagent_input_tokens = 200;
        run.subagent_output_tokens = 80;

        assert_eq!(run.status_label_ko(), "완료");
        assert!(run.finished_at.is_some());
        assert_eq!(run.percent, 100);
        assert_eq!(run.total_tokens(), 1830);
    }
}
