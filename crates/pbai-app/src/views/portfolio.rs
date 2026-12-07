use ely_gpui_component::{
    buttons::{Button, ButtonVariant},
    data_display::{Badge, Tone},
    theme::{ActiveTheme, ControlSize},
};
use gpui::{
    Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement,
    Styled, div, px,
};
use pbai_core::{Currency, FxExposure, HoldingMetric, Track};
use rust_decimal::Decimal;

use crate::format::{fmt_krw, fmt_pct, fmt_signed_pct, fmt_usd, fx_short_label};
use crate::state::{PbaiApp, TrackFilter};
use crate::views::card;

pub fn render_portfolio(app: &PbaiApp, cx: &mut Context<PbaiApp>) -> impl IntoElement {
    let colors = cx.theme().colors.clone();
    let entity = cx.entity();

    let Some(a) = &app.analytics else {
        return card(&colors).child(
            div()
                .text_sm()
                .text_color(colors.fg_muted)
                .child("포트폴리오 스냅샷이 없습니다. [계좌 새로고침]을 눌러주세요."),
        );
    };

    let filtered: Vec<&HoldingMetric> = a
        .holdings
        .iter()
        .filter(|h| match app.track_filter {
            TrackFilter::All => true,
            TrackFilter::TrackA => h.track == Track::KrwTrack,
            TrackFilter::TrackB => h.track == Track::UsdDirectTrack,
        })
        .collect();

    let mut table = card(&colors)
        .gap_2()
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
                        .child(format!("보유 종목 상세 ({}건)", filtered.len())),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(colors.fg_muted)
                        .child("행을 클릭하면 상세 정보 및 환노출(UH/H) 수동 분류 전환이 가능합니다."),
                ),
        )
        // Table header
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .px_3()
                .py_2()
                .rounded(px(6.0))
                .bg(colors.sunken)
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.fg_muted)
                .child(div().w(px(90.0)).child("코드"))
                .child(div().flex_1().child("종목명"))
                .child(div().w(px(120.0)).child("자산군"))
                .child(div().w(px(110.0)).child("환노출"))
                .child(div().w(px(70.0)).text_right().child("수량"))
                .child(div().w(px(105.0)).text_right().child("현재가"))
                .child(div().w(px(125.0)).text_right().child("평가금액(원)"))
                .child(div().w(px(85.0)).text_right().child("수익률"))
                .child(div().w(px(75.0)).text_right().child("비중")),
        );

    for (idx, h) in filtered.iter().enumerate() {
        let is_selected = app
            .selected_symbol
            .as_deref()
            .is_some_and(|s| s.eq_ignore_ascii_case(&h.symbol));
        let symbol_owned = h.symbol.clone();
        let entity_row = entity.clone();

        let fx_tone = match h.fx_exposure {
            FxExposure::KrwPure => Tone::Neutral,
            FxExposure::KrwHedgedGlobal => Tone::Success,
            FxExposure::KrwUnhedgedGlobal => Tone::Info,
            FxExposure::UsdDirect => Tone::Accent,
        };
        let pl_col = if h.profit_loss_krw > Decimal::ZERO {
            colors.success
        } else if h.profit_loss_krw < Decimal::ZERO {
            colors.danger
        } else {
            colors.fg
        };
        let price_str = match h.currency {
            Currency::Krw => fmt_krw(h.last_price),
            Currency::Usd => fmt_usd(h.last_price),
        };

        table = table.child(
            div()
                .id(("holding-row", idx))
                .flex()
                .flex_row()
                .items_center()
                .px_3()
                .py_2()
                .rounded(px(6.0))
                .border_1()
                .border_color(if is_selected {
                    colors.focus
                } else {
                    gpui::transparent_black()
                })
                .bg(if is_selected {
                    colors.hover
                } else {
                    colors.surface
                })
                .hover(|s| s.bg(colors.hover))
                .cursor_pointer()
                .on_click(move |_, _, cx| {
                    entity_row.update(cx, |app, cx| {
                        app.selected_symbol = Some(symbol_owned.clone());
                        cx.notify();
                    });
                })
                .text_sm()
                .child(
                    div()
                        .w(px(90.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.fg)
                        .child(h.symbol.clone()),
                )
                .child(
                    div()
                        .flex_1()
                        .text_color(colors.fg)
                        .child(h.name.clone()),
                )
                .child(
                    div()
                        .w(px(120.0))
                        .text_xs()
                        .text_color(colors.fg_muted)
                        .child(h.asset_class.label()),
                )
                .child(
                    div()
                        .w(px(110.0))
                        .child(Badge::new(fx_short_label(h.fx_exposure)).tone(fx_tone)),
                )
                .child(
                    div()
                        .w(px(70.0))
                        .text_right()
                        .text_color(colors.fg_muted)
                        .child(h.quantity.to_string()),
                )
                .child(
                    div()
                        .w(px(105.0))
                        .text_right()
                        .text_color(colors.fg)
                        .child(price_str),
                )
                .child(
                    div()
                        .w(px(125.0))
                        .text_right()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors.fg)
                        .child(fmt_krw(h.evaluation_krw)),
                )
                .child(
                    div()
                        .w(px(85.0))
                        .text_right()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pl_col)
                        .child(fmt_signed_pct(h.profit_loss_rate_pct)),
                )
                .child(
                    div()
                        .w(px(75.0))
                        .text_right()
                        .text_color(colors.fg_muted)
                        .child(fmt_pct(h.portfolio_weight_pct)),
                ),
        );
    }

    let mut page = div().flex().flex_col().gap_4().child(table);

    if let Some(sel) = app
        .selected_symbol
        .as_deref()
        .and_then(|sym| a.holdings.iter().find(|h| h.symbol.eq_ignore_ascii_case(sym)))
    {
        let sym_toggle = sel.symbol.clone();
        let entity_toggle = entity.clone();
        let toggle_label = match sel.fx_exposure {
            FxExposure::KrwUnhedgedGlobal => "환헤지(H)로 분류 전환",
            FxExposure::KrwHedgedGlobal => "환노출(UH)로 분류 전환",
            FxExposure::KrwPure => "국내상장 해외ETF(UH)로 전환",
            FxExposure::UsdDirect => "미국주식 ↔ 미국ETF 전환",
        };
        let avg_str = match sel.currency {
            Currency::Krw => fmt_krw(sel.avg_purchase_price),
            Currency::Usd => fmt_usd(sel.avg_purchase_price),
        };

        page = page.child(
            card(&colors).child(
                div()
                    .flex()
                    .flex_row()
                    .justify_between()
                    .items_center()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_base()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(colors.fg)
                                    .child(format!("{} ({}) — {}", sel.name, sel.symbol, sel.track.label())),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(colors.fg_muted)
                                    .child(format!(
                                        "평단가 {} | 트랙 내 비중 {} | 손익 {} | 현재 분류: {}",
                                        avg_str,
                                        fmt_pct(sel.track_weight_pct),
                                        fmt_krw(sel.profit_loss_krw),
                                        sel.fx_exposure.label()
                                    )),
                            ),
                    )
                    .child(
                        Button::new("toggle-fx-override", toggle_label)
                            .variant(ButtonVariant::Secondary)
                            .size(ControlSize::Sm)
                            .on_click(move |_, _, cx| {
                                entity_toggle.update(cx, |app, cx| {
                                    app.toggle_holding_fx_override(&sym_toggle, cx);
                                });
                            }),
                    ),
            ),
        );
    }

    page
}
