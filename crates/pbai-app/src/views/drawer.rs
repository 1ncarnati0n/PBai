use ely_gpui_component::{
    buttons::{Button, ButtonVariant},
    data_display::{Badge, Sparkline, Tone},
    layout::Sheet,
    primitives::{IconName, Place},
    theme::{ActiveTheme, ControlSize, TextSize},
    typography::tabular,
};
use gpui::{Context, FontWeight, IntoElement, ParentElement, Styled, div, px};
use pbai_core::{compute_technicals, Currency, FxExposure};
use rust_decimal::Decimal;

use crate::chart::convert_to_ely_candles;
use crate::format::{fmt_krw, fmt_pct, fmt_signed_pct, fmt_usd, fx_short_label};
use crate::state::PbaiApp;
use crate::views::{holding_sparkline_closes, market_pl_color, pl_pill, sub_panel};

/// Renders the right slide-over `Sheet` quick-view drawer for a selected holding.
pub fn render_holding_drawer(
    app: &PbaiApp,
    symbol: &str,
    cx: &mut Context<PbaiApp>,
) -> impl IntoElement {
    let price_text_size = cx.theme().text_size(TextSize::Xl);
    let colors = cx.theme().colors.clone();
    let entity = cx.entity();
    let e_close = entity.clone();

    let Some(analytics) = &app.analytics else {
        return Sheet::new(
            "holding-quick-drawer",
            Place::Right,
            symbol.to_string(),
            move |_, cx| {
                e_close.update(cx, |app, cx| app.close_holding_drawer(cx));
            },
        )
        .into_any_element();
    };

    let Some(h) = analytics
        .holdings
        .iter()
        .find(|item| item.symbol.eq_ignore_ascii_case(symbol))
    else {
        return Sheet::new(
            "holding-quick-drawer",
            Place::Right,
            symbol.to_string(),
            move |_, cx| {
                e_close.update(cx, |app, cx| app.close_holding_drawer(cx));
            },
        )
        .child(
            div()
                .text_sm()
                .text_color(colors.fg_muted)
                .child("보유 종목 정보를 찾을 수 없습니다."),
        )
        .into_any_element();
    };

    let fmt_price = |d: Decimal| match h.currency {
        Currency::Krw => fmt_krw(d),
        Currency::Usd => fmt_usd(d),
    };
    let pl_color = market_pl_color(h.profit_loss_krw, app.ui_prefs.market_color, &colors);
    let price_str = fmt_price(h.last_price);
    let avg_str = fmt_price(h.avg_purchase_price);

    let sym_chart = h.symbol.clone();
    let sym_ai = h.symbol.clone();
    let sym_fx = h.symbol.clone();
    let e_chart = entity.clone();
    let e_ai = entity.clone();
    let e_fx = entity;

    let toggle_label = match h.fx_exposure {
        FxExposure::KrwUnhedgedGlobal => "환헤지(H)로 분류 전환",
        FxExposure::KrwHedgedGlobal => "환노출(UH)로 분류 전환",
        FxExposure::KrwPure => "해외지수(환노출)로 전환",
        FxExposure::UsdDirect => "미국주식 ↔ 미국ETF 전환",
    };

    let mut sheet = Sheet::new(
        "holding-quick-drawer",
        Place::Right,
        format!("{} ({})", h.name, h.symbol),
        move |_, cx| {
            e_close.update(cx, |app, cx| app.close_holding_drawer(cx));
        },
    );

    // 1. Price & return summary
    sheet = sheet.child(
        div()
            .flex()
            .flex_col()
            .gap_1p5()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(Badge::new(h.track.label()).tone(Tone::Neutral))
                    .child(Badge::new(fx_short_label(h.fx_exposure)).tone(Tone::Info)),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_baseline()
                    .justify_between()
                    .gap_2()
                    .child(tabular(
                        div()
                            .text_size(price_text_size)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(colors.fg)
                            .child(price_str),
                    ))
                    .child(pl_pill(
                        format!(
                            "{} ({})",
                            fmt_krw(h.profit_loss_krw),
                            fmt_signed_pct(h.profit_loss_rate_pct)
                        ),
                        h.profit_loss_krw,
                        app.ui_prefs.market_color,
                        &colors,
                    )),
            )
            .child(tabular(
                div()
                    .text_xs()
                    .text_color(colors.fg_muted)
                    .child(format!(
                        "보유 {}주 · 평균 {} · 평가액 {}",
                        h.quantity,
                        avg_str,
                        fmt_krw(h.evaluation_krw)
                    )),
            )),
    );

    // 2. Mini 30-day trend sparkline
    if let Some(closes) = holding_sparkline_closes(app, &h.symbol) {
        let min_p = closes.iter().copied().fold(f32::INFINITY, f32::min);
        let max_p = closes.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        sheet = sheet.child(
            sub_panel(&colors)
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_between()
                        .items_center()
                        .text_xs()
                        .text_color(colors.fg_muted)
                        .child("최근 30거래일 가격 흐름")
                        .child(tabular(div().child(format!(
                            "저 {:.0} · 고 {:.0}",
                            min_p, max_p
                        )))),
                )
                .child(
                    Sparkline::new(closes)
                        .area()
                        .color(pl_color)
                        .w_full()
                        .h(px(68.0)),
                ),
        );
    } else {
        let is_loading = app.is_symbol_loading(&h.symbol);
        sheet = sheet.child(
            sub_panel(&colors).child(
                div()
                    .text_xs()
                    .text_color(colors.fg_muted)
                    .child(if is_loading {
                        "최근 주가 추이를 불러오는 중이에요..."
                    } else {
                        "차트를 열면 최근 30일 추이 그래프가 함께 캐시됩니다."
                    }),
            ),
        );
    }

    // 3. Key metrics 2x2 grid
    let tech_opt = app.candles_cache.get(&h.symbol).and_then(|raw| {
        let (_, bars) = convert_to_ely_candles(raw);
        compute_technicals(&h.symbol, &bars)
    });

    let ma20_val = tech_opt
        .as_ref()
        .and_then(|t| t.ma20)
        .map(fmt_price)
        .unwrap_or_else(|| "-".to_string());
    let rsi_val = tech_opt
        .as_ref()
        .and_then(|t| t.rsi14)
        .map(|r| {
            let tag = if r >= Decimal::from(70) {
                "과열"
            } else if r <= Decimal::from(30) {
                "침체"
            } else {
                "적정"
            };
            format!("{r:.1} ({tag})")
        })
        .unwrap_or_else(|| "-".to_string());
    let vol_val = tech_opt
        .as_ref()
        .and_then(|t| t.volatility_20d_pct)
        .map(fmt_pct)
        .unwrap_or_else(|| "-".to_string());
    let dd_val = tech_opt
        .as_ref()
        .map(|t| fmt_signed_pct(t.drawdown_from_high_pct))
        .unwrap_or_else(|| "-".to_string());

    sheet = sheet.child(
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_2()
                    .child(drawer_metric(
                        "전체 자산 내 비중",
                        format!(
                            "{} (트랙 {})",
                            fmt_pct(h.portfolio_weight_pct),
                            fmt_pct(h.track_weight_pct)
                        ),
                        &colors,
                    ))
                    .child(drawer_metric("20일 평균 가격", ma20_val, &colors)),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_2()
                    .child(drawer_metric("단기 과열도 (RSI)", rsi_val, &colors))
                    .child(drawer_metric("고점 대비 / 변동성", format!("{dd_val} · {vol_val}"), &colors)),
            ),
    );

    // 4. Direct quick actions
    sheet.child(
        div()
            .flex()
            .flex_col()
            .gap_2()
            .pt_2()
            .child(
                Button::new("drawer-open-chart", "차트 터미널에서 크게 보기")
                    .icon(IconName::ChartCandlestick)
                    .primary()
                    .size(ControlSize::Md)
                    .full_width()
                    .on_click(move |_, _, cx| {
                        e_chart.update(cx, |app, cx| {
                            app.close_holding_drawer(cx);
                            app.open_symbol_in_charts(sym_chart.clone(), cx);
                        });
                    }),
            )
            .child(
                Button::new("drawer-ask-ai", "AI 어드바이저에게 물어보기")
                    .icon(IconName::Sparkles)
                    .variant(ButtonVariant::Subtle)
                    .size(ControlSize::Md)
                    .full_width()
                    .on_click(move |_, _, cx| {
                        e_ai.update(cx, |app, cx| {
                            app.close_holding_drawer(cx);
                            app.ask_advisor_about_symbol(&sym_ai, cx);
                        });
                    }),
            )
            .child(
                Button::new("drawer-toggle-fx", toggle_label)
                    .variant(ButtonVariant::Subtle)
                    .size(ControlSize::Sm)
                    .full_width()
                    .on_click(move |_, _, cx| {
                        e_fx.update(cx, |app, cx| {
                            app.toggle_holding_fx_override(&sym_fx, cx);
                        });
                    }),
            ),
    )
    .into_any_element()
}

fn drawer_metric(
    label: &'static str,
    val: String,
    colors: &ely_gpui_component::theme::Palette,
) -> impl IntoElement {
    sub_panel(colors)
        .flex_1()
        .gap_0p5()
        .child(
            div()
                .text_xs()
                .text_color(colors.fg_muted)
                .truncate()
                .child(label),
        )
        .child(tabular(
            div()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.fg)
                .truncate()
                .child(val),
        ))
}
