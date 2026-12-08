use ely_gpui_component::{
    buttons::{Button, ButtonVariant, IconButton, SegmentedControl},
    data_display::{Badge, Tone},
    forms::Input,
    primitives::IconName,
    theme::{ActiveTheme, ControlSize},
};
use gpui::{
    Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement,
    Styled, div, px,
};
use pbai_core::{compute_technicals, Currency, FxExposure, HoldingMetric, Track};
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;

use crate::chart::convert_to_ely_candles;
use crate::format::{fmt_krw, fmt_pct, fmt_signed_pct, fmt_usd, fx_short_label};
use crate::state::{FxFilter, PbaiApp, PortfolioSortKey, TrackFilter};
use crate::views::{card, market_pl_color, market_pl_tone, ratio_bar, sub_panel};

pub fn render_portfolio(app: &PbaiApp, cx: &mut Context<PbaiApp>) -> impl IntoElement {
    let colors = cx.theme().colors.clone();
    let mono = cx.theme().mono_family.clone();
    let entity = cx.entity();

    let Some(a) = &app.analytics else {
        return card(&colors).child(
            div()
                .text_sm()
                .text_color(colors.fg_muted)
                .child("포트폴리오 스냅샷이 없습니다. [새로고침]을 눌러주세요."),
        );
    };

    let query = app
        .portfolio_filter_input
        .read(cx)
        .text()
        .trim()
        .to_lowercase();

    let mut filtered: Vec<&HoldingMetric> = a
        .holdings
        .iter()
        .filter(|h| match app.track_filter {
            TrackFilter::All => true,
            TrackFilter::TrackA => h.track == Track::KrwTrack,
            TrackFilter::TrackB => h.track == Track::UsdDirectTrack,
        })
        .filter(|h| app.portfolio_fx_filter.matches(h.fx_exposure))
        .filter(|h| {
            query.is_empty()
                || h.symbol.to_lowercase().contains(&query)
                || h.name.to_lowercase().contains(&query)
        })
        .collect();

    filtered.sort_by(|x, y| {
        let ord = match app.portfolio_sort_key {
            PortfolioSortKey::Evaluation => x.evaluation_krw.cmp(&y.evaluation_krw),
            PortfolioSortKey::ProfitLossRate => x.profit_loss_rate_pct.cmp(&y.profit_loss_rate_pct),
            PortfolioSortKey::ProfitLossKrw => x.profit_loss_krw.cmp(&y.profit_loss_krw),
            PortfolioSortKey::Weight => x.portfolio_weight_pct.cmp(&y.portfolio_weight_pct),
            PortfolioSortKey::Symbol => x.symbol.cmp(&y.symbol),
            PortfolioSortKey::Name => x.name.cmp(&y.name),
        };
        if app.portfolio_sort_desc {
            ord.reverse()
        } else {
            ord
        }
    });

    let sum_eval: Decimal = filtered.iter().map(|h| h.evaluation_krw).sum();
    let sum_pl: Decimal = filtered.iter().map(|h| h.profit_loss_krw).sum();
    let e_fx_filter = entity.clone();

    let sort_header = |idx: usize,
                       label: &'static str,
                       key: PortfolioSortKey,
                       width: Option<gpui::Pixels>,
                       align_right: bool| {
        let active = app.portfolio_sort_key == key;
        let arrow = if active {
            if app.portfolio_sort_desc {
                " ▼"
            } else {
                " ▲"
            }
        } else {
            ""
        };
        let e_sort = entity.clone();
        let mut cell = div()
            .id(("port-sort-hdr", idx))
            .overflow_hidden()
            .cursor_pointer()
            .hover(|s| s.text_color(colors.fg))
            .on_click(move |_, _, cx| {
                e_sort.update(cx, |app, cx| app.toggle_portfolio_sort(key, cx));
            })
            .text_color(if active { colors.fg } else { colors.fg_muted })
            .child(format!("{label}{arrow}"));
        if let Some(w) = width {
            cell = cell.w(w).flex_none();
        } else {
            cell = cell.flex_1().min_w(px(180.0));
        }
        if align_right {
            cell = cell.text_right();
        }
        cell
    };

    // Strict 8-column budget: fixed columns total ~648px + 140px gaps/padding = ~788px,
    // guaranteeing >= 200px for 종목(코드·자산군) even at 1280x800 (988px card width).
    let mut table = card(&colors)
        .gap_2()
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
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .text_base()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(colors.fg)
                                .child(format!("보유 종목 ({}건)", filtered.len())),
                        )
                        .child(
                            Badge::new(format!(
                                "평가 {} · 손익 {}",
                                fmt_krw(sum_eval),
                                fmt_krw(sum_pl)
                            ))
                            .tone(market_pl_tone(sum_pl, app.ui_prefs.market_color)),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .w(px(180.0))
                                .child(Input::new(&app.portfolio_filter_input).size(ControlSize::Sm)),
                        )
                        .child(
                            div().flex_none().child(
                                SegmentedControl::new(
                                    "port-fx-filter",
                                    app.portfolio_fx_filter.as_str(),
                                )
                                .size(ControlSize::Sm)
                                .segment(FxFilter::All.as_str(), "전체", None)
                                .segment(FxFilter::KrwPure.as_str(), "원화", None)
                                .segment(FxFilter::KrwHedged.as_str(), "환헤지", None)
                                .segment(FxFilter::KrwUnhedged.as_str(), "환노출", None)
                                .segment(FxFilter::UsdDirect.as_str(), "달러", None)
                                .on_change(move |val, _, cx| {
                                    let next = FxFilter::from_str_lossy(val.as_ref());
                                    e_fx_filter.update(cx, |app, cx| {
                                        app.portfolio_fx_filter = next;
                                        cx.notify();
                                    });
                                }),
                            ),
                        ),
                ),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .px_3()
                .py_2()
                .rounded(px(6.0))
                .bg(colors.sunken)
                .border_1()
                .border_color(colors.border)
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.fg_muted)
                .child(sort_header(0, "종목 · 코드", PortfolioSortKey::Name, None, false))
                .child(div().w(px(86.0)).flex_none().child("환노출"))
                .child(div().w(px(60.0)).flex_none().text_right().child("수량"))
                .child(
                    div()
                        .w(px(108.0))
                        .flex_none()
                        .text_right()
                        .child("현재가 / 평단"),
                )
                .child(sort_header(
                    1,
                    "평가금액",
                    PortfolioSortKey::Evaluation,
                    Some(px(116.0)),
                    true,
                ))
                .child(sort_header(
                    2,
                    "손익 (수익률)",
                    PortfolioSortKey::ProfitLossRate,
                    Some(px(124.0)),
                    true,
                ))
                .child(sort_header(
                    3,
                    "비중",
                    PortfolioSortKey::Weight,
                    Some(px(84.0)),
                    true,
                ))
                .child(div().w(px(36.0)).flex_none().text_right().child("차트")),
        );

    if filtered.is_empty() {
        table = table.child(
            div()
                .p_4()
                .rounded(px(6.0))
                .bg(colors.sunken)
                .text_sm()
                .text_color(colors.fg_muted)
                .child("검색어 또는 필터 조건에 일치하는 보유 종목이 없습니다."),
        );
    }

    for (idx, h) in filtered.iter().enumerate() {
        let is_selected = app
            .selected_symbol
            .as_deref()
            .is_some_and(|s| s.eq_ignore_ascii_case(&h.symbol));
        let symbol_owned = h.symbol.clone();
        let symbol_open = h.symbol.clone();
        let entity_row = entity.clone();
        let entity_open = entity.clone();

        let fx_tone = match h.fx_exposure {
            FxExposure::KrwPure => Tone::Neutral,
            FxExposure::KrwHedgedGlobal => Tone::Success,
            FxExposure::KrwUnhedgedGlobal => Tone::Info,
            FxExposure::UsdDirect => Tone::Accent,
        };
        let pl_col = market_pl_color(h.profit_loss_krw, app.ui_prefs.market_color, &colors);
        let price_str = match h.currency {
            Currency::Krw => fmt_krw(h.last_price),
            Currency::Usd => fmt_usd(h.last_price),
        };
        let avg_str = match h.currency {
            Currency::Krw => fmt_krw(h.avg_purchase_price),
            Currency::Usd => fmt_usd(h.avg_purchase_price),
        };
        let weight_f32 = h.portfolio_weight_pct.to_f32().unwrap_or(0.0);

        table = table.child(
            div()
                .id(("holding-row", idx))
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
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
                    colors.info_subtle
                } else {
                    colors.surface
                })
                .hover(|s| s.bg(colors.hover))
                .cursor_pointer()
                .on_click(move |_, _, cx| {
                    entity_row.update(cx, |app, cx| {
                        app.select_holding(symbol_owned.clone(), cx);
                    });
                })
                .child(
                    div()
                        .flex_1()
                        .min_w(px(180.0))
                        .overflow_hidden()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(colors.fg)
                                .truncate()
                                .child(h.name.clone()),
                        )
                        .child(
                            div()
                                .text_xs()
                                .font_family(mono.clone())
                                .text_color(colors.fg_muted)
                                .truncate()
                                .child(format!("{} · {}", h.symbol, h.asset_class.label())),
                        ),
                )
                .child(
                    div()
                        .w(px(86.0))
                        .flex_none()
                        .overflow_hidden()
                        .child(Badge::new(fx_short_label(h.fx_exposure)).tone(fx_tone)),
                )
                .child(
                    div()
                        .w(px(60.0))
                        .flex_none()
                        .overflow_hidden()
                        .font_family(mono.clone())
                        .text_xs()
                        .text_right()
                        .text_color(colors.fg_muted)
                        .child(h.quantity.to_string()),
                )
                .child(
                    div()
                        .w(px(108.0))
                        .flex_none()
                        .overflow_hidden()
                        .flex()
                        .flex_col()
                        .items_end()
                        .child(
                            div()
                                .font_family(mono.clone())
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(colors.fg)
                                .child(price_str),
                        )
                        .child(
                            div()
                                .font_family(mono.clone())
                                .text_xs()
                                .text_color(colors.fg_subtle)
                                .child(avg_str),
                        ),
                )
                .child(
                    div()
                        .w(px(116.0))
                        .flex_none()
                        .overflow_hidden()
                        .font_family(mono.clone())
                        .text_sm()
                        .text_right()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.fg)
                        .child(fmt_krw(h.evaluation_krw)),
                )
                .child(
                    div()
                        .w(px(124.0))
                        .flex_none()
                        .overflow_hidden()
                        .flex()
                        .flex_col()
                        .items_end()
                        .child(
                            div()
                                .font_family(mono.clone())
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(pl_col)
                                .child(fmt_signed_pct(h.profit_loss_rate_pct)),
                        )
                        .child(
                            div()
                                .font_family(mono.clone())
                                .text_xs()
                                .text_color(pl_col)
                                .child(fmt_krw(h.profit_loss_krw)),
                        ),
                )
                .child(
                    div()
                        .w(px(84.0))
                        .flex_none()
                        .overflow_hidden()
                        .flex()
                        .flex_col()
                        .items_end()
                        .gap_1()
                        .child(
                            div()
                                .text_xs()
                                .font_family(mono.clone())
                                .text_color(colors.fg_muted)
                                .child(fmt_pct(h.portfolio_weight_pct)),
                        )
                        .child(ratio_bar(weight_f32, colors.chart[0], cx)),
                )
                .child(
                    div().w(px(36.0)).flex_none().flex().justify_end().child(
                        IconButton::new(("port-open-chart", idx), IconName::ChartCandlestick)
                            .variant(ButtonVariant::Ghost)
                            .size(ControlSize::Sm)
                            .tooltip("차트 터미널에서 열기")
                            .on_click(move |_, _, cx| {
                                entity_open.update(cx, |app, cx| {
                                    app.open_symbol_in_charts(symbol_open.clone(), cx);
                                });
                            }),
                    ),
                ),
        );
    }

    let mut page = div().flex().flex_col().gap_4().child(table);

    if let Some(sel) = app
        .selected_symbol
        .as_deref()
        .and_then(|sym| a.holdings.iter().find(|h| h.symbol.eq_ignore_ascii_case(sym)))
    {
        page = page.child(render_selected_holding_summary(
            app,
            sel,
            &mono,
            &colors,
            entity,
        ));
    }

    page
}

fn render_selected_holding_summary(
    app: &PbaiApp,
    sel: &HoldingMetric,
    mono: &gpui::SharedString,
    colors: &ely_gpui_component::theme::Palette,
    entity: gpui::Entity<PbaiApp>,
) -> impl IntoElement {
    let sym_toggle = sel.symbol.clone();
    let sym_terminal = sel.symbol.clone();
    let sym_ask = sel.symbol.clone();
    let entity_toggle = entity.clone();
    let entity_terminal = entity.clone();
    let entity_ask = entity;
    let is_sym_loading = app.is_symbol_loading(&sel.symbol);

    let toggle_label = match sel.fx_exposure {
        FxExposure::KrwUnhedgedGlobal => "환헤지(H)로 전환",
        FxExposure::KrwHedgedGlobal => "환노출(UH)로 전환",
        FxExposure::KrwPure => "국내상장 해외ETF(UH)로 전환",
        FxExposure::UsdDirect => "미국주식 ↔ 미국ETF 전환",
    };

    let fmt_price = |d: Decimal| match sel.currency {
        Currency::Krw => fmt_krw(d),
        Currency::Usd => fmt_usd(d),
    };

    let mut summary = card(colors).child(
        div()
            .flex()
            .flex_row()
            .flex_wrap()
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
                            .child(
                                div()
                                    .text_base()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(colors.fg)
                                    .child(format!("{} ({})", sel.name, sel.symbol)),
                            )
                            .child(Badge::new(sel.track.label()).tone(Tone::Neutral))
                            .child(Badge::new(sel.fx_exposure.label()).tone(Tone::Info)),
                    )
                    .child(
                        div()
                            .text_xs()
                            .font_family(mono.clone())
                            .text_color(colors.fg_muted)
                            .child(format!(
                                "평단 {} · 현재가 {} · 트랙 비중 {} · 전체 비중 {}",
                                fmt_price(sel.avg_purchase_price),
                                fmt_price(sel.last_price),
                                fmt_pct(sel.track_weight_pct),
                                fmt_pct(sel.portfolio_weight_pct)
                            )),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        Button::new("port-fx-override", toggle_label)
                            .variant(ButtonVariant::Secondary)
                            .size(ControlSize::Sm)
                            .on_click(move |_, _, cx| {
                                entity_toggle.update(cx, |app, cx| {
                                    app.toggle_holding_fx_override(&sym_toggle, cx);
                                });
                            }),
                    )
                    .child(
                        Button::new("port-ask-ai", "AI 질문")
                            .icon(IconName::Sparkles)
                            .variant(ButtonVariant::Secondary)
                            .size(ControlSize::Sm)
                            .on_click(move |_, _, cx| {
                                entity_ask.update(cx, |app, cx| {
                                    app.ask_advisor_about_symbol(&sym_ask, cx);
                                });
                            }),
                    )
                    .child(
                        Button::new("open-in-chart-terminal", "차트 터미널에서 크게 보기")
                            .icon(IconName::ChartCandlestick)
                            .primary()
                            .size(ControlSize::Sm)
                            .on_click(move |_, _, cx| {
                                entity_terminal.update(cx, |app, cx| {
                                    app.open_symbol_in_charts(sym_terminal.clone(), cx);
                                });
                            }),
                    ),
            ),
    );

    if let Some(dtos) = app.candles_cache.get(&sel.symbol) {
        let (_, bars) = convert_to_ely_candles(dtos);
        if let Some(tech) = compute_technicals(&sel.symbol, &bars) {
            let rsi_text = tech
                .rsi14
                .map(|r| format!("{r:.1}"))
                .unwrap_or_else(|| "-".to_string());
            let rsi_color = match tech.rsi14 {
                Some(r) if r >= Decimal::from(70) || r <= Decimal::from(30) => market_pl_color(
                    if r >= Decimal::from(70) {
                        Decimal::ONE
                    } else {
                        -Decimal::ONE
                    },
                    app.ui_prefs.market_color,
                    colors,
                ),
                _ => colors.fg,
            };
            let dd_color = market_pl_color(
                tech.drawdown_from_high_pct,
                app.ui_prefs.market_color,
                colors,
            );

            summary = summary.child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap_2()
                    .child(tech_stat(
                        "최근 종가",
                        fmt_price(tech.last_close),
                        colors.fg,
                        mono,
                        colors,
                    ))
                    .child(tech_stat(
                        "MA20",
                        tech.ma20.map(fmt_price).unwrap_or_else(|| "-".to_string()),
                        colors.chart[0],
                        mono,
                        colors,
                    ))
                    .child(tech_stat(
                        "MA60",
                        tech.ma60.map(fmt_price).unwrap_or_else(|| "-".to_string()),
                        colors.chart[1],
                        mono,
                        colors,
                    ))
                    .child(tech_stat("RSI(14)", rsi_text, rsi_color, mono, colors))
                    .child(tech_stat(
                        "20일 변동성",
                        tech.volatility_20d_pct
                            .map(fmt_pct)
                            .unwrap_or_else(|| "-".to_string()),
                        colors.fg,
                        mono,
                        colors,
                    ))
                    .child(tech_stat(
                        "고점 대비 낙폭",
                        fmt_signed_pct(tech.drawdown_from_high_pct),
                        dd_color,
                        mono,
                        colors,
                    )),
            );
        }
    } else {
        summary = summary.child(
            div()
                .text_xs()
                .text_color(colors.fg_muted)
                .child(if is_sym_loading {
                    format!("{} 일봉 및 정량 기술지표 계산 중...", sel.symbol)
                } else {
                    "상세 캔들 차트와 멀티 타임프레임 비교는 [차트 터미널에서 크게 보기]를 이용하세요."
                        .to_string()
                }),
        );
    }

    summary
}

fn tech_stat(
    label: &'static str,
    val: String,
    val_color: gpui::Hsla,
    mono: &gpui::SharedString,
    colors: &ely_gpui_component::theme::Palette,
) -> impl IntoElement {
    sub_panel(colors)
        .flex_1()
        .min_w(px(110.0))
        .p_2()
        .gap_0p5()
        .child(
            div()
                .text_xs()
                .text_color(colors.fg_muted)
                .truncate()
                .child(label),
        )
        .child(
            div()
                .text_sm()
                .font_family(mono.clone())
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(val_color)
                .truncate()
                .child(val),
        )
}
