use ely_gpui_component::{
    buttons::{Button, ButtonVariant},
    data_display::{Badge, Tone},
    forms::Input,
    theme::{ActiveTheme, ControlSize},
};
use gpui::{Context, FontWeight, IntoElement, ParentElement, Styled, div, px};

use crate::format::fmt_krw;
use crate::state::PbaiApp;
use crate::views::card;

pub fn render_settings(app: &PbaiApp, cx: &mut Context<PbaiApp>) -> impl IntoElement {
    let colors = cx.theme().colors.clone();
    let entity = cx.entity();

    let e_reload = entity.clone();
    let e_test_toss = entity.clone();
    let e_apply_key = entity.clone();
    let e_a_minus = entity.clone();
    let e_a_plus = entity.clone();
    let e_contrib_minus = entity.clone();
    let e_contrib_plus = entity.clone();
    let e_fx_low_minus = entity.clone();
    let e_fx_low_plus = entity.clone();
    let e_fx_high_minus = entity.clone();
    let e_fx_high_plus = entity.clone();
    let e_save_ips = entity.clone();

    div()
        .flex()
        .flex_col()
        .gap_4()
        // API & .env status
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
                                .child("API 키 & 환경설정 (.env 기반 + 세션 오버라이드)"),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .gap_2()
                                .child(
                                    Button::new("settings-reload-env", ".env 리로드")
                                        .variant(ButtonVariant::Secondary)
                                        .size(ControlSize::Sm)
                                        .on_click(move |_, _, cx| {
                                            e_reload.update(cx, |app, cx| app.reload_env(cx));
                                        }),
                                )
                                .child(
                                    Button::new("settings-test-toss", "토스 연결 테스트")
                                        .variant(ButtonVariant::Secondary)
                                        .size(ControlSize::Sm)
                                        .on_click(move |_, _, cx| {
                                            e_test_toss
                                                .update(cx, |app, cx| app.test_toss_connection(cx));
                                        }),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap_3()
                        .child(status_pill(
                            "토스증권 Open API",
                            app.config.toss.is_configured(),
                            &colors,
                        ))
                        .child(status_pill(
                            "Claude API 키",
                            app.config.claude.is_configured(),
                            &colors,
                        ))
                        .child(
                            div()
                                .flex_1()
                                .p_3()
                                .rounded(px(8.0))
                                .bg(colors.sunken)
                                .child(div().text_xs().text_color(colors.fg_muted).child("SQLite DB"))
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(colors.fg)
                                        .child(app.config.storage.db_path.display().to_string()),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(
                            div()
                                .text_xs()
                                .text_color(colors.fg_muted)
                                .child("매일 Claude API 키를 직접 입력/교체하려면 아래에 붙여넣고 [세션 키 적용]을 누르세요 (메모리에만 보관)."),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .gap_2()
                                .items_center()
                                .child(
                                    div()
                                        .flex_1()
                                        .child(Input::new(&app.claude_key_input).size(ControlSize::Md).clearable()),
                                )
                                .child(
                                    Button::new("apply-claude-key", "세션 키 적용")
                                        .primary()
                                        .size(ControlSize::Md)
                                        .on_click(move |_, _, cx| {
                                            e_apply_key.update(cx, |app, cx| {
                                                app.apply_session_claude_key(cx);
                                            });
                                        }),
                                ),
                        ),
                ),
        )
        // IPS settings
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
                                .child("투자정책서 (IPS) — 2-Track 목표 비중 및 환율 기준"),
                        )
                        .child(
                            Button::new("save-ips-btn", "IPS 저장")
                                .primary()
                                .size(ControlSize::Sm)
                                .on_click(move |_, _, cx| {
                                    e_save_ips.update(cx, |app, cx| app.save_ips(cx));
                                }),
                        ),
                )
                .child(stepper_row(
                    "Track A / Track B 목표 비중",
                    format!(
                        "Track A {}% / Track B {}%",
                        app.ips.target_track_a_pct, app.ips.target_track_b_pct
                    ),
                    "a-minus",
                    "-5%p",
                    move |_, _, cx| {
                        e_a_minus.update(cx, |app, cx| app.adjust_track_target(-5, cx));
                    },
                    "a-plus",
                    "+5%p",
                    move |_, _, cx| {
                        e_a_plus.update(cx, |app, cx| app.adjust_track_target(5, cx));
                    },
                    &colors,
                ))
                .child(stepper_row(
                    "월 정기 적립금",
                    fmt_krw(app.ips.monthly_contribution_krw),
                    "contrib-minus",
                    "-10만원",
                    move |_, _, cx| {
                        e_contrib_minus
                            .update(cx, |app, cx| app.adjust_monthly_contribution(-100_000, cx));
                    },
                    "contrib-plus",
                    "+10만원",
                    move |_, _, cx| {
                        e_contrib_plus
                            .update(cx, |app, cx| app.adjust_monthly_contribution(100_000, cx));
                    },
                    &colors,
                ))
                .child(stepper_row(
                    "저환율 기준선 (달러 매집 우대)",
                    format!("{}원 이하", app.ips.fx_low_threshold_krw),
                    "fx-low-minus",
                    "-10원",
                    move |_, _, cx| {
                        e_fx_low_minus.update(cx, |app, cx| app.adjust_fx_threshold(false, -10, cx));
                    },
                    "fx-low-plus",
                    "+10원",
                    move |_, _, cx| {
                        e_fx_low_plus.update(cx, |app, cx| app.adjust_fx_threshold(false, 10, cx));
                    },
                    &colors,
                ))
                .child(stepper_row(
                    "고환율 기준선 (Track A 원화 우대)",
                    format!("{}원 이상", app.ips.fx_high_threshold_krw),
                    "fx-high-minus",
                    "-10원",
                    move |_, _, cx| {
                        e_fx_high_minus.update(cx, |app, cx| app.adjust_fx_threshold(true, -10, cx));
                    },
                    "fx-high-plus",
                    "+10원",
                    move |_, _, cx| {
                        e_fx_high_plus.update(cx, |app, cx| app.adjust_fx_threshold(true, 10, cx));
                    },
                    &colors,
                ))
                .child(
                    div()
                        .text_xs()
                        .text_color(colors.fg_muted)
                        .child(format!(
                            "단일 종목 최대 비중 한도: {}% | 총 현금 최소 비중: {}% | 일간 모델: {} | 전략 모델: {}",
                            app.ips.max_single_holding_pct,
                            app.ips.min_total_cash_pct,
                            app.config.claude.model_daily,
                            app.config.claude.model_strategic
                        )),
                ),
        )
}

fn status_pill(
    title: &'static str,
    ok: bool,
    colors: &ely_gpui_component::theme::Palette,
) -> impl IntoElement {
    div()
        .flex_1()
        .p_3()
        .rounded(px(8.0))
        .bg(colors.sunken)
        .flex()
        .flex_row()
        .justify_between()
        .items_center()
        .child(div().text_xs().text_color(colors.fg_muted).child(title))
        .child(
            Badge::new(if ok { "설정됨" } else { "미설정" })
                .tone(if ok { Tone::Success } else { Tone::Warning })
                .dot(),
        )
}

#[allow(clippy::too_many_arguments)]
fn stepper_row(
    label: &'static str,
    value: String,
    id_minus: &'static str,
    minus_label: &'static str,
    on_minus: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
    id_plus: &'static str,
    plus_label: &'static str,
    on_plus: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
    colors: &ely_gpui_component::theme::Palette,
) -> impl IntoElement {
    div()
        .flex()
        .flex_row()
        .justify_between()
        .items_center()
        .p_3()
        .rounded(px(8.0))
        .bg(colors.sunken)
        .child(
            div()
                .flex()
                .flex_col()
                .child(div().text_xs().text_color(colors.fg_muted).child(label))
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.fg)
                        .child(value),
                ),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .gap_2()
                .child(
                    Button::new(id_minus, minus_label)
                        .variant(ButtonVariant::Secondary)
                        .size(ControlSize::Sm)
                        .on_click(on_minus),
                )
                .child(
                    Button::new(id_plus, plus_label)
                        .variant(ButtonVariant::Secondary)
                        .size(ControlSize::Sm)
                        .on_click(on_plus),
                ),
        )
}
