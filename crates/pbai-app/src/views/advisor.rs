use ely_gpui_component::{
    buttons::{Button, ButtonVariant},
    data_display::{Badge, Tone},
    forms::{Input, Select},
    theme::{ActiveTheme, ControlSize},
};
use gpui::{Context, FontWeight, IntoElement, ParentElement, Styled, div, px};
use pbai_core::AgentRole;

use crate::state::PbaiApp;
use crate::views::{card, model_choices};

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

    let mut presets = div().flex().flex_row().flex_wrap().gap_2();
    for (idx, (label, prompt)) in PRESET_QUESTIONS.iter().enumerate() {
        let e = entity.clone();
        let q = (*prompt).to_string();
        presets = presets.child(
            Button::new(("advisor-preset", idx), *label)
                .variant(ButtonVariant::Secondary)
                .size(ControlSize::Sm)
                .disabled(app.is_chatting)
                .on_click(move |_, _, cx| {
                    e.update(cx, |app, cx| {
                        app.send_advisor_question(q.clone(), cx);
                    });
                }),
        );
    }

    let mut messages_box = card(&colors).min_h(px(360.0)).gap_3();
    if app.advisor_messages.is_empty() && !app.is_chatting {
        messages_box = messages_box.child(
            div()
                .text_sm()
                .text_color(colors.fg_muted)
                .child("현재 계좌 스냅샷과 활성화된 분기/월간/주간/일간 전략이 자동으로 컨텍스트에 주입됩니다. 위 추천 질문을 누르거나 아래에 직접 질문을 입력하세요."),
        );
    } else {
        for (role, text) in &app.advisor_messages {
            let is_user = role == "user";
            messages_box = messages_box.child(
                div()
                    .p_3()
                    .rounded(px(8.0))
                    .bg(if is_user {
                        colors.info_subtle
                    } else {
                        colors.sunken
                    })
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if is_user { colors.info } else { colors.fg_muted })
                            .child(if is_user { "나" } else { "PBai 어드바이저" }),
                    )
                    .child(div().text_sm().text_color(colors.fg).child(text.clone())),
            );
        }

        if app.is_chatting {
            messages_box = messages_box.child(
                div()
                    .p_3()
                    .rounded(px(8.0))
                    .bg(colors.sunken)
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
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(colors.info)
                                    .child("PBai 어드바이저 (응답 중...)"),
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
            );
        }
    }

    let advisor_profile = app.agent_policy.profile_for(AgentRole::AdvisorChat);
    let send_entity = entity.clone();
    let model_entity = entity.clone();
    div()
        .flex()
        .flex_col()
        .gap_4()
        .child(
            card(&colors)
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_between()
                        .items_center()
                        .child(
                            div()
                                .text_base()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(colors.fg)
                                .child("AI 투자 어드바이저 (2-Track 컨텍스트 연동)"),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_2()
                                .child(
                                    div().w(px(250.0)).child(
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
                                .child(Badge::new("Read-Only 자문").tone(Tone::Neutral)),
                        ),
                )
                .child(presets),
        )
        .child(messages_box)
        .child(
            card(&colors).child(
                div()
                    .flex()
                    .flex_row()
                    .gap_2()
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .child(Input::new(&app.advisor_input).size(ControlSize::Md).clearable()),
                    )
                    .child(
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
        )
}
