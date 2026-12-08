use ely_gpui_component::{
    buttons::{Button, ButtonVariant, IconButton},
    data_display::{Badge, Tone},
    forms::{Input, Select},
    primitives::IconName,
    theme::{ActiveTheme, ControlSize},
};
use gpui::{
    Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};
use pbai_core::AgentRole;

use crate::state::PbaiApp;
use crate::views::{card, model_choices, sub_panel};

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

pub fn render_advisor(app: &PbaiApp, cx: &mut Context<PbaiApp>) -> impl IntoElement {
    let colors = cx.theme().colors.clone();
    let entity = cx.entity();

    let advisor_profile = app.agent_policy.profile_for(AgentRole::AdvisorChat);
    let model_entity = entity.clone();
    let clear_entity = entity.clone();
    let send_entity = entity.clone();

    // 1. Fixed top bar (controls + model selector + clear)
    let header = card(&colors)
        .flex_none()
        .p_3()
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
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .text_base()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(colors.fg)
                                .child("AI 투자 어드바이저"),
                        )
                        .child(Badge::new("2-Track · IPS 연동").tone(Tone::Info)),
                )
                .child(
                    div()
                        .flex_none()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(
                            div().w(px(240.0)).child(
                                Select::new(
                                    "advisor-model-select",
                                    model_choices(
                                        &app.available_models,
                                        &advisor_profile.model_id,
                                    ),
                                )
                                .selected(advisor_profile.model_id.clone())
                                .size(ControlSize::Sm)
                                .on_change(move |val, _, cx| {
                                    let next = val.to_string();
                                    model_entity.update(cx, |app, cx| {
                                        app.set_agent_model(
                                            AgentRole::AdvisorChat,
                                            next.clone(),
                                            cx,
                                        );
                                    });
                                }),
                            ),
                        )
                        .child(
                            IconButton::new("advisor-clear-chat", IconName::Trash2)
                                .variant(ButtonVariant::Ghost)
                                .size(ControlSize::Sm)
                                .tooltip("대화 내역 비우기")
                                .disabled(app.advisor_messages.is_empty() || app.is_chatting)
                                .on_click(move |_, _, cx| {
                                    clear_entity.update(cx, |app, cx| app.clear_advisor_messages(cx));
                                }),
                        ),
                ),
        );

    // 2. Scrollable centered reading stage (`max_w(860px)`)
    let mut thread_col = div()
        .w_full()
        .max_w(px(860.0))
        .mx_auto()
        .flex()
        .flex_col()
        .gap_3();

    if app.advisor_messages.is_empty() && !app.is_chatting {
        let mut preset_row = div().flex().flex_row().flex_wrap().gap_2();
        for (idx, (label, prompt)) in PRESET_QUESTIONS.iter().enumerate() {
            let e = entity.clone();
            let q = (*prompt).to_string();
            preset_row = preset_row.child(
                Button::new(("advisor-preset", idx), *label)
                    .icon(IconName::Sparkles)
                    .variant(ButtonVariant::Secondary)
                    .size(ControlSize::Sm)
                    .on_click(move |_, _, cx| {
                        e.update(cx, |app, cx| {
                            app.send_advisor_question(q.clone(), cx);
                        });
                    }),
            );
        }

        thread_col = thread_col.child(
            sub_panel(&colors)
                .mt_8()
                .p_5()
                .gap_3()
                .child(
                    div()
                        .text_base()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.fg)
                        .child("현재 포트폴리오 스냅샷과 4단계 전략 컨텍스트가 준비되어 있습니다."),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(colors.fg_muted)
                        .child("아래 추천 질문을 선택하거나 하단 입력창에 자유롭게 질문하세요. 차트 터미널에서 종목별 지표를 질문할 수도 있습니다."),
                )
                .child(preset_row),
        );
    } else {
        for (role, text) in &app.advisor_messages {
            let is_user = role == "user";
            if is_user {
                thread_col = thread_col.child(
                    div().w_full().flex().justify_end().child(
                        div()
                            .max_w(px(620.0))
                            .p_3()
                            .rounded(px(10.0))
                            .bg(colors.info_subtle)
                            .border_1()
                            .border_color(colors.info)
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(colors.info)
                                    .child("나"),
                            )
                            .child(div().text_sm().text_color(colors.fg).child(text.clone())),
                    ),
                );
            } else {
                thread_col = thread_col.child(
                    div().w_full().flex().justify_start().child(
                        div()
                            .max_w(px(740.0))
                            .p_4()
                            .rounded(px(10.0))
                            .bg(colors.surface)
                            .border_1()
                            .border_color(colors.border)
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(colors.fg_muted)
                                    .child("PBai 어드바이저"),
                            )
                            .child(div().text_sm().text_color(colors.fg).child(text.clone())),
                    ),
                );
            }
        }

        if app.is_chatting {
            thread_col = thread_col.child(
                div().w_full().flex().justify_start().child(
                    div()
                        .max_w(px(740.0))
                        .p_4()
                        .rounded(px(10.0))
                        .bg(colors.surface)
                        .border_1()
                        .border_color(colors.info)
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .justify_between()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(colors.info)
                                        .child("PBai 어드바이저"),
                                )
                                .child(Badge::new("Streaming").tone(Tone::Info).dot()),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(colors.fg)
                                .child(if app.advisor_streaming.is_empty() {
                                    "생각 중...".to_string()
                                } else {
                                    app.advisor_streaming.clone()
                                }),
                        ),
                ),
            );
        }
    }

    let messages_scroll = div()
        .id("advisor-messages-scroll")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .bg(colors.surface)
        .border_1()
        .border_color(colors.border)
        .rounded(px(10.0))
        .p_4()
        .child(thread_col);

    // 3. Pinned bottom composer
    let composer = card(&colors)
        .flex_none()
        .p_3()
        .child(
            div()
                .w_full()
                .max_w(px(860.0))
                .mx_auto()
                .flex()
                .flex_row()
                .gap_2()
                .items_center()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(Input::new(&app.advisor_input).size(ControlSize::Md).clearable()),
                )
                .child(
                    div().flex_none().child(
                        Button::new("advisor-send", "질문 전송")
                            .primary()
                            .size(ControlSize::Md)
                            .loading(app.is_chatting)
                            .disabled(app.is_chatting)
                            .on_click(move |_, _, cx| {
                                send_entity.update(cx, |app, cx| {
                                    let q = app.advisor_input.read(cx).text().trim().to_string();
                                    if !q.is_empty() {
                                        app.advisor_input.update(cx, |s, cx| s.set_text("", cx));
                                        app.send_advisor_question(q, cx);
                                    }
                                });
                            }),
                    ),
                ),
        );

    div()
        .size_full()
        .min_h_0()
        .overflow_hidden()
        .flex()
        .flex_col()
        .gap_3()
        .child(header)
        .child(messages_scroll)
        .child(composer)
}
