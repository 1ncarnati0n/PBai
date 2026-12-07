use ely_gpui_component::{
    buttons::{Button, ButtonVariant},
    data_display::{Badge, Tone},
    theme::{ActiveTheme, ControlSize},
};
use gpui::{Context, FontWeight, IntoElement, ParentElement, Styled, div, px};
use pbai_core::{PortfolioAnalytics, StrategyHorizon, TrackAnalytics};
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;

use crate::format::{fmt_krw, fmt_pct, fmt_signed_pct, fmt_usd};
use crate::state::{ActivePage, PbaiApp};
use crate::views::{card, ratio_bar};

pub fn render_dashboard(app: &PbaiApp, cx: &mut Context<PbaiApp>) -> impl IntoElement {
    let colors = cx.theme().colors.clone();
    let entity = cx.entity();

    let Some(a) = &app.analytics else {
        return div()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                card(&colors)
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(colors.fg)
                            .child("아직 불러온 포트폴리오 스냅샷이 없습니다."),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(colors.fg_muted)
                            .child("우측 상단 [계좌 새로고침] 버튼을 눌러 토스증권 또는 MOCK 데이터를 조회하세요."),
                    ),
            );
    };

    let total_pl_color = pl_color(a.total_profit_loss_krw, &colors);
    let track_a_pct = a.track_a.portfolio_weight_pct.to_f32().unwrap_or(0.0);
    let track_b_pct = a.track_b.portfolio_weight_pct.to_f32().unwrap_or(0.0);
    let usd_fx_pct = a
        .currency_exposure
        .usd_fx_effective_pct
        .to_f32()
        .unwrap_or(0.0);
    let global_geo_pct = a
        .geography_exposure
        .global_underlying_pct
        .to_f32()
        .unwrap_or(0.0);

    let daily_summary = app
        .reports_by_horizon
        .get(&StrategyHorizon::Daily)
        .map(|r| format!("[{}] {}", r.period_key, r.summary))
        .unwrap_or_else(|| {
            "아직 생성된 일간 전략 리포트가 없습니다. 전략 센터에서 [Claude 분석 실행]을 눌러 오늘의 브리핑을 생성하세요.".to_string()
        });

    let mut root = div()
        .flex()
        .flex_col()
        .gap_4()
        // KPI row
        .child(
            div()
                .flex()
                .flex_row()
                .gap_3()
                .child(kpi_box(
                    "총 평가자산 (원/달러 통합)",
                    fmt_krw(a.total_krw),
                    format!("{} · 환율 {}원", fmt_usd(a.total_usd_equivalent), a.fx_usd_krw),
                    colors.fg,
                    &colors,
                ))
                .child(kpi_box(
                    "총 평가손익 / 수익률",
                    fmt_krw(a.total_profit_loss_krw),
                    fmt_signed_pct(a.total_profit_loss_rate_pct),
                    total_pl_color,
                    &colors,
                ))
                .child(kpi_box(
                    "실질 달러 환노출 비중",
                    fmt_pct(a.currency_exposure.usd_fx_effective_pct),
                    format!(
                        "원화/환헤지(H) {}",
                        fmt_pct(a.currency_exposure.krw_effective_pct)
                    ),
                    colors.chart[0],
                    &colors,
                ))
                .child(kpi_box(
                    "총 현금성 자산",
                    fmt_krw(a.total_cash_krw),
                    format!("비중 {} (최소 권고 {}%)", fmt_pct(a.total_cash_pct), app.ips.min_total_cash_pct),
                    colors.chart[1],
                    &colors,
                )),
        )
        // Two-Track Side-by-Side
        .child(
            div()
                .flex()
                .flex_row()
                .gap_4()
                .child(track_card(
                    &a.track_a,
                    track_a_pct,
                    colors.chart[1],
                    &colors,
                    cx,
                ))
                .child(track_card(
                    &a.track_b,
                    track_b_pct,
                    colors.chart[0],
                    &colors,
                    cx,
                )),
        )
        // Geography / FX exposure + Contribution Guidance
        .child(
            div()
                .flex()
                .flex_row()
                .gap_4()
                .child(
                    card(&colors)
                        .flex_1()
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
                                        .child("실질 기초자산 · 통화 노출 분해"),
                                )
                                .child(Badge::new("UH/H 반영").tone(Tone::Info)),
                        )
                        .child(exposure_row(
                            "글로벌(미국 등) 실질 기초자산 비중",
                            fmt_pct(a.geography_exposure.global_underlying_pct),
                            global_geo_pct,
                            colors.chart[0],
                            cx,
                        ))
                        .child(exposure_row(
                            "한국 실질 기초자산 비중",
                            fmt_pct(a.geography_exposure.kr_underlying_pct),
                            a.geography_exposure.kr_underlying_pct.to_f32().unwrap_or(0.0),
                            colors.chart[2],
                            cx,
                        ))
                        .child(exposure_row(
                            "실질 달러 환노출 (직접 + 국내상장 UH)",
                            fmt_pct(a.currency_exposure.usd_fx_effective_pct),
                            usd_fx_pct,
                            colors.chart[4],
                            cx,
                        )),
                )
                .child(
                    card(&colors)
                        .flex_1()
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
                                        .child("월 신규 적립금 배분 가이드"),
                                )
                                .child(
                                    Badge::new(a.contribution_guidance.fx_regime.clone())
                                        .tone(Tone::Accent),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .gap_3()
                                .child(
                                    div()
                                        .flex_1()
                                        .p_3()
                                        .rounded(px(8.0))
                                        .bg(colors.sunken)
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(colors.fg_muted)
                                                .child("Track A (원화/국내상장 ETF)"),
                                        )
                                        .child(
                                            div()
                                                .text_lg()
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(colors.fg)
                                                .child(fmt_krw(
                                                    a.contribution_guidance.suggested_track_a_krw,
                                                )),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .p_3()
                                        .rounded(px(8.0))
                                        .bg(colors.sunken)
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(colors.fg_muted)
                                                .child("Track B (달러 환전·직접투자)"),
                                        )
                                        .child(
                                            div()
                                                .text_lg()
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(colors.fg)
                                                .child(fmt_krw(
                                                    a.contribution_guidance.suggested_track_b_krw,
                                                )),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(colors.fg_muted)
                                .child(a.contribution_guidance.rationale.clone()),
                        ),
                ),
        );

    if !a.rule_warnings.is_empty() {
        let mut warn_card = card(&colors)
            .border_color(colors.warning)
            .bg(colors.warning_subtle)
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(colors.warning)
                    .child("정량 리스크 경고"),
            );
        for w in &a.rule_warnings {
            warn_card = warn_card.child(
                div()
                    .text_sm()
                    .text_color(colors.fg)
                    .child(format!("• {w}")),
            );
        }
        root = root.child(warn_card);
    }

    let entity_goto = entity.clone();
    let entity_run = entity.clone();
    root = root.child(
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
                            .child("오늘의 일간 전략 브리핑"),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap_2()
                            .child(
                                Button::new("dash-open-strategy", "전략 센터 보기")
                                    .variant(ButtonVariant::Secondary)
                                    .size(ControlSize::Sm)
                                    .on_click(move |_, _, cx| {
                                        entity_goto.update(cx, |app, cx| {
                                            app.active_page = ActivePage::Strategy;
                                            app.selected_horizon = StrategyHorizon::Daily;
                                            cx.notify();
                                        });
                                    }),
                            )
                            .child(
                                Button::new("dash-run-daily", "일간 분석 실행")
                                    .primary()
                                    .size(ControlSize::Sm)
                                    .loading(app.is_analyzing)
                                    .on_click(move |_, _, cx| {
                                        entity_run.update(cx, |app, cx| {
                                            app.active_page = ActivePage::Strategy;
                                            app.run_strategy_analysis(StrategyHorizon::Daily, cx);
                                        });
                                    }),
                            ),
                    ),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(colors.fg_muted)
                    .child(daily_summary),
            ),
    );

    root
}

fn kpi_box(
    title: &'static str,
    value: String,
    subtitle: String,
    value_color: gpui::Hsla,
    colors: &ely_gpui_component::theme::Palette,
) -> impl IntoElement {
    card(colors)
        .flex_1()
        .gap_1()
        .child(div().text_xs().text_color(colors.fg_muted).child(title))
        .child(
            div()
                .text_xl()
                .font_weight(FontWeight::BOLD)
                .text_color(value_color)
                .child(value),
        )
        .child(div().text_xs().text_color(colors.fg_subtle).child(subtitle))
}

fn track_card(
    t: &TrackAnalytics,
    weight_f32: f32,
    bar_color: gpui::Hsla,
    colors: &ely_gpui_component::theme::Palette,
    cx: &gpui::App,
) -> impl IntoElement {
    let drift_tone = if t.drift_pct.abs() >= Decimal::from(5) {
        Tone::Warning
    } else {
        Tone::Success
    };
    let subtitle = match t.total_usd {
        Some(usd) => format!("{} ({})", fmt_krw(t.total_krw), fmt_usd(usd)),
        None => fmt_krw(t.total_krw),
    };

    let mut box_el = card(colors)
        .flex_1()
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
                        .child(t.track.label()),
                )
                .child(
                    Badge::new(format!(
                        "괴리 {}p",
                        fmt_signed_pct(t.drift_pct)
                    ))
                    .tone(drift_tone),
                ),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .justify_between()
                .items_baseline()
                .child(
                    div()
                        .text_xl()
                        .font_weight(FontWeight::BOLD)
                        .text_color(colors.fg)
                        .child(subtitle),
                )
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pl_color(t.profit_loss_krw, colors))
                        .child(format!(
                            "{} ({})",
                            fmt_krw(t.profit_loss_krw),
                            fmt_signed_pct(t.profit_loss_rate_pct)
                        )),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_between()
                        .text_xs()
                        .text_color(colors.fg_muted)
                        .child(format!("현재 비중 {}", fmt_pct(t.portfolio_weight_pct)))
                        .child(format!("IPS 목표 {}", fmt_pct(t.target_weight_pct))),
                )
                .child(ratio_bar(weight_f32, bar_color, cx)),
        );

    for ac in &t.asset_classes {
        box_el = box_el.child(
            div()
                .flex()
                .flex_row()
                .justify_between()
                .text_xs()
                .px_2()
                .py_1()
                .rounded(px(6.0))
                .bg(colors.sunken)
                .child(div().text_color(colors.fg).child(ac.asset_class.label()))
                .child(div().text_color(colors.fg_muted).child(format!(
                    "{} · 트랙 내 {} (목표 {})",
                    fmt_krw(ac.value_krw),
                    fmt_pct(ac.track_weight_pct),
                    fmt_pct(ac.target_track_weight_pct)
                ))),
        );
    }

    box_el
}

fn exposure_row(
    label: &'static str,
    pct_text: String,
    pct_f32: f32,
    bar_color: gpui::Hsla,
    cx: &gpui::App,
) -> impl IntoElement {
    let colors = &cx.theme().colors;
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(
            div()
                .flex()
                .flex_row()
                .justify_between()
                .text_xs()
                .child(div().text_color(colors.fg).child(label))
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.fg)
                        .child(pct_text),
                ),
        )
        .child(ratio_bar(pct_f32, bar_color, cx))
}

fn pl_color(val: Decimal, colors: &ely_gpui_component::theme::Palette) -> gpui::Hsla {
    if val > Decimal::ZERO {
        colors.success
    } else if val < Decimal::ZERO {
        colors.danger
    } else {
        colors.fg
    }
}

#[allow(dead_code)]
fn _use(_: &PortfolioAnalytics) {}
