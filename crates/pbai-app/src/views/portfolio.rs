use ely_gpui_component::{
    buttons::{Button, ButtonVariant, SegmentedControl},
    data_display::{Badge, Tone},
    finance::{CandlestickChart, ChartKind, Overlay, Study},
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
use crate::views::{card, market_pl_color, market_pl_tone, ratio_bar};

const CHART_KINDS: [(ChartKind, &str); 4] = [
    (ChartKind::Candles, "캔들"),
    (ChartKind::HeikinAshi, "하이킨아시"),
    (ChartKind::Line, "라인"),
    (ChartKind::Area, "영역"),
];

pub fn render_portfolio(app: &PbaiApp, cx: &mut Context<PbaiApp>) -> impl IntoElement {
    let colors = cx.theme().colors.clone();
    let mono = cx.theme().mono_family.clone();
    let entity = cx.entity();

    let Some(a) = &app.analytics else {
        return card(&colors).child(
            div()
                .text_sm()
                .text_color(colors.fg_muted)
                .child("포트폴리오 스냅샷이 없습니다. [계좌 새로고침]을 눌러주세요."),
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
            .cursor_pointer()
            .hover(|s| s.text_color(colors.fg))
            .on_click(move |_, _, cx| {
                e_sort.update(cx, |app, cx| app.toggle_portfolio_sort(key, cx));
            })
            .text_color(if active { colors.fg } else { colors.fg_muted })
            .child(format!("{label}{arrow}"));
        if let Some(w) = width {
            cell = cell.w(w);
        } else {
            cell = cell.flex_1();
        }
        if align_right {
            cell = cell.text_right();
        }
        cell
    };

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
                                .child(format!("보유 종목 상세 ({}건)", filtered.len())),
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
                                .w(px(190.0))
                                .child(Input::new(&app.portfolio_filter_input).size(ControlSize::Sm)),
                        )
                        .child(
                            SegmentedControl::new(
                                "port-fx-filter",
                                app.portfolio_fx_filter.as_str(),
                            )
                            .size(ControlSize::Sm)
                            .segment(FxFilter::All.as_str(), "전체", None)
                            .segment(FxFilter::KrwPure.as_str(), "원화", None)
                            .segment(FxFilter::KrwHedged.as_str(), "환헤지(H)", None)
                            .segment(FxFilter::KrwUnhedged.as_str(), "환노출(UH)", None)
                            .segment(FxFilter::UsdDirect.as_str(), "달러직투", None)
                            .on_change(move |val, _, cx| {
                                let next = FxFilter::from_str_lossy(val.as_ref());
                                e_fx_filter.update(cx, |app, cx| {
                                    app.portfolio_fx_filter = next;
                                    cx.notify();
                                });
                            }),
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
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.fg_muted)
                .child(sort_header(0, "코드", PortfolioSortKey::Symbol, Some(px(82.0)), false))
                .child(sort_header(1, "종목명", PortfolioSortKey::Name, None, false))
                .child(div().w(px(110.0)).child("자산군"))
                .child(div().w(px(95.0)).child("환노출"))
                .child(div().w(px(62.0)).text_right().child("수량"))
                .child(div().w(px(95.0)).text_right().child("현재가"))
                .child(sort_header(
                    2,
                    "평가금액(원)",
                    PortfolioSortKey::Evaluation,
                    Some(px(118.0)),
                    true,
                ))
                .child(sort_header(
                    3,
                    "평가손익",
                    PortfolioSortKey::ProfitLossKrw,
                    Some(px(110.0)),
                    true,
                ))
                .child(sort_header(
                    4,
                    "수익률",
                    PortfolioSortKey::ProfitLossRate,
                    Some(px(76.0)),
                    true,
                ))
                .child(sort_header(
                    5,
                    "비중",
                    PortfolioSortKey::Weight,
                    Some(px(90.0)),
                    true,
                ))
                .child(div().w(px(56.0)).text_right().child("터미널")),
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
                .text_sm()
                .child(
                    div()
                        .w(px(82.0))
                        .font_family(mono.clone())
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.fg)
                        .child(h.symbol.clone()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_color(colors.fg)
                        .child(h.name.clone()),
                )
                .child(
                    div()
                        .w(px(110.0))
                        .text_xs()
                        .text_color(colors.fg_muted)
                        .truncate()
                        .child(h.asset_class.label()),
                )
                .child(
                    div()
                        .w(px(95.0))
                        .child(Badge::new(fx_short_label(h.fx_exposure)).tone(fx_tone)),
                )
                .child(
                    div()
                        .w(px(62.0))
                        .font_family(mono.clone())
                        .text_right()
                        .text_color(colors.fg_muted)
                        .child(h.quantity.to_string()),
                )
                .child(
                    div()
                        .w(px(95.0))
                        .font_family(mono.clone())
                        .text_right()
                        .text_color(colors.fg)
                        .child(price_str),
                )
                .child(
                    div()
                        .w(px(118.0))
                        .font_family(mono.clone())
                        .text_right()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors.fg)
                        .child(fmt_krw(h.evaluation_krw)),
                )
                .child(
                    div()
                        .w(px(110.0))
                        .font_family(mono.clone())
                        .text_right()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pl_col)
                        .child(fmt_krw(h.profit_loss_krw)),
                )
                .child(
                    div()
                        .w(px(76.0))
                        .font_family(mono.clone())
                        .text_right()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pl_col)
                        .child(fmt_signed_pct(h.profit_loss_rate_pct)),
                )
                .child(
                    div()
                        .w(px(90.0))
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
                    div()
                        .w(px(56.0))
                        .flex()
                        .justify_end()
                        .child(
                            Button::new(("port-open-chart", idx), "")
                                .icon(IconName::ChartCandlestick)
                                .variant(ButtonVariant::Ghost)
                                .size(ControlSize::Sm)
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
        page = page.child(render_selected_holding_chart(app, sel, &colors, entity));
    } else {
        page = page.child(
            card(&colors).child(
                div()
                    .text_sm()
                    .text_color(colors.fg_muted)
                    .child("위 테이블에서 종목을 클릭하면 일봉 캔들 차트, 평단가 기준선, MA20/60, RSI(14), 변동성, MDD 지표를 확인할 수 있습니다."),
            ),
        );
    }

    page
}

fn render_selected_holding_chart(
    app: &PbaiApp,
    sel: &HoldingMetric,
    colors: &ely_gpui_component::theme::Palette,
    entity: gpui::Entity<PbaiApp>,
) -> impl IntoElement {
    let sym_toggle = sel.symbol.clone();
    let sym_refresh = sel.symbol.clone();
    let sym_terminal = sel.symbol.clone();
    let entity_toggle = entity.clone();
    let entity_refresh = entity.clone();
    let entity_terminal = entity.clone();
    let is_sym_loading = app.is_symbol_loading(&sel.symbol);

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

    let mut kind_buttons = div().flex().flex_row().gap_1();
    for (idx, (kind, label)) in CHART_KINDS.iter().copied().enumerate() {
        let active = app.chart_kind == kind;
        let e = entity.clone();
        kind_buttons = kind_buttons.child(
            Button::new(("chart-kind", idx), label)
                .variant(if active {
                    ButtonVariant::Primary
                } else {
                    ButtonVariant::Secondary
                })
                .size(ControlSize::Sm)
                .on_click(move |_, _, cx| {
                    e.update(cx, |app, cx| {
                        app.chart_kind = kind;
                        cx.notify();
                    });
                }),
        );
    }

    let e_ma = entity.clone();
    let e_rsi = entity.clone();
    let e_macd = entity.clone();
    let indicator_buttons = div()
        .flex()
        .flex_row()
        .gap_1()
        .child(
            Button::new("ind-ma", "MA 20/60")
                .variant(if app.chart_show_ma {
                    ButtonVariant::Primary
                } else {
                    ButtonVariant::Secondary
                })
                .size(ControlSize::Sm)
                .on_click(move |_, _, cx| {
                    e_ma.update(cx, |app, cx| {
                        app.chart_show_ma = !app.chart_show_ma;
                        cx.notify();
                    });
                }),
        )
        .child(
            Button::new("ind-rsi", "RSI(14)")
                .variant(if app.chart_show_rsi {
                    ButtonVariant::Primary
                } else {
                    ButtonVariant::Secondary
                })
                .size(ControlSize::Sm)
                .on_click(move |_, _, cx| {
                    e_rsi.update(cx, |app, cx| {
                        app.chart_show_rsi = !app.chart_show_rsi;
                        cx.notify();
                    });
                }),
        )
        .child(
            Button::new("ind-macd", "MACD")
                .variant(if app.chart_show_macd {
                    ButtonVariant::Primary
                } else {
                    ButtonVariant::Secondary
                })
                .size(ControlSize::Sm)
                .on_click(move |_, _, cx| {
                    e_macd.update(cx, |app, cx| {
                        app.chart_show_macd = !app.chart_show_macd;
                        cx.notify();
                    });
                }),
        );

    let mut panel = card(colors)
        .child(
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
                                    "평단가 {} | 트랙 내 비중 {} | 손익 {} | 분류: {}",
                                    avg_str,
                                    fmt_pct(sel.track_weight_pct),
                                    fmt_krw(sel.profit_loss_krw),
                                    sel.fx_exposure.label()
                                )),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap_2()
                        .child(
                            Button::new("open-in-chart-terminal", "차트 터미널에서 열기")
                                .variant(ButtonVariant::Primary)
                                .size(ControlSize::Sm)
                                .on_click(move |_, _, cx| {
                                    entity_terminal.update(cx, |app, cx| {
                                        app.open_symbol_in_charts(sym_terminal.clone(), cx);
                                    });
                                }),
                        )
                        .child(
                            Button::new("refresh-chart-btn", "차트 새로고침")
                                .variant(ButtonVariant::Secondary)
                                .size(ControlSize::Sm)
                                .loading(is_sym_loading)
                                .disabled(is_sym_loading)
                                .on_click(move |_, _, cx| {
                                    entity_refresh.update(cx, |app, cx| {
                                        app.fetch_candles_for_symbol(sym_refresh.clone(), true, cx);
                                    });
                                }),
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
        )
        .child(
            div()
                .flex()
                .flex_row()
                .justify_between()
                .items_center()
                .child(kind_buttons)
                .child(indicator_buttons),
        );

    if let Some(dtos) = app.candles_cache.get(&sel.symbol) {
        let (ely_candles, bars) = convert_to_ely_candles(dtos);
        if ely_candles.is_empty() {
            panel = panel.child(
                div()
                    .p_4()
                    .rounded(px(8.0))
                    .bg(colors.sunken)
                    .text_sm()
                    .text_color(colors.fg_muted)
                    .child("표시할 일봉 캔들 데이터가 없습니다."),
            );
        } else {
            if let Some(tech) = compute_technicals(&sel.symbol, &bars) {
                let fmt_price = |d: Decimal| match sel.currency {
                    Currency::Krw => fmt_krw(d),
                    Currency::Usd => fmt_usd(d),
                };
                let rsi_text = tech
                    .rsi14
                    .map(|r| format!("{r:.1}"))
                    .unwrap_or_else(|| "-".to_string());
                let rsi_color = match tech.rsi14 {
                    Some(r) if r >= Decimal::from(70) || r <= Decimal::from(30) => {
                        market_pl_color(
                            if r >= Decimal::from(70) {
                                Decimal::ONE
                            } else {
                                -Decimal::ONE
                            },
                            app.ui_prefs.market_color,
                            colors,
                        )
                    }
                    _ => colors.fg,
                };

                panel = panel.child(
                    div()
                        .flex()
                        .flex_row()
                        .gap_3()
                        .child(tech_stat("최근 종가", fmt_price(tech.last_close), colors.fg, colors))
                        .child(tech_stat(
                            "MA20",
                            tech.ma20.map(fmt_price).unwrap_or_else(|| "-".to_string()),
                            colors.chart[0],
                            colors,
                        ))
                        .child(tech_stat(
                            "MA60",
                            tech.ma60.map(fmt_price).unwrap_or_else(|| "-".to_string()),
                            colors.chart[1],
                            colors,
                        ))
                        .child(tech_stat("RSI(14)", rsi_text, rsi_color, colors))
                        .child(tech_stat(
                            "20일 연환산 변동성",
                            tech.volatility_20d_pct
                                .map(fmt_pct)
                                .unwrap_or_else(|| "-".to_string()),
                            colors.fg,
                            colors,
                        ))
                        .child(tech_stat(
                            "기간 고점 대비 낙폭",
                            fmt_signed_pct(tech.drawdown_from_high_pct),
                            colors.danger,
                            colors,
                        )),
                );
            }

            let mut chart = CandlestickChart::new(
                gpui::SharedString::from(format!("holding-chart-{}", sel.symbol)),
                ely_candles,
            )
            .kind(app.chart_kind)
            .title(format!("{} ({}) · 일봉", sel.name, sel.symbol))
            .volume()
            .w_full()
            .h(px(420.0));
            if app.ui_prefs.market_color.is_red_up() {
                chart = chart.red_up();
            }

            if let Some(avg_f64) = sel
                .avg_purchase_price
                .to_f64()
                .filter(|v| v.is_finite() && *v > 0.0)
            {
                chart = chart.alert(avg_f64, format!("평단 {}", avg_str));
            }
            if app.chart_show_ma {
                chart = chart.overlay(Overlay::Sma(20)).overlay(Overlay::Sma(60));
            }
            if app.chart_show_rsi {
                chart = chart.study(Study::Rsi);
            }
            if app.chart_show_macd {
                chart = chart.study(Study::Macd);
            }

            panel = panel.child(chart);
        }
    } else if is_sym_loading {
        panel = panel.child(
            div()
                .p_6()
                .rounded(px(8.0))
                .bg(colors.sunken)
                .text_sm()
                .text_color(colors.fg_muted)
                .child(format!("{} 일봉 캔들 데이터를 불러오는 중...", sel.symbol)),
        );
    } else {
        panel = panel.child(
            div()
                .p_4()
                .rounded(px(8.0))
                .bg(colors.sunken)
                .text_sm()
                .text_color(colors.fg_muted)
                .child("우측 [차트 새로고침]을 눌러 일봉 데이터를 조회하세요."),
        );
    }

    panel
}

fn tech_stat(
    label: &'static str,
    val: String,
    val_color: gpui::Hsla,
    colors: &ely_gpui_component::theme::Palette,
) -> impl IntoElement {
    div()
        .flex_1()
        .p_2()
        .rounded(px(6.0))
        .bg(colors.sunken)
        .flex()
        .flex_col()
        .gap_1()
        .child(div().text_xs().text_color(colors.fg_muted).child(label))
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(val_color)
                .child(val),
        )
}
