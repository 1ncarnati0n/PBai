use ely_gpui_component::{
    buttons::{Button, ButtonVariant, SegmentedControl},
    data_display::{Badge, Tone},
    forms::Select,
    theme::{ActiveTheme, ControlSize},
};
use gpui::{
    Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};
use pbai_core::{ActionPriority, ActionStatus, AgentRole, StrategyHorizon};

use crate::format::{
    action_status_label, fmt_krw, fmt_usd, horizon_tab_label, priority_label,
};
use crate::state::PbaiApp;
use crate::views::{card, effort_choices, model_choices, parse_effort, sub_panel};

fn horizon_key(h: StrategyHorizon) -> &'static str {
    match h {
        StrategyHorizon::Daily => "daily",
        StrategyHorizon::Weekly => "weekly",
        StrategyHorizon::Monthly => "monthly",
        StrategyHorizon::Quarterly => "quarterly",
    }
}

fn parse_horizon(raw: &str) -> StrategyHorizon {
    match raw {
        "weekly" => StrategyHorizon::Weekly,
        "monthly" => StrategyHorizon::Monthly,
        "quarterly" => StrategyHorizon::Quarterly,
        _ => StrategyHorizon::Daily,
    }
}

pub fn render_strategy(app: &PbaiApp, cx: &mut Context<PbaiApp>) -> impl IntoElement {
    let colors = cx.theme().colors.clone();
    let entity = cx.entity();

    let e_horizon = entity.clone();
    let tabs = div().flex_none().child(
        SegmentedControl::new("strategy-horizon-seg", horizon_key(app.selected_horizon))
            .size(ControlSize::Md)
            .segment("daily", horizon_tab_label(StrategyHorizon::Daily), None)
            .segment("weekly", horizon_tab_label(StrategyHorizon::Weekly), None)
            .segment("monthly", horizon_tab_label(StrategyHorizon::Monthly), None)
            .segment(
                "quarterly",
                horizon_tab_label(StrategyHorizon::Quarterly),
                None,
            )
            .on_change(move |val, _, cx| {
                let next = parse_horizon(val.as_ref());
                e_horizon.update(cx, |app, cx| {
                    app.selected_horizon = next;
                    cx.notify();
                });
            }),
    );

    let upper = app.selected_horizon.upper_horizons();
    let upper_labels: Vec<String> = upper
        .iter()
        .map(|h| {
            if let Some(r) = app.reports_by_horizon.get(h) {
                format!("{} ({} 주입됨)", h.label_ko(), r.period_key)
            } else {
                format!("{} (미생성)", h.label_ko())
            }
        })
        .collect();
    let context_line = if upper_labels.is_empty() {
        "최상위 전략(분기): IPS 및 현재 2-Track 정량 스냅샷 기준으로 수립합니다.".to_string()
    } else {
        format!("상위 전략 컨텍스트: {}", upper_labels.join(" → "))
    };

    let selected_h = app.selected_horizon;
    let active_role = AgentRole::from_horizon(selected_h);
    let active_profile = app.agent_policy.profile_for(active_role);
    let subagent_profile = app.agent_policy.profile_for(AgentRole::ClassifierSummarizer);
    let run_entity = entity.clone();
    let model_entity = entity.clone();
    let effort_entity = entity.clone();
    let refresh_models_entity = entity.clone();

    let mut root = div()
        .w_full()
        .max_w(px(1160.0))
        .flex()
        .flex_col()
        .gap_4()
        .child(
            card(&colors)
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .justify_between()
                        .items_center()
                        .gap_2()
                        .child(tabs)
                        .child(
                            div().flex_none().child(
                                Button::new(
                                    "run-claude-analysis",
                                    format!("{} 분석 실행", selected_h.label_ko()),
                                )
                                .primary()
                                .size(ControlSize::Md)
                                .loading(app.is_analyzing)
                                .disabled(app.is_analyzing)
                                .on_click(move |_, _, cx| {
                                    run_entity.update(cx, |app, cx| {
                                        app.run_strategy_analysis(selected_h, cx);
                                    });
                                }),
                            ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .justify_between()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_row()
                                .flex_wrap()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .flex_none()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(colors.fg_muted)
                                        .child(format!("{} 모델:", active_role.label_ko())),
                                )
                                .child(
                                    div().w(px(240.0)).flex_none().child(
                                        Select::new(
                                            ("strategy-model-select", selected_h as usize),
                                            model_choices(
                                                &app.available_models,
                                                &active_profile.model_id,
                                            ),
                                        )
                                        .selected(active_profile.model_id.clone())
                                        .size(ControlSize::Sm)
                                        .on_change(move |val, _, cx| {
                                            let next = val.to_string();
                                            model_entity.update(cx, |app, cx| {
                                                app.set_agent_model(active_role, next.clone(), cx);
                                            });
                                        }),
                                    ),
                                )
                                .child(
                                    div().w(px(136.0)).flex_none().child(
                                        Select::new(
                                            ("strategy-effort-select", selected_h as usize),
                                            effort_choices(),
                                        )
                                        .selected(active_profile.effort.as_str())
                                        .size(ControlSize::Sm)
                                        .on_change(move |val, _, cx| {
                                            let next = parse_effort(val.as_ref());
                                            effort_entity.update(cx, |app, cx| {
                                                app.set_agent_effort(active_role, next, cx);
                                            });
                                        }),
                                    ),
                                )
                                .child(
                                    div().flex_none().child(
                                        Button::new("strategy-sync-models", "모델 새로고침")
                                            .variant(ButtonVariant::Ghost)
                                            .size(ControlSize::Sm)
                                            .loading(app.is_loading_models)
                                            .on_click(move |_, _, cx| {
                                                refresh_models_entity
                                                    .update(cx, |app, cx| app.fetch_claude_models(cx));
                                            }),
                                    ),
                                ),
                        )
                        .child(
                            div().flex_none().child(
                                Badge::new(format!(
                                    "서브에이전트: {}",
                                    subagent_profile.model_id
                                ))
                                .tone(Tone::Accent),
                            ),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(colors.fg_muted)
                        .child(context_line),
                ),
        );

    if app.is_analyzing
        || (!app.streaming_text.is_empty()
            && app.reports_by_horizon.get(&selected_h).is_none())
    {
        root = root.child(
            card(&colors)
                .border_color(colors.info)
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_between()
                        .items_center()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(colors.info)
                                .child("Claude 실시간 스트리밍 출력"),
                        )
                        .child(Badge::new("SSE Streaming").tone(Tone::Info).dot()),
                )
                .child(
                    div()
                        .id("strategy-stream-scroll")
                        .max_h(px(260.0))
                        .overflow_y_scroll()
                        .text_xs()
                        .text_color(colors.fg)
                        .p_3()
                        .rounded(px(6.0))
                        .bg(colors.sunken)
                        .border_1()
                        .border_color(colors.border)
                        .child(if app.streaming_text.is_empty() {
                            "응답 대기 중...".to_string()
                        } else {
                            app.streaming_text.clone()
                        }),
                ),
        );
    }

    if let Some(rep) = app.reports_by_horizon.get(&selected_h) {
        root = root
            .child(
                card(&colors)
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .justify_between()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .min_w_0()
                                    .text_base()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(colors.fg)
                                    .child(format!(
                                        "{} 리포트 ({})",
                                        rep.horizon.label_ko(),
                                        rep.period_key
                                    )),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .flex()
                                    .flex_row()
                                    .gap_2()
                                    .child(Badge::new(rep.model_used.clone()).tone(Tone::Neutral))
                                    .child(
                                        Badge::new(format!(
                                            "tokens {}/{}",
                                            rep.input_tokens, rep.output_tokens
                                        ))
                                        .tone(Tone::Info),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(colors.fg)
                            .child(rep.summary.clone()),
                    )
                    .child(section_block(
                        "통합 포트폴리오 & 리스크 분석",
                        &rep.integrated_analysis,
                        &colors,
                    ))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap_3()
                            .child(
                                div().flex_1().min_w_0().child(section_block(
                                    "Track A (원화/국내상장 해외ETF)",
                                    &rep.track_a_analysis,
                                    &colors,
                                )),
                            )
                            .child(
                                div().flex_1().min_w_0().child(section_block(
                                    "Track B (미국달러 직접투자)",
                                    &rep.track_b_analysis,
                                    &colors,
                                )),
                            ),
                    )
                    .child(section_block(
                        "환율 · 신규 자금 배분 가이드",
                        &rep.fx_guidance,
                        &colors,
                    )),
            );

        if !rep.risk_alerts.is_empty() {
            let mut alerts = card(&colors)
                .border_color(colors.warning)
                .bg(colors.warning_subtle)
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.warning)
                        .child("AI 리스크 경고"),
                );
            for item in &rep.risk_alerts {
                alerts =
                    alerts.child(div().text_sm().text_color(colors.fg).child(format!("• {item}")));
            }
            root = root.child(alerts);
        }
    } else if !app.is_analyzing {
        root = root.child(
            card(&colors).child(
                div()
                    .text_sm()
                    .text_color(colors.fg_muted)
                    .child(format!(
                        "저장된 {} 리포트가 아직 없습니다. 상단 버튼을 눌러 분석을 생성하세요.",
                        selected_h.label_ko()
                    )),
            ),
        );
    }

    let horizon_actions: Vec<_> = app
        .actions
        .iter()
        .filter(|a| a.horizon == selected_h)
        .cloned()
        .collect();

    let mut checklist = card(&colors).child(
        div()
            .flex()
            .flex_row()
            .justify_between()
            .items_center()
            .gap_2()
            .child(
                div()
                    .text_base()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(colors.fg)
                    .child(format!(
                        "{} 직접 매매 체크리스트 ({}건)",
                        selected_h.label_ko(),
                        horizon_actions.len()
                    )),
            )
            .child(Badge::new("Read-Only 자문").tone(Tone::Neutral)),
    );

    if horizon_actions.is_empty() {
        checklist = checklist.child(
            div()
                .text_xs()
                .text_color(colors.fg_muted)
                .child("체크리스트 항목이 없습니다."),
        );
    } else {
        for (idx, act) in horizon_actions.iter().enumerate() {
            let act_id = act.id;
            let e_done = entity.clone();
            let e_skip = entity.clone();
            let prio_tone = match act.priority {
                ActionPriority::High => Tone::Danger,
                ActionPriority::Medium => Tone::Warning,
                ActionPriority::Low => Tone::Neutral,
            };
            let st_tone = match act.status {
                ActionStatus::Completed => Tone::Success,
                ActionStatus::Skipped => Tone::Neutral,
                ActionStatus::Pending => Tone::Info,
            };
            let amount_label = match (act.suggested_amount_krw, act.suggested_amount_usd) {
                (Some(k), _) => fmt_krw(k),
                (None, Some(u)) => fmt_usd(u),
                (None, None) => "-".to_string(),
            };

            checklist = checklist.child(
                sub_panel(&colors)
                    .flex_row()
                    .justify_between()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .flex_wrap()
                                    .items_center()
                                    .gap_2()
                                    .child(Badge::new(act.action_kind.as_str()).tone(Tone::Accent))
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(colors.fg)
                                            .child(format!(
                                                "{} · 참고금액 {}",
                                                act.symbol.as_deref().unwrap_or("포트폴리오"),
                                                amount_label
                                            )),
                                    )
                                    .child(Badge::new(priority_label(act.priority)).tone(prio_tone))
                                    .child(Badge::new(action_status_label(act.status)).tone(st_tone)),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(colors.fg_muted)
                                    .child(act.rationale.clone()),
                            ),
                    )
                    .child(
                        div()
                            .flex_none()
                            .flex()
                            .flex_row()
                            .gap_2()
                            .child(
                                Button::new(("act-done", idx), "완료")
                                    .variant(ButtonVariant::Success)
                                    .size(ControlSize::Sm)
                                    .disabled(act.status == ActionStatus::Completed)
                                    .on_click(move |_, _, cx| {
                                        e_done.update(cx, |app, cx| {
                                            app.update_action_status(
                                                act_id,
                                                ActionStatus::Completed,
                                                cx,
                                            );
                                        });
                                    }),
                            )
                            .child(
                                Button::new(("act-skip", idx), "건너뜀")
                                    .variant(ButtonVariant::Secondary)
                                    .size(ControlSize::Sm)
                                    .disabled(act.status == ActionStatus::Skipped)
                                    .on_click(move |_, _, cx| {
                                        e_skip.update(cx, |app, cx| {
                                            app.update_action_status(
                                                act_id,
                                                ActionStatus::Skipped,
                                                cx,
                                            );
                                        });
                                    }),
                            ),
                    ),
            );
        }
    }

    root = root.child(checklist);

    if !app.report_history.is_empty() {
        let mut hist_card = card(&colors).child(
            div()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.fg)
                .child("최근 전략 히스토리"),
        );
        for item in app.report_history.iter().take(6) {
            hist_card = hist_card.child(
                sub_panel(&colors)
                    .flex_row()
                    .justify_between()
                    .items_center()
                    .gap_3()
                    .px_3()
                    .py_1p5()
                    .text_xs()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_color(colors.fg)
                            .child(format!(
                                "[{} · {}] {}",
                                item.horizon.label_ko(),
                                item.period_key,
                                item.summary
                            )),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text_color(colors.fg_subtle)
                            .child(item.created_at.format("%m-%d %H:%M").to_string()),
                    ),
            );
        }
        root = root.child(hist_card);
    }

    root
}

fn section_block(
    title: &'static str,
    body: &str,
    colors: &ely_gpui_component::theme::Palette,
) -> impl IntoElement {
    sub_panel(colors)
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.fg_muted)
                .child(title),
        )
        .child(
            div()
                .text_sm()
                .text_color(colors.fg)
                .child(if body.trim().is_empty() { "-" } else { body }.to_string()),
        )
}
