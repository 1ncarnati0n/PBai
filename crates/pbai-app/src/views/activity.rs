use ely_gpui_component::{
    buttons::{Button, ButtonVariant, IconButton, SegmentedControl},
    chat::StreamingMarkdown,
    data_display::{Badge, Tone},
    documents::MarkdownRenderer,
    primitives::IconName,
    theme::{ActiveTheme, ControlSize, Palette, Radius, TextSize},
    typography::tabular,
};
use gpui::{
    Context, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::*, px, rgba,
};
use pbai_core::{AgentTaskRun, PipelineKind, StageStatus};

use crate::state::{ActivePage, PbaiApp};
use crate::views::{card, ratio_bar, sub_panel};

fn filter_key(filter: Option<PipelineKind>) -> &'static str {
    match filter {
        None => "all",
        Some(PipelineKind::StrategyAnalysis) => "strategy",
        Some(PipelineKind::AdvisorChat) => "advisor",
        Some(PipelineKind::PortfolioSync) | Some(PipelineKind::ModelSync) => "sync",
    }
}

fn parse_filter(raw: &str) -> Option<PipelineKind> {
    match raw {
        "strategy" => Some(PipelineKind::StrategyAnalysis),
        "advisor" => Some(PipelineKind::AdvisorChat),
        "sync" => Some(PipelineKind::PortfolioSync),
        _ => None,
    }
}

fn matches_filter(task: &AgentTaskRun, filter: Option<PipelineKind>) -> bool {
    match filter {
        None => true,
        Some(PipelineKind::PortfolioSync) => {
            matches!(task.kind, PipelineKind::PortfolioSync | PipelineKind::ModelSync)
        }
        Some(k) => task.kind == k,
    }
}

pub fn render_activity_view(app: &PbaiApp, cx: &mut Context<PbaiApp>) -> impl IntoElement {
    let theme = cx.theme();
    let colors = theme.colors.clone();
    let radius_md = theme.radius(Radius::Md);
    let radius_lg = theme.radius(Radius::Lg);
    let text_xs = theme.text_size(TextSize::Xs);
    let text_sm = theme.text_size(TextSize::Sm);
    let text_md = theme.text_size(TextSize::Md);
    let entity = cx.entity();

    let e_backdrop = entity.clone();
    let e_filter = entity.clone();
    let e_clear = entity.clone();
    let e_close = entity.clone();

    let filtered_tasks: Vec<&AgentTaskRun> = app
        .agent_tasks
        .iter()
        .filter(|t| matches_filter(t, app.activity_filter))
        .collect();

    let selected_task: Option<&AgentTaskRun> = app
        .selected_activity_task_id
        .and_then(|id| filtered_tasks.iter().copied().find(|t| t.id == id))
        .or_else(|| filtered_tasks.first().copied());

    let running_count = app.active_running_tasks_count();
    let finished_count = app.agent_tasks.iter().filter(|t| t.is_finished).count();
    let count_badge = if running_count > 0 {
        Badge::new(format!("실행 중 {running_count}건"))
            .tone(Tone::Info)
            .dot()
    } else {
        Badge::new(format!("이력 {}건", app.agent_tasks.len())).tone(Tone::Neutral)
    };

    // Header
    let header = div()
        .flex_none()
        .h(px(48.0))
        .px_4()
        .bg(colors.surface)
        .border_b_1()
        .border_color(colors.border)
        .flex()
        .flex_row()
        .justify_between()
        .items_center()
        .gap_3()
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .text_size(text_md)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.fg)
                        .child("에이전트 Activity 모니터"),
                )
                .child(count_badge),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .child(
                    SegmentedControl::new("activity-filter-seg", filter_key(app.activity_filter))
                        .size(ControlSize::Sm)
                        .segment("all", "전체", None)
                        .segment("strategy", "전략 분석", None)
                        .segment("advisor", "AI 어드바이저", None)
                        .segment("sync", "계좌 조회", None)
                        .on_change(move |val, _, cx| {
                            let next = parse_filter(val.as_ref());
                            e_filter.update(cx, |app, cx| app.set_activity_filter(next, cx));
                        }),
                )
                .child(
                    Button::new("activity-clear-finished", "완료 이력 정리")
                        .variant(ButtonVariant::Outline)
                        .size(ControlSize::Sm)
                        .disabled(finished_count == 0)
                        .on_click(move |_, _, cx| {
                            e_clear.update(cx, |app, cx| app.clear_finished_activity_tasks(cx));
                        }),
                )
                .child(
                    IconButton::new("activity-close-btn", IconName::X)
                        .variant(ButtonVariant::Ghost)
                        .size(ControlSize::Sm)
                        .tooltip("Activity 닫기 (⌘J)")
                        .on_click(move |_, _, cx| {
                            e_close.update(cx, |app, cx| app.close_activity_view(cx));
                        }),
                ),
        );

    // Left list pane
    let mut list_scroll = div()
        .id("activity-task-list")
        .w(px(300.0))
        .flex_none()
        .h_full()
        .min_h_0()
        .overflow_y_scroll()
        .border_r_1()
        .border_color(colors.border)
        .bg(colors.surface)
        .p_2()
        .flex()
        .flex_col()
        .gap_1p5();

    if filtered_tasks.is_empty() {
        list_scroll = list_scroll.child(
            div()
                .p_3()
                .text_size(text_xs)
                .text_color(colors.fg_muted)
                .child("실행된 에이전트 작업 이력이 없습니다. 전략 분석이나 AI 어드바이저 질의를 실행하면 여기에 타임라인이 기록됩니다."),
        );
    } else {
        for (idx, task) in filtered_tasks.iter().enumerate() {
            let is_selected = selected_task.is_some_and(|s| s.id == task.id);
            let task_id = task.id;
            let e_sel = entity.clone();

            let (status_badge_lbl, status_tone, bar_color) = if task.is_error {
                ("실패", Tone::Danger, colors.danger)
            } else if task.is_finished {
                ("완료", Tone::Success, colors.success)
            } else {
                ("실행 중", Tone::Info, colors.info)
            };

            let time_str = task
                .started_at
                .with_timezone(&chrono::Local)
                .format("%m/%d %H:%M:%S")
                .to_string();
            let elapsed_s = (task.elapsed_ms as f64) / 1000.0;
            let total_tok = task.total_tokens();
            let meta_line = if !task.is_finished {
                format!("{}% · {} · {:.1}s", task.percent, task.active_label, elapsed_s)
            } else if total_tok > 0 {
                format!("{time_str} · {:.1}s · {total_tok} tok", elapsed_s)
            } else {
                format!("{time_str} · {:.1}s", elapsed_s)
            };

            let mut item = div()
                .id(("activity-row", idx))
                .w_full()
                .px_2p5()
                .py_2()
                .rounded(radius_md)
                .cursor_pointer()
                .flex()
                .flex_col()
                .gap_1()
                .on_click(move |_, _, cx| {
                    e_sel.update(cx, |app, cx| app.select_activity_task(task_id, cx));
                });

            if is_selected {
                item = item
                    .bg(colors.active)
                    .border_1()
                    .border_color(colors.border_strong);
            } else {
                item = item
                    .border_1()
                    .border_color(colors.border.opacity(0.4))
                    .hover(|s| s.bg(colors.hover));
            }

            item = item
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_between()
                        .items_center()
                        .gap_1()
                        .child(Badge::new(task.kind.label_ko()).tone(Tone::Neutral))
                        .child(Badge::new(status_badge_lbl).tone(status_tone)),
                )
                .child(
                    div()
                        .text_size(text_xs)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.fg)
                        .truncate()
                        .child(task.title.clone()),
                )
                .child(tabular(
                    div()
                        .text_size(text_xs)
                        .text_color(colors.fg_subtle)
                        .truncate()
                        .child(meta_line),
                ));

            if !task.is_finished {
                item = item.child(ratio_bar(task.percent as f32, bar_color, cx));
            }

            list_scroll = list_scroll.child(item);
        }
    }

    // Right detail pane
    let detail_pane = match selected_task {
        Some(task) => render_task_detail(app, task, &colors, text_xs, text_sm, entity.clone(), cx)
            .into_any_element(),
        None => div()
            .flex_1()
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .text_size(text_sm)
            .text_color(colors.fg_muted)
            .child("좌측 목록에서 작업을 선택하면 상세 실행 타임라인을 확인할 수 있습니다.")
            .into_any_element(),
    };

    let body = div()
        .flex_1()
        .min_h_0()
        .w_full()
        .flex()
        .flex_row()
        .overflow_hidden()
        .child(list_scroll)
        .child(detail_pane);

    let modal = div()
        .id("pbai-activity-modal")
        .occlude()
        .shadow_lg()
        .w(px(960.0))
        .max_w(px(1080.0))
        .h(px(620.0))
        .bg(colors.bg)
        .border_1()
        .border_color(colors.border)
        .rounded(radius_lg)
        .overflow_hidden()
        .flex()
        .flex_col()
        .child(header)
        .child(body);

    div()
        .id("pbai-activity-overlay")
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .id("pbai-activity-backdrop")
                .absolute()
                .inset_0()
                .bg(rgba(0x00000055))
                .on_click(move |_, _, cx| {
                    e_backdrop.update(cx, |app, cx| app.close_activity_view(cx));
                }),
        )
        .child(modal)
}

#[allow(clippy::too_many_arguments)]
fn render_task_detail(
    app: &PbaiApp,
    task: &AgentTaskRun,
    colors: &Palette,
    text_xs: gpui::Rems,
    text_sm: gpui::Rems,
    entity: Entity<PbaiApp>,
    cx: &gpui::App,
) -> impl IntoElement {
    let status_tone = if task.is_error {
        Tone::Danger
    } else if task.is_finished {
        Tone::Success
    } else {
        Tone::Info
    };
    let bar_color = if task.is_error {
        colors.danger
    } else if task.is_finished {
        colors.success
    } else {
        colors.info
    };

    let elapsed_s = (task.elapsed_ms as f64) / 1000.0;
    let started_local = task
        .started_at
        .with_timezone(&chrono::Local)
        .format("%Y-%m-%d %H:%M:%S")
        .to_string();

    let mut action_buttons = div().flex().flex_row().flex_wrap().gap_1p5();
    match task.kind {
        PipelineKind::StrategyAnalysis => {
            let e_open = entity.clone();
            let h = task.horizon.unwrap_or(app.selected_horizon);
            action_buttons = action_buttons.child(
                Button::new("act-det-open-strategy", "전략 리포트 열기")
                    .variant(ButtonVariant::Subtle)
                    .size(ControlSize::Sm)
                    .on_click(move |_, _, cx| {
                        e_open.update(cx, |app, cx| {
                            app.close_activity_view(cx);
                            app.open_strategy_horizon(h, cx);
                        });
                    }),
            );
            if task.is_error {
                let e_retry = entity.clone();
                action_buttons = action_buttons.child(
                    Button::new("act-det-retry-strategy", "재실행")
                        .icon(IconName::RefreshCw)
                        .primary()
                        .size(ControlSize::Sm)
                        .disabled(app.is_analyzing)
                        .on_click(move |_, _, cx| {
                            e_retry.update(cx, |app, cx| {
                                app.run_strategy_analysis(h, cx);
                            });
                        }),
                );
            }
        }
        PipelineKind::AdvisorChat => {
            let e_open = entity.clone();
            action_buttons = action_buttons.child(
                Button::new("act-det-open-sidepanel", "AI 패널 열기")
                    .variant(ButtonVariant::Subtle)
                    .size(ControlSize::Sm)
                    .on_click(move |_, _, cx| {
                        e_open.update(cx, |app, cx| {
                            app.close_activity_view(cx);
                            app.ui_prefs.side_panel_open = true;
                            app.save_ui_preferences();
                            cx.notify();
                        });
                    }),
            );
        }
        PipelineKind::PortfolioSync | PipelineKind::ModelSync => {
            let e_open = entity.clone();
            action_buttons = action_buttons.child(
                Button::new("act-det-open-dash", "개요 보기")
                    .variant(ButtonVariant::Subtle)
                    .size(ControlSize::Sm)
                    .on_click(move |_, _, cx| {
                        e_open.update(cx, |app, cx| {
                            app.close_activity_view(cx);
                            app.navigate_to(ActivePage::Dashboard, cx);
                        });
                    }),
            );
        }
    }

    let mut badges = div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_1p5()
        .child(Badge::new(task.status_label_ko()).tone(status_tone))
        .child(Badge::new(task.kind.label_ko()).tone(Tone::Neutral));
    if let Some(m) = &task.model_used {
        badges = badges.child(Badge::new(format!("메인: {m}")).tone(Tone::Accent));
    }
    if let Some(sm) = &task.subagent_model {
        badges = badges.child(Badge::new(format!("서브: {sm}")).tone(Tone::Info));
    }
    if task.input_tokens > 0 || task.output_tokens > 0 {
        badges = badges.child(
            Badge::new(format!(
                "메인 tok {}/{}",
                task.input_tokens, task.output_tokens
            ))
            .tone(Tone::Neutral),
        );
    }
    if task.subagent_input_tokens > 0 || task.subagent_output_tokens > 0 {
        badges = badges.child(
            Badge::new(format!(
                "서브 tok {}/{}",
                task.subagent_input_tokens, task.subagent_output_tokens
            ))
            .tone(Tone::Neutral),
        );
    }

    let summary_card = card(colors)
        .gap_2()
        .child(
            div()
                .flex()
                .flex_row()
                .justify_between()
                .items_start()
                .gap_2()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .text_size(text_sm)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(colors.fg)
                                .child(task.title.clone()),
                        )
                        .child(tabular(
                            div()
                                .text_size(text_xs)
                                .text_color(colors.fg_muted)
                                .child(format!(
                                    "시작 {started_local} · 경과 {elapsed_s:.1}s · 진행률 {}%",
                                    task.percent
                                )),
                        )),
                )
                .child(action_buttons),
        )
        .child(badges)
        .child(ratio_bar(task.percent as f32, bar_color, cx));

    // Pipeline timeline
    let mut timeline_card = card(colors).gap_2().child(
        div()
            .text_size(text_xs)
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(colors.fg_muted)
            .child("파이프라인 단계별 타임라인"),
    );

    if task.stages.is_empty() {
        timeline_card = timeline_card.child(
            div()
                .text_size(text_xs)
                .text_color(colors.fg_subtle)
                .child("기록된 세부 단계 정보가 없습니다."),
        );
    } else {
        for (s_idx, st) in task.stages.iter().enumerate() {
            let (st_label, st_tone) = match st.status {
                StageStatus::Pending => ("○ 대기", Tone::Neutral),
                StageStatus::Running => ("● 실행 중", Tone::Info),
                StageStatus::Completed => ("✓ 완료", Tone::Success),
                StageStatus::Skipped => ("– 건너뜀", Tone::Warning),
                StageStatus::Failed => ("✕ 실패", Tone::Danger),
            };
            timeline_card = timeline_card.child(
                sub_panel(colors)
                    .flex_row()
                    .justify_between()
                    .items_center()
                    .gap_2()
                    .py_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .child(
                                div()
                                    .text_size(text_xs)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(colors.fg)
                                    .child(format!("{}. {}", s_idx + 1, st.label)),
                            )
                            .when_some(st.detail.clone(), |col, d| {
                                col.child(
                                    div()
                                        .text_size(text_xs)
                                        .text_color(colors.fg_muted)
                                        .child(d),
                                )
                            }),
                    )
                    .child(Badge::new(st_label).tone(st_tone)),
            );
        }
    }

    let mut detail_col = div()
        .id("activity-detail-scroll")
        .flex_1()
        .min_w_0()
        .h_full()
        .min_h_0()
        .overflow_y_scroll()
        .p_4()
        .flex()
        .flex_col()
        .gap_3()
        .child(summary_card)
        .child(timeline_card);

    // Live streaming preview if currently running StrategyAnalysis
    if !task.is_finished
        && task.kind == PipelineKind::StrategyAnalysis
        && app.is_analyzing
        && !app.streaming_text.is_empty()
    {
        detail_col = detail_col.child(
            card(colors)
                .gap_2()
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_between()
                        .items_center()
                        .child(
                            div()
                                .text_size(text_xs)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(colors.fg_muted)
                                .child("실시간 Claude 스트리밍"),
                        )
                        .child(Badge::new("Live").tone(Tone::Info).dot()),
                )
                .child(
                    div()
                        .id("activity-live-stream")
                        .max_h(px(180.0))
                        .overflow_y_scroll()
                        .p_2()
                        .rounded(px(6.0))
                        .bg(colors.sunken)
                        .child(StreamingMarkdown::new(
                            "activity-live-md",
                            app.streaming_text.clone(),
                            true,
                        )),
                ),
        );
    }

    // Subagent pre-analysis brief card
    if let Some(brief) = task.subagent_brief.as_deref().filter(|b| !b.trim().is_empty()) {
        let brief_id = SharedString::from(format!("activity-brief-{}", task.id));
        let sub_tok_text = if task.subagent_input_tokens > 0 || task.subagent_output_tokens > 0 {
            Some(format!(
                "tokens {}/{}",
                task.subagent_input_tokens, task.subagent_output_tokens
            ))
        } else {
            None
        };
        detail_col = detail_col.child(
            card(colors)
                .gap_2()
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_between()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .text_size(text_xs)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(colors.fg_muted)
                                .child("서브에이전트 사전 점검 브리프"),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_1()
                                .when_some(task.subagent_model.clone(), |r, m| {
                                    r.child(Badge::new(m).tone(Tone::Info))
                                })
                                .when_some(sub_tok_text, |r, t| {
                                    r.child(Badge::new(t).tone(Tone::Neutral))
                                }),
                        ),
                )
                .child(
                    sub_panel(colors)
                        .child(MarkdownRenderer::new(brief_id, brief.to_string())),
                ),
        );
    }

    // Result summary / detail
    let summary_text = task.summary.as_deref().or(task.detail.as_deref());
    if let Some(text) = summary_text.filter(|s| !s.trim().is_empty()) {
        detail_col = detail_col.child(
            card(colors)
                .gap_1p5()
                .child(
                    div()
                        .text_size(text_xs)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.fg_muted)
                        .child("실행 요약"),
                )
                .child(
                    div()
                        .text_size(text_xs)
                        .text_color(colors.fg)
                        .child(text.to_string()),
                ),
        );
    }

    detail_col
}
