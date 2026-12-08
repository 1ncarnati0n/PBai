use chrono::Timelike;
use ely_gpui_component::{
    buttons::{ButtonVariant, IconButton},
    chat::{
        ChatContainer, MessageAvatar, MessageBubble, MessageHeader, Role, SendButton,
        StreamingMarkdown, SuggestionChips, ThinkingIndicator, WelcomeScreen,
    },
    data_display::{Badge, Tone},
    forms::{Input, Select},
    primitives::IconName,
    shell::{Toolbar, ToolbarGroup, ToolbarSeparator},
    theme::{ActiveTheme, ControlSize, Radius, TextSize},
};
use gpui::{
    Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};
use pbai_core::AgentRole;

use crate::state::PbaiApp;
use crate::views::model_choices;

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
    let theme = cx.theme();
    let colors = theme.colors.clone();
    let radius_lg = theme.radius(Radius::Lg);
    let text_md = theme.text_size(TextSize::Md);
    let text_sm = theme.text_size(TextSize::Sm);
    let entity = cx.entity();

    let advisor_profile = app.agent_policy.profile_for(AgentRole::AdvisorChat);
    let model_entity = entity.clone();
    let clear_entity = entity.clone();
    let send_entity = entity.clone();
    let preset_entity = entity.clone();

    // 1. Clean hairline Toolbar header
    let top_toolbar = div()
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
                .gap_2()
                .child(
                    div()
                        .text_size(text_md)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.fg)
                        .child("AI 투자 어드바이저"),
                )
                .child(Badge::new("2-Track · IPS 연동").tone(Tone::Info)),
        )
        .child(
            Toolbar::new()
                .child(
                    ToolbarGroup::new().child(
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
                    ),
                )
                .child(ToolbarSeparator)
                .child(
                    ToolbarGroup::new().child(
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

    // 2. Main stage inside Ely `ChatContainer`
    let stage = if app.advisor_messages.is_empty() && !app.is_chatting {
        let local_hour = (chrono::Local::now().hour() as u8).min(23);
        let chips = SuggestionChips::new(
            "advisor-starters",
            PRESET_QUESTIONS
                .iter()
                .map(|(label, _)| (*label, IconName::Sparkles)),
            move |ix, _, cx| {
                if let Some((_, prompt)) = PRESET_QUESTIONS.get(ix) {
                    let q = (*prompt).to_string();
                    preset_entity.update(cx, |app, cx| app.send_advisor_question(q, cx));
                }
            },
        );

        WelcomeScreen::new("advisor-welcome", local_hour)
            .name("PBai")
            .child(
                div()
                    .text_center()
                    .text_size(text_sm)
                    .text_color(colors.fg_muted)
                    .child("현재 2-Track 포트폴리오 스냅샷과 IPS 정책이 컨텍스트로 연결되어 있습니다."),
            )
            .child(chips)
            .into_any_element()
    } else {
        let mut thread_col = div()
            .w_full()
            .max_w(px(860.0))
            .mx_auto()
            .flex()
            .flex_col()
            .gap_4();

        for (idx, (role, text)) in app.advisor_messages.iter().enumerate() {
            let is_user = role == "user";
            if is_user {
                thread_col = thread_col.child(
                    MessageBubble::new(Role::User)
                        .avatar(MessageAvatar::new(("adv-u-av", idx), Role::User, "나"))
                        .header(MessageHeader::new(("adv-u-hdr", idx), "나"))
                        .child(text.clone()),
                );
            } else {
                thread_col = thread_col.child(
                    MessageBubble::new(Role::Assistant)
                        .avatar(MessageAvatar::new(
                            ("adv-a-av", idx),
                            Role::Assistant,
                            "PBai",
                        ))
                        .header(
                            MessageHeader::new(("adv-a-hdr", idx), "PBai 어드바이저")
                                .model(advisor_profile.model_id.clone()),
                        )
                        .child(StreamingMarkdown::new(
                            ("adv-a-md", idx),
                            text.clone(),
                            false,
                        )),
                );
            }
        }

        if app.is_chatting {
            let live_body = if app.advisor_streaming.is_empty() {
                ThinkingIndicator::new("advisor-thinking")
                    .label("포트폴리오 분석 중...")
                    .into_any_element()
            } else {
                StreamingMarkdown::new(
                    "advisor-stream-md",
                    app.advisor_streaming.clone(),
                    true,
                )
                .into_any_element()
            };

            thread_col = thread_col.child(
                MessageBubble::new(Role::Assistant)
                    .avatar(MessageAvatar::new(
                        "adv-stream-av",
                        Role::Assistant,
                        "PBai",
                    ))
                    .header(
                        MessageHeader::new("adv-stream-hdr", "PBai 어드바이저")
                            .model(advisor_profile.model_id.clone()),
                    )
                    .child(live_body),
            );
        }

        div()
            .id("advisor-messages-scroll")
            .size_full()
            .overflow_y_scroll()
            .px_6()
            .py_5()
            .child(thread_col)
            .into_any_element()
    };

    // 3. Composer bar with Ely `SendButton`
    let composer = div()
        .w_full()
        .bg(colors.surface)
        .border_1()
        .border_color(colors.border)
        .rounded(radius_lg)
        .p_2()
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
            "advisor-send",
            !app.is_chatting,
            move |_, cx| {
                send_entity.update(cx, |app, cx| {
                    let q = app.advisor_input.read(cx).text().trim().to_string();
                    if !q.is_empty() {
                        app.advisor_input.update(cx, |s, cx| s.set_text("", cx));
                        app.send_advisor_question(q, cx);
                    }
                });
            },
        ));

    div()
        .size_full()
        .min_h_0()
        .overflow_hidden()
        .border_1()
        .border_color(colors.border)
        .rounded(radius_lg)
        .bg(colors.bg)
        .flex()
        .flex_col()
        .child(top_toolbar)
        .child(
            div()
                .flex_1()
                .min_h_0()
                .child(ChatContainer::new(stage).composer(composer)),
        )
}
