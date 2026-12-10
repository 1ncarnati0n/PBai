use chrono::Timelike;
use ely_gpui_component::{
    buttons::{Button, ButtonVariant, IconButton, SegmentedControl},
    chat::{
        ChatContainer, MessageAvatar, MessageBubble, MessageHeader, Role, SendButton,
        StreamingMarkdown, SuggestionChips, ThinkingIndicator, WelcomeScreen,
    },
    data_display::{Badge, Tone},
    forms::{Input, Select},
    primitives::IconName,
    theme::{ActiveTheme, ControlSize, Palette, Radius, TextSize},
};
use gpui::{
    Context, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::*, px,
};
use pbai_core::{ActionPriority, ActionStatus, AgentRole, SidePanelScope, StrategyHorizon};

use crate::agent_ux::{
    extract_trailing_mention_query, matching_slash_commands, ContextChip, InlineActionProposal,
    SidePanelMode,
};
use crate::format::{action_status_label, fmt_krw, fmt_usd, priority_label};
use crate::state::{ActivePage, PbaiApp, ThreadKey};
use crate::views::{model_choices, sub_panel};

const PRESET_QUESTIONS: &[(&str, &str)] = &[
    (
        "신규자금 Track A vs B 배분",
        "현재 환율과 트랙별 목표 비중 괴리를 기준으로 이번 달 신규 적립금을 Track A와 Track B 중 어디에 얼마씩 넣는 게 유리한지 알려주세요.",
    ),
    (
        "국내상장 해외ETF vs 미국 직접 ETF 중복 점검",
        "내 포트폴리오에서 국내상장 해외ETF(Track A)와 미국 직접 ETF(Track B) 사이의 기초자산 중복과 환노출(UH/H) 리스크를 점검해주세요.",
    ),
    (
        "단일 종목 리스크 및 현금 비중 점검",
        "현재 포트폴리오에서 가장 집중 리스크가 큰 종목과 현금 비중 부족 여부를 진단하고 보완 방안을 제시해주세요.",
    ),
];

pub fn render_side_panel(
    app: &PbaiApp,
    expanded: bool,
    cx: &mut Context<PbaiApp>,
) -> impl IntoElement {
    let theme = cx.theme();
    let colors = theme.colors.clone();
    let radius_md = theme.radius(Radius::Md);
    let radius_lg = theme.radius(Radius::Lg);
    let text_xs = theme.text_size(TextSize::Xs);
    let text_sm = theme.text_size(TextSize::Sm);
    let entity = cx.entity();

    let advisor_profile = app.agent_policy.profile_for(AgentRole::AdvisorChat);
    let current_key = app.current_thread_key();
    let messages = app.current_thread_messages();
    let is_streaming_here = app.is_chatting && app.active_chat_thread == Some(current_key);

    let e_scope = entity.clone();
    let e_expand = entity.clone();
    let e_clear = entity.clone();
    let e_close = entity.clone();
    let e_model = entity.clone();

    // 1. Header bar (44px)
    let expand_icon = if expanded {
        IconName::Columns2
    } else {
        IconName::LayoutGrid
    };
    let expand_tooltip = if expanded {
        "사이드 패널로 축소"
    } else {
        "전체 화면으로 확장"
    };

    let header_bar = div()
        .flex_none()
        .h(px(44.0))
        .px_3()
        .bg(colors.surface)
        .border_b_1()
        .border_color(colors.border)
        .flex()
        .flex_row()
        .justify_between()
        .items_center()
        .gap_2()
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_1p5()
                .min_w_0()
                .child(
                    div()
                        .text_size(text_sm)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.fg)
                        .truncate()
                        .child("AI 어드바이저"),
                )
                .when(is_streaming_here, |row| {
                    row.child(Badge::new("응답 중").tone(Tone::Info).dot())
                }),
        )
        .child(
            div()
                .flex_none()
                .flex()
                .flex_row()
                .items_center()
                .gap_1()
                .child(
                    SegmentedControl::new(
                        "sidepanel-scope-seg",
                        app.ui_prefs.side_panel_scope.as_str(),
                    )
                    .size(ControlSize::Sm)
                    .segment(SidePanelScope::PerView.as_str(), "현재 화면", None)
                    .segment(SidePanelScope::Shared.as_str(), "공유", None)
                    .on_change(move |val, _, cx| {
                        let scope = SidePanelScope::from_str_lossy(val.as_ref());
                        e_scope.update(cx, |app, cx| app.set_side_panel_scope(scope, cx));
                    }),
                )
                .child(
                    IconButton::new("sidepanel-toggle-expand", expand_icon)
                        .variant(ButtonVariant::Ghost)
                        .size(ControlSize::Sm)
                        .tooltip(expand_tooltip)
                        .on_click(move |_, _, cx| {
                            e_expand.update(cx, |app, cx| app.toggle_side_panel_expanded(cx));
                        }),
                )
                .child(
                    IconButton::new("sidepanel-clear-chat", IconName::Trash2)
                        .variant(ButtonVariant::Ghost)
                        .size(ControlSize::Sm)
                        .tooltip("현재 스레드 비우기")
                        .disabled(messages.is_empty() || is_streaming_here)
                        .on_click(move |_, _, cx| {
                            e_clear.update(cx, |app, cx| app.clear_current_thread(cx));
                        }),
                )
                .child(
                    IconButton::new("sidepanel-close", IconName::X)
                        .variant(ButtonVariant::Ghost)
                        .size(ControlSize::Sm)
                        .tooltip("사이드 패널 닫기 (⌘E)")
                        .on_click(move |_, _, cx| {
                            e_close.update(cx, |app, cx| app.toggle_side_panel(cx));
                        }),
                ),
        );

    // 2. Model & mode subbar
    let model_width = if expanded { px(240.0) } else { px(180.0) };
    let mode_badge_tone = match app.side_panel_mode {
        SidePanelMode::Chat => Tone::Neutral,
        SidePanelMode::Task => Tone::Info,
    };
    let context_bar = div()
        .flex_none()
        .px_3()
        .py_1p5()
        .bg(colors.bg)
        .border_b_1()
        .border_color(colors.border)
        .flex()
        .flex_row()
        .justify_between()
        .items_center()
        .gap_2()
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_1p5()
                .min_w_0()
                .child(Badge::new(app.side_panel_mode.label_ko()).tone(mode_badge_tone))
                .child(
                    div()
                        .text_size(text_xs)
                        .text_color(colors.fg_muted)
                        .truncate()
                        .child(format!(
                            "{} · 컨텍스트 {}개",
                            app.active_page.label_ko(),
                            app.active_context_labels().len()
                        )),
                ),
        )
        .child(
            div().w(model_width).flex_none().child(
                Select::new(
                    "sidepanel-model-select",
                    model_choices(&app.available_models, &advisor_profile.model_id),
                )
                .selected(advisor_profile.model_id.clone())
                .size(ControlSize::Sm)
                .on_change(move |val, _, cx| {
                    let next = val.to_string();
                    e_model.update(cx, |app, cx| {
                        app.set_agent_model(AgentRole::AdvisorChat, next.clone(), cx);
                    });
                }),
            ),
        );

    // 3. Stage inside Ely `ChatContainer`
    let context_symbol = app.active_context_symbol();
    let stage = if messages.is_empty() && !is_streaming_here {
        if expanded {
            let local_hour = (chrono::Local::now().hour() as u8).min(23);
            let mut prompts: Vec<(String, String)> = PRESET_QUESTIONS
                .iter()
                .map(|(l, p)| ((*l).to_string(), (*p).to_string()))
                .collect();
            if let Some(sym) = context_symbol.as_deref() {
                prompts.push((
                    format!("{sym} 종목 집중 점검"),
                    format!("{sym} 종목의 현재 2-Track 비중, 환노출 및 최근 추세·리스크를 점검해주세요."),
                ));
            }
            let e_preset = entity.clone();
            let prompts_for_cb = prompts.clone();
            let chips = SuggestionChips::new(
                "sidepanel-starters-expanded",
                prompts
                    .iter()
                    .map(|(label, _)| (label.clone(), IconName::Sparkles)),
                move |ix, _, cx| {
                    if let Some((_, prompt)) = prompts_for_cb.get(ix) {
                        let q = prompt.clone();
                        e_preset.update(cx, |app, cx| app.send_advisor_question(q, cx));
                    }
                },
            );

            WelcomeScreen::new("sidepanel-welcome", local_hour)
                .name("PBai")
                .child(
                    div()
                        .text_center()
                        .text_size(text_sm)
                        .text_color(colors.fg_muted)
                        .child("현재 화면의 2-Track 포트폴리오 스냅샷과 IPS 정책이 컨텍스트로 연결되어 있습니다."),
                )
                .child(chips)
                .into_any_element()
        } else {
            let mut empty_col = div()
                .id("sidepanel-empty-scroll")
                .size_full()
                .overflow_y_scroll()
                .px_3()
                .py_4()
                .flex()
                .flex_col()
                .gap_3()
                .child(
                    sub_panel(&colors)
                        .child(
                            div()
                                .text_size(text_sm)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(colors.fg)
                                .child(format!(
                                    "{} · 2-Track 어드바이저",
                                    app.active_page.label_ko()
                                )),
                        )
                        .child(
                            div()
                                .text_size(text_xs)
                                .text_color(colors.fg_muted)
                                .child("입력창 위 칩에서 컨텍스트를 켜고 끄거나, @종목 멘션과 /명령을 바로 실행할 수 있습니다."),
                        ),
                );

            if let Some(sym) = context_symbol.as_deref() {
                let e_sym = entity.clone();
                let q = format!(
                    "{sym} 종목의 현재 2-Track 비중, 환노출 및 최근 추세·리스크를 점검해주세요."
                );
                empty_col = empty_col.child(
                    Button::new("sidepanel-starter-sym", format!("{sym} 종목 집중 점검"))
                        .icon(IconName::Sparkles)
                        .variant(ButtonVariant::Subtle)
                        .size(ControlSize::Sm)
                        .full_width()
                        .on_click(move |_, _, cx| {
                            let prompt = q.clone();
                            e_sym.update(cx, |app, cx| app.send_advisor_question(prompt, cx));
                        }),
                );
            }

            for (idx, (label, prompt)) in PRESET_QUESTIONS.iter().enumerate() {
                let e_p = entity.clone();
                let q = (*prompt).to_string();
                empty_col = empty_col.child(
                    Button::new(("sidepanel-starter-btn", idx), *label)
                        .icon(IconName::Sparkles)
                        .variant(ButtonVariant::Outline)
                        .size(ControlSize::Sm)
                        .full_width()
                        .on_click(move |_, _, cx| {
                            let question = q.clone();
                            e_p.update(cx, |app, cx| app.send_advisor_question(question, cx));
                        }),
                );
            }

            empty_col.into_any_element()
        }
    } else {
        let mut thread_col = div().w_full().flex().flex_col().gap_3();
        if expanded {
            thread_col = thread_col.max_w(px(860.0)).mx_auto();
        }

        if app.is_chatting && !is_streaming_here {
            thread_col = thread_col.child(
                div()
                    .pb_1()
                    .child(Badge::new("다른 화면 스레드에서 AI가 응답 생성 중...").tone(Tone::Info)),
            );
        }

        for (idx, msg) in messages.iter().enumerate() {
            let is_user = msg.role == "user";
            if is_user {
                let mut user_body = div().flex().flex_col().gap_1p5();
                if !msg.context_labels.is_empty() {
                    let mut badges = div().flex().flex_row().flex_wrap().gap_1();
                    for lbl in &msg.context_labels {
                        badges = badges.child(Badge::new(lbl.clone()).tone(Tone::Neutral));
                    }
                    user_body = user_body.child(badges);
                }
                user_body = user_body.child(div().child(msg.content.clone()));

                thread_col = thread_col.child(
                    MessageBubble::new(Role::User)
                        .avatar(MessageAvatar::new(("sp-u-av", idx), Role::User, "나"))
                        .header(MessageHeader::new(("sp-u-hdr", idx), "나"))
                        .child(user_body),
                );
            } else {
                let mut assistant_body = div().flex().flex_col().gap_2();
                if msg.mode == SidePanelMode::Task {
                    assistant_body = assistant_body.child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1()
                            .child(Badge::new("Task 분석").tone(Tone::Info)),
                    );
                }
                assistant_body = assistant_body.child(StreamingMarkdown::new(
                    ("sp-a-md", idx),
                    msg.content.clone(),
                    false,
                ));
                if !msg.proposals.is_empty() {
                    assistant_body = assistant_body.child(render_inline_proposals(
                        current_key,
                        idx,
                        &msg.proposals,
                        &colors,
                        entity.clone(),
                    ));
                }

                let e_save_mem = entity.clone();
                assistant_body = assistant_body.child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_end()
                        .pt_0p5()
                        .child(
                            Button::new(("sp-save-mem", idx), "메모리에 저장")
                                .icon(IconName::Sparkles)
                                .variant(ButtonVariant::Ghost)
                                .size(ControlSize::Sm)
                                .on_click(move |_, _, cx| {
                                    e_save_mem.update(cx, |app, cx| {
                                        app.save_chat_message_to_memory(current_key, idx, cx);
                                    });
                                }),
                        ),
                );

                thread_col = thread_col.child(
                    MessageBubble::new(Role::Assistant)
                        .avatar(MessageAvatar::new(("sp-a-av", idx), Role::Assistant, "PBai"))
                        .header(
                            MessageHeader::new(("sp-a-hdr", idx), "PBai 어드바이저")
                                .model(advisor_profile.model_id.clone()),
                        )
                        .child(assistant_body),
                );
            }
        }

        if is_streaming_here {
            let live_body = if app.advisor_streaming.is_empty() {
                ThinkingIndicator::new("sidepanel-thinking")
                    .label("포트폴리오 분석 중...")
                    .into_any_element()
            } else {
                StreamingMarkdown::new(
                    "sidepanel-stream-md",
                    app.advisor_streaming.clone(),
                    true,
                )
                .into_any_element()
            };

            thread_col = thread_col.child(
                MessageBubble::new(Role::Assistant)
                    .avatar(MessageAvatar::new("sp-stream-av", Role::Assistant, "PBai"))
                    .header(
                        MessageHeader::new("sp-stream-hdr", "PBai 어드바이저")
                            .model(advisor_profile.model_id.clone()),
                    )
                    .child(live_body),
            );
        }

        div()
            .id("sidepanel-messages-scroll")
            .size_full()
            .overflow_y_scroll()
            .px(if expanded { px(24.0) } else { px(12.0) })
            .py(if expanded { px(20.0) } else { px(12.0) })
            .child(thread_col)
            .into_any_element()
    };

    // 4. Composer stack: (Picker / Autocomplete Tray) + Context Chips + Input + Mode Switch
    let composer = render_composer_area(
        app,
        &colors,
        radius_md,
        radius_lg,
        text_xs,
        entity,
        cx,
    );

    let mut shell = div()
        .size_full()
        .min_h_0()
        .overflow_hidden()
        .bg(colors.bg)
        .flex()
        .flex_col();

    if expanded {
        shell = shell
            .border_1()
            .border_color(colors.border)
            .rounded(radius_md);
    }

    shell
        .child(header_bar)
        .child(context_bar)
        .child(
            div()
                .flex_1()
                .min_h_0()
                .overflow_hidden()
                .child(ChatContainer::new(stage).composer(composer)),
        )
}

fn render_inline_proposals(
    thread_key: ThreadKey,
    msg_idx: usize,
    proposals: &[InlineActionProposal],
    colors: &Palette,
    entity: Entity<PbaiApp>,
) -> impl IntoElement {
    let mut col = div().flex().flex_col().gap_1p5().pt_1();
    for (p_idx, prop) in proposals.iter().enumerate() {
        let prop_id = prop.id;
        let e_done = entity.clone();
        let e_skip = entity.clone();
        let e_save = entity.clone();

        let prio_tone = match prop.priority {
            ActionPriority::High => Tone::Danger,
            ActionPriority::Medium => Tone::Warning,
            ActionPriority::Low => Tone::Neutral,
        };
        let st_tone = match prop.status {
            ActionStatus::Completed => Tone::Success,
            ActionStatus::Skipped => Tone::Neutral,
            ActionStatus::Pending => Tone::Info,
        };
        let amount_label = match (prop.suggested_amount_krw, prop.suggested_amount_usd) {
            (Some(k), _) => fmt_krw(k),
            (None, Some(u)) => fmt_usd(u),
            (None, None) => "-".to_string(),
        };

        let save_ctrl = if prop.saved_to_checklist {
            Badge::new("체크리스트 저장됨 ✓")
                .tone(Tone::Success)
                .into_any_element()
        } else {
            Button::new(("sp-prop-save", msg_idx * 100 + p_idx), "체크리스트 저장")
                .variant(ButtonVariant::Outline)
                .size(ControlSize::Sm)
                .on_click(move |_, _, cx| {
                    e_save.update(cx, |app, cx| {
                        app.save_inline_proposal_to_checklist(thread_key, msg_idx, prop_id, cx);
                    });
                })
                .into_any_element()
        };

        col = col.child(
            sub_panel(colors)
                .gap_1p5()
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap_1p5()
                        .child(Badge::new(prop.action_kind.as_str()).tone(Tone::Accent))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(colors.fg)
                                .child(format!(
                                    "{} · {}",
                                    prop.symbol.as_deref().unwrap_or("포트폴리오"),
                                    amount_label
                                )),
                        )
                        .child(Badge::new(priority_label(prop.priority)).tone(prio_tone))
                        .child(Badge::new(action_status_label(prop.status)).tone(st_tone)),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(colors.fg_muted)
                        .child(prop.rationale.clone()),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap_1p5()
                        .child(
                            Button::new(("sp-prop-done", msg_idx * 100 + p_idx), "완료")
                                .variant(ButtonVariant::Success)
                                .size(ControlSize::Sm)
                                .disabled(prop.status == ActionStatus::Completed)
                                .on_click(move |_, _, cx| {
                                    e_done.update(cx, |app, cx| {
                                        app.set_inline_proposal_status(
                                            thread_key,
                                            msg_idx,
                                            prop_id,
                                            ActionStatus::Completed,
                                            cx,
                                        );
                                    });
                                }),
                        )
                        .child(
                            Button::new(("sp-prop-skip", msg_idx * 100 + p_idx), "건너뜀")
                                .variant(ButtonVariant::Secondary)
                                .size(ControlSize::Sm)
                                .disabled(prop.status == ActionStatus::Skipped)
                                .on_click(move |_, _, cx| {
                                    e_skip.update(cx, |app, cx| {
                                        app.set_inline_proposal_status(
                                            thread_key,
                                            msg_idx,
                                            prop_id,
                                            ActionStatus::Skipped,
                                            cx,
                                        );
                                    });
                                }),
                        )
                        .child(save_ctrl),
                ),
        );
    }
    col
}

fn render_composer_area(
    app: &PbaiApp,
    colors: &Palette,
    radius_md: gpui::Rems,
    radius_lg: gpui::Rems,
    text_xs: gpui::Rems,
    entity: Entity<PbaiApp>,
    cx: &gpui::App,
) -> impl IntoElement {
    let raw_input = app.advisor_input.read(cx).text().to_string();
    let slash_matches = matching_slash_commands(&raw_input);
    let mention_query = if slash_matches.is_empty() {
        extract_trailing_mention_query(&raw_input).map(str::to_string)
    } else {
        None
    };

    let e_view_chip = entity.clone();
    let e_picker_toggle = entity.clone();
    let e_mode = entity.clone();
    let e_send = entity.clone();

    // A. Optional Slash Command or @Mention autocomplete tray
    let tray = if !slash_matches.is_empty() {
        let mut tray_col = div()
            .id("sidepanel-slash-tray")
            .w_full()
            .max_h(px(176.0))
            .overflow_y_scroll()
            .bg(colors.surface)
            .border_1()
            .border_color(colors.border)
            .rounded(radius_md)
            .p_1p5()
            .flex()
            .flex_col()
            .gap_1();

        for (idx, spec) in slash_matches.into_iter().enumerate() {
            let e_cmd = entity.clone();
            let cmd_str = spec.command.to_string();
            tray_col = tray_col.child(
                div()
                    .id(("sp-slash-opt", idx))
                    .px_2()
                    .py_1()
                    .rounded(radius_md)
                    .cursor_pointer()
                    .hover(|s| s.bg(colors.hover))
                    .flex()
                    .flex_row()
                    .justify_between()
                    .items_center()
                    .gap_2()
                    .on_click(move |_, _, cx| {
                        let cmd = cmd_str.clone();
                        e_cmd.update(cx, |app, cx| {
                            let key = app.current_thread_key();
                            app.advisor_drafts.remove(&key);
                            app.advisor_input.update(cx, |s, cx| s.set_text("", cx));
                            app.submit_advisor_input(cmd, cx);
                        });
                    })
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(Badge::new(spec.command).tone(Tone::Info))
                            .child(
                                div()
                                    .text_size(text_xs)
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(colors.fg)
                                    .child(spec.title),
                            ),
                    )
                    .child(
                        div()
                            .text_size(text_xs)
                            .text_color(colors.fg_subtle)
                            .truncate()
                            .child(spec.description),
                    ),
            );
        }
        Some(tray_col.into_any_element())
    } else if let Some(q) = mention_query {
        let q_lower = q.to_ascii_lowercase();
        let mut candidates: Vec<(ContextChip, String)> = vec![
            (ContextChip::IpsPolicy, "IPS 정책 (목표비중·환율 기준선)".to_string()),
            (ContextChip::RebalancePlan, "리밸런싱 시뮬레이션".to_string()),
            (ContextChip::QuantRisk, "퀀트 리스크·상관계수".to_string()),
            (ContextChip::Memory, "투자 메모리 (원칙·종목 논리·복기)".to_string()),
            (ContextChip::StrategyHorizon(StrategyHorizon::Daily), "일간 전략 리포트".to_string()),
            (ContextChip::StrategyHorizon(StrategyHorizon::Weekly), "주간 전략 리포트".to_string()),
            (ContextChip::StrategyHorizon(StrategyHorizon::Monthly), "월간 전략 리포트".to_string()),
            (ContextChip::StrategyHorizon(StrategyHorizon::Quarterly), "분기 전략 리포트".to_string()),
        ];
        for (sym, name) in app.known_symbol_candidates() {
            candidates.push((ContextChip::Symbol(sym.clone()), format!("{sym} · {name}")));
        }
        let filtered: Vec<(ContextChip, String)> = candidates
            .into_iter()
            .filter(|(chip, desc)| {
                q_lower.is_empty()
                    || chip.label().to_ascii_lowercase().contains(&q_lower)
                    || desc.to_ascii_lowercase().contains(&q_lower)
            })
            .take(8)
            .collect();

        if filtered.is_empty() {
            None
        } else {
            let mut tray_col = div()
                .id("sidepanel-mention-tray")
                .w_full()
                .max_h(px(176.0))
                .overflow_y_scroll()
                .bg(colors.surface)
                .border_1()
                .border_color(colors.border)
                .rounded(radius_md)
                .p_1p5()
                .flex()
                .flex_col()
                .gap_1();

            for (idx, (chip, desc)) in filtered.into_iter().enumerate() {
                let e_pick = entity.clone();
                tray_col = tray_col.child(
                    div()
                        .id(("sp-mention-opt", idx))
                        .px_2()
                        .py_1()
                        .rounded(radius_md)
                        .cursor_pointer()
                        .hover(|s| s.bg(colors.hover))
                        .flex()
                        .flex_row()
                        .justify_between()
                        .items_center()
                        .gap_2()
                        .on_click(move |_, _, cx| {
                            let c = chip.clone();
                            e_pick.update(cx, |app, cx| app.apply_mention_suggestion(c, cx));
                        })
                        .child(
                            div()
                                .text_size(text_xs)
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(colors.fg)
                                .child(desc),
                        )
                        .child(Badge::new("컨텍스트 고정").tone(Tone::Neutral)),
                );
            }
            Some(tray_col.into_any_element())
        }
    } else {
        None
    };

    // B. Optional Context Picker Panel (+ 컨텍스트)
    let picker = if app.context_picker_open {
        let static_chips = [
            ContextChip::IpsPolicy,
            ContextChip::RebalancePlan,
            ContextChip::QuantRisk,
            ContextChip::Memory,
            ContextChip::StrategyHorizon(StrategyHorizon::Daily),
            ContextChip::StrategyHorizon(StrategyHorizon::Weekly),
            ContextChip::StrategyHorizon(StrategyHorizon::Monthly),
            ContextChip::StrategyHorizon(StrategyHorizon::Quarterly),
        ];

        let mut static_row = div().flex().flex_row().flex_wrap().gap_1();
        for chip in static_chips {
            let pinned = app.pinned_context_chips.contains(&chip);
            let e_tog = entity.clone();
            let id = format!("sp-pick-{}", chip.chip_id());
            let c = chip.clone();
            static_row = static_row.child(
                Button::new(gpui::SharedString::from(id), chip.label())
                    .variant(if pinned {
                        ButtonVariant::Primary
                    } else {
                        ButtonVariant::Outline
                    })
                    .size(ControlSize::Sm)
                    .on_click(move |_, _, cx| {
                        e_tog.update(cx, |app, cx| app.toggle_context_chip(c.clone(), cx));
                    }),
            );
        }

        let sym_candidates: Vec<(String, String)> =
            app.known_symbol_candidates().into_iter().take(8).collect();
        let mut sym_row = div().flex().flex_row().flex_wrap().gap_1();
        for (sym, _name) in sym_candidates {
            let chip = ContextChip::Symbol(sym.clone());
            let pinned = app.pinned_context_chips.contains(&chip);
            let e_sym = entity.clone();
            sym_row = sym_row.child(
                Button::new(gpui::SharedString::from(format!("sp-pick-sym-{sym}")), sym)
                    .variant(if pinned {
                        ButtonVariant::Primary
                    } else {
                        ButtonVariant::Outline
                    })
                    .size(ControlSize::Sm)
                    .on_click(move |_, _, cx| {
                        e_sym.update(cx, |app, cx| app.toggle_context_chip(chip.clone(), cx));
                    }),
            );
        }

        Some(
            div()
                .id("sidepanel-context-picker")
                .w_full()
                .max_h(px(176.0))
                .overflow_y_scroll()
                .bg(colors.surface)
                .border_1()
                .border_color(colors.border)
                .rounded(radius_md)
                .p_2()
                .flex()
                .flex_col()
                .gap_1p5()
                .child(
                    div()
                        .text_size(text_xs)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.fg_muted)
                        .child("컨텍스트 칩 고정 / 해제"),
                )
                .child(static_row)
                .when(!app.known_symbol_candidates().is_empty(), |col| {
                    col.child(
                        div()
                            .text_size(text_xs)
                            .text_color(colors.fg_subtle)
                            .child("종목 컨텍스트"),
                    )
                    .child(sym_row)
                }),
        )
    } else {
        None
    };

    // C. Context Chips strip above input
    let mut chips_strip = div()
        .w_full()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_1();

    if app.mute_active_view_chip {
        chips_strip = chips_strip.child(
            Button::new("sp-unmute-view-chip", "+ 현재 화면")
                .variant(ButtonVariant::Ghost)
                .size(ControlSize::Sm)
                .on_click(move |_, _, cx| {
                    e_view_chip.update(cx, |app, cx| app.set_mute_active_view_chip(false, cx));
                }),
        );
    } else {
        chips_strip = chips_strip.child(
            Button::new(
                "sp-mute-view-chip",
                format!("화면: {} ×", app.active_page.label_ko()),
            )
            .variant(ButtonVariant::Subtle)
            .size(ControlSize::Sm)
            .on_click(move |_, _, cx| {
                e_view_chip.update(cx, |app, cx| app.set_mute_active_view_chip(true, cx));
            }),
        );

        if app.active_page == ActivePage::Charts {
            if let Some(chart_sym) = app.active_chart_symbol() {
                let already_pinned = app
                    .pinned_context_chips
                    .iter()
                    .any(|c| matches!(c, ContextChip::Symbol(s) if s.eq_ignore_ascii_case(&chart_sym)));
                if !already_pinned {
                    chips_strip = chips_strip.child(
                        Badge::new(format!("차트: {chart_sym}")).tone(Tone::Accent),
                    );
                }
            }
        }
    }

    for chip in &app.pinned_context_chips {
        let c = chip.clone();
        let e_unpin = entity.clone();
        chips_strip = chips_strip.child(
            Button::new(
                gpui::SharedString::from(format!("sp-chip-{}", chip.chip_id())),
                format!("{} ×", chip.label()),
            )
            .variant(ButtonVariant::Subtle)
            .size(ControlSize::Sm)
            .on_click(move |_, _, cx| {
                e_unpin.update(cx, |app, cx| app.unpin_context_chip(&c, cx));
            }),
        );
    }

    chips_strip = chips_strip.child(
        Button::new("sp-toggle-context-picker", "+ 컨텍스트")
            .variant(if app.context_picker_open {
                ButtonVariant::Primary
            } else {
                ButtonVariant::Outline
            })
            .size(ControlSize::Sm)
            .on_click(move |_, _, cx| {
                e_picker_toggle.update(cx, |app, cx| app.toggle_context_picker(cx));
            }),
    );

    // D. Input Box + SendButton
    let input_border = if app.side_panel_mode == SidePanelMode::Task {
        colors.info
    } else {
        colors.border
    };

    let input_box = div()
        .w_full()
        .bg(colors.surface)
        .border_1()
        .border_color(input_border)
        .rounded(radius_lg)
        .p_1p5()
        .flex()
        .flex_row()
        .items_center()
        .gap_2()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(Input::new(&app.advisor_input).size(ControlSize::Md).clearable()),
        )
        .child(SendButton::new(
            "sidepanel-send",
            !app.is_chatting,
            move |_, cx| {
                e_send.update(cx, |app, cx| {
                    let q = app.advisor_input.read(cx).text().trim().to_string();
                    if !q.is_empty() {
                        let key = app.current_thread_key();
                        app.advisor_drafts.remove(&key);
                        app.advisor_input.update(cx, |s, cx| s.set_text("", cx));
                        app.submit_advisor_input(q, cx);
                    }
                });
            },
        ));

    // E. Mode Switch + Hint footer
    let footer_bar = div()
        .w_full()
        .flex()
        .flex_row()
        .justify_between()
        .items_center()
        .gap_2()
        .child(
            SegmentedControl::new("sidepanel-mode-seg", app.side_panel_mode.as_str())
                .size(ControlSize::Sm)
                .segment(SidePanelMode::Chat.as_str(), "Chat", None)
                .segment(SidePanelMode::Task.as_str(), "Task", None)
                .on_change(move |val, _, cx| {
                    let next = SidePanelMode::from_str_lossy(val.as_ref());
                    e_mode.update(cx, |app, cx| app.set_side_panel_mode(next, cx));
                }),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_right()
                .text_size(text_xs)
                .text_color(colors.fg_subtle)
                .truncate()
                .child("@종목 · /명령 · ⌘E"),
        );

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap_1p5()
        .when_some(tray, |col, t| col.child(t))
        .when_some(picker, |col, p| col.child(p))
        .child(chips_strip)
        .child(input_box)
        .child(footer_bar)
}
