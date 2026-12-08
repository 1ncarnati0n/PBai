use ely_gpui_component::{
    buttons::{Button, ButtonVariant, IconButton, SegmentedControl},
    data_display::{Badge, Tone},
    finance::{Arrangement, CandlestickChart, ChartKind, Overlay, Study},
    forms::{Choice, Input, Select},
    layout::SplitPane,
    primitives::IconName,
    theme::{ActiveTheme, ControlSize, Palette},
};
use gpui::{
    Axis, Context, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};
use pbai_core::{compute_technicals, Currency, FxExposure, HoldingMetric, Track};
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;

use crate::chart::convert_to_ely_candles;
use crate::format::{fmt_krw, fmt_pct, fmt_signed_pct, fmt_usd, fx_short_label};
use crate::state::{ChartRange, InspectorTab, PbaiApp, TrackFilter};
use crate::views::{card, market_pl_color, market_pl_tone, sub_panel};

const COMPACT_CHART_KINDS: [(ChartKind, &str, &str); 5] = [
    (ChartKind::Candles, "candles", "캔들"),
    (ChartKind::Bars, "bars", "바"),
    (ChartKind::HeikinAshi, "heikin", "하이킨"),
    (ChartKind::Line, "line", "라인"),
    (ChartKind::Area, "area", "영역"),
];

pub fn render_charts(app: &PbaiApp, cx: &mut Context<PbaiApp>) -> impl IntoElement {
    let colors = cx.theme().colors.clone();
    let mono = cx.theme().mono_family.clone();
    let entity = cx.entity();

    let Some(analytics) = &app.analytics else {
        return card(&colors)
            .child(
                div()
                    .text_base()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(colors.fg)
                    .child("차트 터미널을 열기 위한 포트폴리오 스냅샷이 아직 없습니다."),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(colors.fg_muted)
                    .child("우측 상단 [새로고침]을 눌러 보유 종목과 일봉 데이터를 조회하세요."),
            )
            .into_any_element();
    };

    let filter_query = app
        .watchlist_filter_input
        .read(cx)
        .text()
        .trim()
        .to_lowercase();

    let filtered_holdings: Vec<&HoldingMetric> = analytics
        .holdings
        .iter()
        .filter(|h| match app.track_filter {
            TrackFilter::All => true,
            TrackFilter::TrackA => h.track == Track::KrwTrack,
            TrackFilter::TrackB => h.track == Track::UsdDirectTrack,
        })
        .filter(|h| {
            filter_query.is_empty()
                || h.symbol.to_lowercase().contains(&filter_query)
                || h.name.to_lowercase().contains(&filter_query)
        })
        .collect();

    let track_a_items: Vec<&HoldingMetric> = filtered_holdings
        .iter()
        .copied()
        .filter(|h| h.track == Track::KrwTrack)
        .collect();
    let track_b_items: Vec<&HoldingMetric> = filtered_holdings
        .iter()
        .copied()
        .filter(|h| h.track == Track::UsdDirectTrack)
        .collect();

    let active_slot = app.active_chart_slot.min(3);
    let active_symbol = app.chart_slots[active_slot]
        .clone()
        .or_else(|| app.selected_symbol.clone())
        .or_else(|| analytics.holdings.first().map(|h| h.symbol.clone()));

    let watchlist_pane = render_watchlist_pane(
        app,
        &track_a_items,
        &track_b_items,
        filtered_holdings.len(),
        active_symbol.as_deref(),
        &mono,
        &colors,
        entity.clone(),
    );

    let chart_stage = render_chart_stage(app, analytics, &colors, entity.clone());

    let right_pane = if app.inspector_collapsed {
        let collapsed_bar = render_collapsed_inspector_bar(
            app,
            analytics,
            active_symbol.as_deref(),
            &mono,
            &colors,
            entity,
        );
        div()
            .size_full()
            .min_h_0()
            .overflow_hidden()
            .flex()
            .flex_col()
            .gap_2()
            .child(div().flex_1().min_h_0().w_full().child(chart_stage))
            .child(collapsed_bar)
            .into_any_element()
    } else {
        let inspector = render_inspector(
            app,
            analytics,
            active_symbol.as_deref(),
            &mono,
            &colors,
            entity,
        );
        div()
            .size_full()
            .min_h_0()
            .overflow_hidden()
            .child(
                SplitPane::new("charts-right-split", Axis::Vertical, px(150.0))
                    .edges()
                    .sizes(&[0.72, 0.28])
                    .pane(chart_stage)
                    .pane(inspector),
            )
            .into_any_element()
    };

    div()
        .size_full()
        .min_h_0()
        .overflow_hidden()
        .flex()
        .flex_col()
        .child(
            SplitPane::new("charts-main-split", Axis::Horizontal, px(220.0))
                .edges()
                .sizes(&[0.23, 0.77])
                .pane(watchlist_pane)
                .pane(right_pane),
        )
        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn render_watchlist_pane(
    app: &PbaiApp,
    track_a: &[&HoldingMetric],
    track_b: &[&HoldingMetric],
    total_count: usize,
    active_symbol: Option<&str>,
    mono: &gpui::SharedString,
    colors: &Palette,
    entity: Entity<PbaiApp>,
) -> impl IntoElement {
    let mut scroll = div()
        .id("watchlist-scroll")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap_1()
        .pr_1();

    let mut row_idx = 0usize;
    if !track_a.is_empty() {
        scroll = scroll.child(watchlist_section_header(
            format!("Track A · 원화 ({})", track_a.len()),
            colors,
        ));
        for h in track_a {
            scroll = scroll.child(render_watchlist_row(
                row_idx,
                h,
                active_symbol.is_some_and(|s| s.eq_ignore_ascii_case(&h.symbol)),
                app.ui_prefs.market_color,
                mono,
                colors,
                entity.clone(),
            ));
            row_idx += 1;
        }
    }

    if !track_b.is_empty() {
        scroll = scroll.child(watchlist_section_header(
            format!("Track B · 달러 ({})", track_b.len()),
            colors,
        ));
        for h in track_b {
            scroll = scroll.child(render_watchlist_row(
                row_idx,
                h,
                active_symbol.is_some_and(|s| s.eq_ignore_ascii_case(&h.symbol)),
                app.ui_prefs.market_color,
                mono,
                colors,
                entity.clone(),
            ));
            row_idx += 1;
        }
    }

    if row_idx == 0 {
        scroll = scroll.child(
            div()
                .p_4()
                .text_xs()
                .text_color(colors.fg_muted)
                .child("검색 조건에 일치하는 종목이 없습니다."),
        );
    }

    let mut container = div()
        .size_full()
        .min_h_0()
        .overflow_hidden()
        .bg(colors.surface)
        .border_1()
        .border_color(colors.border)
        .rounded(px(10.0))
        .p_3()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            div()
                .flex()
                .flex_row()
                .justify_between()
                .items_center()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.fg)
                        .child("워치리스트"),
                )
                .child(Badge::new(format!("{total_count}")).tone(Tone::Neutral)),
        )
        .child(Input::new(&app.watchlist_filter_input).size(ControlSize::Sm));

    if app.chart_arrangement != Arrangement::One {
        container = container.child(
            div()
                .text_xs()
                .text_color(colors.fg_subtle)
                .child(format!("활성 슬롯 #{}에 반영", app.active_chart_slot + 1)),
        );
    }

    container.child(scroll)
}

fn watchlist_section_header(title: String, colors: &Palette) -> impl IntoElement {
    div()
        .px_2()
        .py_1()
        .mt_1()
        .rounded(px(4.0))
        .bg(colors.sunken)
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(colors.fg_muted)
        .child(title)
}

fn render_watchlist_row(
    idx: usize,
    h: &HoldingMetric,
    is_active: bool,
    market_mode: pbai_core::MarketColorMode,
    mono: &gpui::SharedString,
    colors: &Palette,
    entity: Entity<PbaiApp>,
) -> impl IntoElement {
    let symbol = h.symbol.clone();
    let pl_color = market_pl_color(h.profit_loss_rate_pct, market_mode, colors);
    let price_str = match h.currency {
        Currency::Krw => fmt_krw(h.last_price),
        Currency::Usd => fmt_usd(h.last_price),
    };

    div()
        .id(("wl-row", idx))
        .flex()
        .flex_row()
        .justify_between()
        .items_center()
        .gap_2()
        .px_2()
        .py_1p5()
        .rounded(px(6.0))
        .border_1()
        .border_color(if is_active {
            colors.focus
        } else {
            gpui::transparent_black()
        })
        .bg(if is_active {
            colors.info_subtle
        } else {
            colors.surface
        })
        .hover(|s| s.bg(colors.hover))
        .cursor_pointer()
        .on_click(move |_, _, cx| {
            entity.update(cx, |app, cx| {
                app.assign_symbol_to_active_slot(symbol.clone(), cx);
            });
        })
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.fg)
                        .truncate()
                        .child(h.name.clone()),
                )
                .child(
                    div()
                        .text_xs()
                        .font_family(mono.clone())
                        .text_color(colors.fg_subtle)
                        .truncate()
                        .child(format!("{} · {}", h.symbol, fmt_pct(h.portfolio_weight_pct))),
                ),
        )
        .child(
            div()
                .flex_none()
                .flex()
                .flex_col()
                .items_end()
                .child(
                    div()
                        .text_xs()
                        .font_family(mono.clone())
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors.fg)
                        .child(price_str),
                )
                .child(
                    div()
                        .text_xs()
                        .font_family(mono.clone())
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pl_color)
                        .child(fmt_signed_pct(h.profit_loss_rate_pct)),
                ),
        )
}

fn render_chart_stage(
    app: &PbaiApp,
    analytics: &pbai_core::PortfolioAnalytics,
    colors: &Palette,
    entity: Entity<PbaiApp>,
) -> impl IntoElement {
    let e_kind = entity.clone();
    let e_range = entity.clone();
    let e_ma = entity.clone();
    let e_bb = entity.clone();
    let e_vol = entity.clone();
    let e_rsi = entity.clone();
    let e_macd = entity.clone();
    let e_refresh = entity.clone();
    let e_collapse = entity.clone();

    let kind_choices = COMPACT_CHART_KINDS
        .iter()
        .map(|(_, key, label)| Choice::new(*key, *label));
    let selected_kind_key = COMPACT_CHART_KINDS
        .iter()
        .find(|(k, ..)| *k == app.chart_kind)
        .map(|(_, key, _)| *key)
        .unwrap_or("candles");

    let active_sym = app.chart_slots[app.active_chart_slot.min(3)]
        .clone()
        .or_else(|| app.selected_symbol.clone());

    let refresh_btn = if let Some(sym) = active_sym.clone() {
        let is_loading = app.is_symbol_loading(&sym);
        IconButton::new("terminal-refresh-candles", IconName::RefreshCw)
            .variant(ButtonVariant::Ghost)
            .size(ControlSize::Sm)
            .tooltip(if is_loading {
                "일봉 불러오는 중..."
            } else {
                "일봉 데이터 재조회"
            })
            .disabled(is_loading)
            .on_click(move |_, _, cx| {
                e_refresh.update(cx, |app, cx| {
                    app.fetch_candles_for_symbol(sym.clone(), true, cx);
                });
            })
            .into_any_element()
    } else {
        div().into_any_element()
    };

    let mut arr_strip = div().flex_none().flex().flex_row().items_center().gap_0p5();
    for (idx, (arr, icon, tip)) in [
        (Arrangement::One, IconName::Square, "1분할"),
        (Arrangement::Across, IconName::Columns2, "2분할 좌우"),
        (Arrangement::Down, IconName::Rows2, "2분할 상하"),
        (Arrangement::Four, IconName::LayoutGrid, "4분할"),
    ]
    .iter()
    .copied()
    .enumerate()
    {
        let e_arr = entity.clone();
        let active = app.chart_arrangement == arr;
        arr_strip = arr_strip.child(
            IconButton::new(("arr-btn", idx), icon)
                .variant(if active {
                    ButtonVariant::Primary
                } else {
                    ButtonVariant::Ghost
                })
                .size(ControlSize::Sm)
                .tooltip(tip)
                .on_click(move |_, _, cx| {
                    e_arr.update(cx, |app, cx| {
                        app.set_chart_arrangement(arr, cx);
                    });
                }),
        );
    }

    let sep = || div().flex_none().w_px().h(px(16.0)).bg(colors.border);

    let toolbar = div()
        .h(px(36.0))
        .flex_none()
        .flex()
        .flex_row()
        .justify_between()
        .items_center()
        .gap_2()
        .pb_2()
        .border_b_1()
        .border_color(colors.border)
        .overflow_hidden()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_row()
                .items_center()
                .gap_1p5()
                .child(
                    div().w(px(92.0)).flex_none().child(
                        Select::new("terminal-chart-kind", kind_choices)
                            .selected(selected_kind_key)
                            .size(ControlSize::Sm)
                            .on_change(move |key, _, cx| {
                                if let Some((kind, ..)) = COMPACT_CHART_KINDS
                                    .iter()
                                    .find(|(_, k, _)| *k == key.as_ref())
                                {
                                    let k = *kind;
                                    e_kind.update(cx, |app, cx| {
                                        app.chart_kind = k;
                                        cx.notify();
                                    });
                                }
                            }),
                    ),
                )
                .child(
                    div().flex_none().child(
                        SegmentedControl::new("terminal-chart-range", app.chart_range.as_str())
                            .size(ControlSize::Sm)
                            .segment(ChartRange::M1.as_str(), "1M", None)
                            .segment(ChartRange::M3.as_str(), "3M", None)
                            .segment(ChartRange::M6.as_str(), "6M", None)
                            .segment(ChartRange::All.as_str(), "전체", None)
                            .on_change(move |val, _, cx| {
                                let next = ChartRange::from_str_lossy(val.as_ref());
                                e_range.update(cx, |app, cx| {
                                    app.chart_range = next;
                                    cx.notify();
                                });
                            }),
                    ),
                )
                .child(sep())
                .child(
                    div()
                        .flex_none()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_1()
                        .child(toggle_chip("term-ma", "MA", app.chart_show_ma, move |_, cx| {
                            e_ma.update(cx, |app, cx| {
                                app.chart_show_ma = !app.chart_show_ma;
                                cx.notify();
                            });
                        }))
                        .child(toggle_chip("term-bb", "BB", app.chart_show_bb, move |_, cx| {
                            e_bb.update(cx, |app, cx| {
                                app.chart_show_bb = !app.chart_show_bb;
                                cx.notify();
                            });
                        }))
                        .child(toggle_chip(
                            "term-vol",
                            "거래량",
                            app.chart_show_volume,
                            move |_, cx| {
                                e_vol.update(cx, |app, cx| {
                                    app.chart_show_volume = !app.chart_show_volume;
                                    cx.notify();
                                });
                            },
                        ))
                        .child(toggle_chip("term-rsi", "RSI", app.chart_show_rsi, move |_, cx| {
                            e_rsi.update(cx, |app, cx| {
                                app.chart_show_rsi = !app.chart_show_rsi;
                                cx.notify();
                            });
                        }))
                        .child(toggle_chip(
                            "term-macd",
                            "MACD",
                            app.chart_show_macd,
                            move |_, cx| {
                                e_macd.update(cx, |app, cx| {
                                    app.chart_show_macd = !app.chart_show_macd;
                                    cx.notify();
                                });
                            },
                        )),
                ),
        )
        .child(
            div()
                .flex_none()
                .flex()
                .flex_row()
                .items_center()
                .gap_1()
                .child(arr_strip)
                .child(sep())
                .child(refresh_btn)
                .child(
                    IconButton::new(
                        "toggle-inspector-collapse",
                        if app.inspector_collapsed {
                            IconName::ChevronUp
                        } else {
                            IconName::ChevronDown
                        },
                    )
                    .variant(ButtonVariant::Ghost)
                    .size(ControlSize::Sm)
                    .tooltip(if app.inspector_collapsed {
                        "하단 기술지표 패널 펼치기"
                    } else {
                        "하단 기술지표 패널 접기 (차트 최대화)"
                    })
                    .on_click(move |_, _, cx| {
                        e_collapse.update(cx, |app, cx| app.toggle_inspector_collapsed(cx));
                    }),
                ),
        );

    let cell = |slot_i: usize| {
        let sym = app.chart_slots[slot_i].as_deref();
        render_chart_slot_box(app, analytics, sym, slot_i, colors, entity.clone())
    };

    let chart_body = match app.chart_arrangement {
        Arrangement::One => div()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(render_single_chart_cell(
                app,
                analytics,
                active_sym.as_deref(),
                0,
                colors,
                entity,
            ))
            .into_any_element(),
        Arrangement::Across => div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_row()
            .gap_2()
            .child(cell(0))
            .child(cell(1))
            .into_any_element(),
        Arrangement::Down => div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .gap_2()
            .child(cell(0))
            .child(cell(1))
            .into_any_element(),
        Arrangement::Four => div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .flex_row()
                    .gap_2()
                    .child(cell(0))
                    .child(cell(1)),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .flex_row()
                    .gap_2()
                    .child(cell(2))
                    .child(cell(3)),
            )
            .into_any_element(),
    };

    div()
        .size_full()
        .min_h_0()
        .overflow_hidden()
        .bg(colors.surface)
        .border_1()
        .border_color(colors.border)
        .rounded(px(10.0))
        .p_3()
        .flex()
        .flex_col()
        .gap_2()
        .child(toolbar)
        .child(chart_body)
}

fn render_chart_slot_box(
    app: &PbaiApp,
    analytics: &pbai_core::PortfolioAnalytics,
    sym: Option<&str>,
    slot_i: usize,
    colors: &Palette,
    entity: Entity<PbaiApp>,
) -> impl IntoElement {
    let is_active = app.active_chart_slot == slot_i;
    let e_slot = entity.clone();
    div()
        .id(("multi-slot-box", slot_i))
        .flex_1()
        .min_w_0()
        .min_h_0()
        .h_full()
        .rounded(px(8.0))
        .border_1()
        .border_color(if is_active {
            colors.focus
        } else {
            colors.border
        })
        .p_1()
        .overflow_hidden()
        .on_click(move |_, _, cx| {
            e_slot.update(cx, |app, cx| {
                app.active_chart_slot = slot_i;
                if let Some(s) = app.chart_slots[slot_i].clone() {
                    app.selected_symbol = Some(s);
                }
                cx.notify();
            });
        })
        .child(render_single_chart_cell(
            app, analytics, sym, slot_i, colors, entity,
        ))
}

fn render_single_chart_cell(
    app: &PbaiApp,
    analytics: &pbai_core::PortfolioAnalytics,
    symbol_opt: Option<&str>,
    slot_idx: usize,
    colors: &Palette,
    entity: Entity<PbaiApp>,
) -> impl IntoElement {
    let Some(symbol) = symbol_opt else {
        return div()
            .size_full()
            .min_h_0()
            .rounded(px(8.0))
            .bg(colors.sunken)
            .flex()
            .items_center()
            .justify_center()
            .text_xs()
            .text_color(colors.fg_muted)
            .child("좌측 워치리스트에서 종목을 선택하세요.")
            .into_any_element();
    };

    let holding = analytics
        .holdings
        .iter()
        .find(|h| h.symbol.eq_ignore_ascii_case(symbol));

    if let Some(dtos) = app.candles_cache.get(symbol) {
        let (mut candles, _) = convert_to_ely_candles(dtos);
        if let Some(limit) = app.chart_range.bars_limit() {
            if candles.len() > limit.max(2) {
                let start = candles.len() - limit;
                candles = candles.split_off(start);
            }
        }
        if candles.is_empty() {
            return div()
                .size_full()
                .min_h_0()
                .rounded(px(8.0))
                .bg(colors.sunken)
                .flex()
                .items_center()
                .justify_center()
                .text_xs()
                .text_color(colors.fg_muted)
                .child(format!("{symbol}: 표시할 캔들이 없습니다."))
                .into_any_element();
        }

        let display_name = holding.map(|h| h.name.as_str()).unwrap_or(symbol);
        let mut chart = CandlestickChart::new(
            gpui::SharedString::from(format!(
                "term-chart-{}-{}-{}",
                slot_idx,
                symbol,
                app.chart_range.as_str()
            )),
            candles,
        )
        .kind(app.chart_kind)
        .title(format!(
            "{} ({}) · 일봉 {}",
            display_name,
            symbol,
            app.chart_range.as_str()
        ))
        .sync(&app.chart_sync)
        .size_full();

        if app.ui_prefs.market_color.is_red_up() {
            chart = chart.red_up();
        }
        if app.chart_show_volume {
            chart = chart.volume();
        }
        if app.chart_show_ma {
            chart = chart.overlay(Overlay::Sma(20)).overlay(Overlay::Sma(60));
        }
        if app.chart_show_bb {
            chart = chart.overlay(Overlay::Bollinger(20, 2.0));
        }
        if app.chart_show_rsi {
            chart = chart.study(Study::Rsi);
        }
        if app.chart_show_macd {
            chart = chart.study(Study::Macd);
        }
        if let Some(h) = holding {
            if let Some(avg_f64) = h
                .avg_purchase_price
                .to_f64()
                .filter(|v| v.is_finite() && *v > 0.0)
            {
                let avg_str = match h.currency {
                    Currency::Krw => fmt_krw(h.avg_purchase_price),
                    Currency::Usd => fmt_usd(h.avg_purchase_price),
                };
                chart = chart.alert(avg_f64, format!("평단 {avg_str}"));
            }
        }

        return div().size_full().min_h_0().child(chart).into_any_element();
    }

    let sym_owned = symbol.to_string();
    let loading = app.is_symbol_loading(symbol);
    let e_fetch = entity;
    div()
        .size_full()
        .min_h_0()
        .rounded(px(8.0))
        .bg(colors.sunken)
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_2()
        .child(
            div()
                .text_sm()
                .text_color(colors.fg_muted)
                .child(if loading {
                    format!("{symbol} 일봉 데이터 조회 중...")
                } else {
                    format!("{symbol} 일봉 데이터가 아직 로드되지 않았습니다.")
                }),
        )
        .child(
            Button::new(("slot-fetch", slot_idx), "일봉 불러오기")
                .variant(ButtonVariant::Secondary)
                .size(ControlSize::Sm)
                .loading(loading)
                .disabled(loading)
                .on_click(move |_, _, cx| {
                    e_fetch.update(cx, |app, cx| {
                        app.fetch_candles_for_symbol(sym_owned.clone(), false, cx);
                    });
                }),
        )
        .into_any_element()
}

fn render_collapsed_inspector_bar(
    _app: &PbaiApp,
    analytics: &pbai_core::PortfolioAnalytics,
    active_symbol: Option<&str>,
    mono: &gpui::SharedString,
    colors: &Palette,
    entity: Entity<PbaiApp>,
) -> impl IntoElement {
    let e_expand = entity.clone();
    let summary = active_symbol
        .and_then(|sym| {
            analytics
                .holdings
                .iter()
                .find(|h| h.symbol.eq_ignore_ascii_case(sym))
        })
        .map(|h| {
            format!(
                "{} ({}) · 수익률 {} · 비중 {}",
                h.name,
                h.symbol,
                fmt_signed_pct(h.profit_loss_rate_pct),
                fmt_pct(h.portfolio_weight_pct)
            )
        })
        .unwrap_or_else(|| "하단 인스펙터 접힘".to_string());

    let e_ask = entity;
    let ask_btn = if let Some(sym) = active_symbol.map(|s| s.to_string()) {
        Button::new("collapsed-ask-ai", "AI 질문")
            .icon(IconName::Sparkles)
            .variant(ButtonVariant::Secondary)
            .size(ControlSize::Sm)
            .on_click(move |_, _, cx| {
                e_ask.update(cx, |app, cx| app.ask_advisor_about_symbol(&sym, cx));
            })
            .into_any_element()
    } else {
        div().into_any_element()
    };

    div()
        .h(px(38.0))
        .flex_none()
        .bg(colors.surface)
        .border_1()
        .border_color(colors.border)
        .rounded(px(8.0))
        .px_3()
        .flex()
        .flex_row()
        .justify_between()
        .items_center()
        .gap_2()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .font_family(mono.clone())
                .text_xs()
                .text_color(colors.fg_muted)
                .child(summary),
        )
        .child(
            div()
                .flex_none()
                .flex()
                .flex_row()
                .items_center()
                .gap_1()
                .child(ask_btn)
                .child(
                    IconButton::new("expand-inspector-btn", IconName::ChevronUp)
                        .variant(ButtonVariant::Ghost)
                        .size(ControlSize::Sm)
                        .tooltip("기술지표 인스펙터 펼치기")
                        .on_click(move |_, _, cx| {
                            e_expand.update(cx, |app, cx| app.toggle_inspector_collapsed(cx));
                        }),
                ),
        )
}

fn render_inspector(
    app: &PbaiApp,
    analytics: &pbai_core::PortfolioAnalytics,
    active_symbol: Option<&str>,
    mono: &gpui::SharedString,
    colors: &Palette,
    entity: Entity<PbaiApp>,
) -> impl IntoElement {
    let e_tab = entity.clone();
    let e_collapse = entity.clone();
    let sym_opt = active_symbol.map(|s| s.to_string());
    let e_ask = entity.clone();

    let ask_btn = if let Some(sym) = sym_opt {
        Button::new("inspector-ask-ai", "AI 어드바이저에 질문")
            .icon(IconName::Sparkles)
            .variant(ButtonVariant::Secondary)
            .size(ControlSize::Sm)
            .on_click(move |_, _, cx| {
                e_ask.update(cx, |app, cx| app.ask_advisor_about_symbol(&sym, cx));
            })
            .into_any_element()
    } else {
        div().into_any_element()
    };

    let header = div()
        .flex_none()
        .flex()
        .flex_row()
        .justify_between()
        .items_center()
        .gap_2()
        .pb_2()
        .border_b_1()
        .border_color(colors.border)
        .child(
            div().flex_none().child(
                SegmentedControl::new("inspector-tab-seg", app.inspector_tab.as_str())
                    .size(ControlSize::Sm)
                    .segment(InspectorTab::Technicals.as_str(), "기술지표 · 포지션", None)
                    .segment(
                        InspectorTab::Classification.as_str(),
                        "환노출 · IPS 분류",
                        None,
                    )
                    .on_change(move |val, _, cx| {
                        let tab = if val.as_ref() == InspectorTab::Classification.as_str() {
                            InspectorTab::Classification
                        } else {
                            InspectorTab::Technicals
                        };
                        e_tab.update(cx, |app, cx| {
                            app.inspector_tab = tab;
                            cx.notify();
                        });
                    }),
            ),
        )
        .child(
            div()
                .flex_none()
                .flex()
                .flex_row()
                .items_center()
                .gap_1()
                .child(ask_btn)
                .child(
                    IconButton::new("collapse-inspector-btn", IconName::ChevronDown)
                        .variant(ButtonVariant::Ghost)
                        .size(ControlSize::Sm)
                        .tooltip("인스펙터 접기")
                        .on_click(move |_, _, cx| {
                            e_collapse.update(cx, |app, cx| app.toggle_inspector_collapsed(cx));
                        }),
                ),
        );

    let holding = active_symbol
        .and_then(|sym| analytics.holdings.iter().find(|h| h.symbol.eq_ignore_ascii_case(sym)));

    let body = match holding {
        None => div()
            .p_3()
            .text_xs()
            .text_color(colors.fg_muted)
            .child("선택된 보유 종목이 없습니다.")
            .into_any_element(),
        Some(h) => match app.inspector_tab {
            InspectorTab::Technicals => {
                render_inspector_technicals(app, h, mono, colors).into_any_element()
            }
            InspectorTab::Classification => {
                render_inspector_classification(h, colors, entity).into_any_element()
            }
        },
    };

    div()
        .size_full()
        .min_h_0()
        .overflow_hidden()
        .bg(colors.surface)
        .border_1()
        .border_color(colors.border)
        .rounded(px(10.0))
        .p_3()
        .flex()
        .flex_col()
        .gap_2()
        .child(header)
        .child(
            div()
                .id("inspector-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(body),
        )
}

fn render_inspector_technicals(
    app: &PbaiApp,
    h: &HoldingMetric,
    mono: &gpui::SharedString,
    colors: &Palette,
) -> impl IntoElement {
    let fmt_price = |d: Decimal| match h.currency {
        Currency::Krw => fmt_krw(d),
        Currency::Usd => fmt_usd(d),
    };
    let pl_color = market_pl_color(h.profit_loss_krw, app.ui_prefs.market_color, colors);
    let pl_tone = market_pl_tone(h.profit_loss_rate_pct, app.ui_prefs.market_color);

    let pos_strip = div()
        .flex()
        .flex_row()
        .flex_wrap()
        .gap_2()
        .child(stat_tile("현재가", fmt_price(h.last_price), colors.fg, mono, colors))
        .child(stat_tile("평균매수가", fmt_price(h.avg_purchase_price), colors.fg, mono, colors))
        .child(stat_tile("보유 수량", h.quantity.to_string(), colors.fg, mono, colors))
        .child(stat_tile("평가금액", fmt_krw(h.evaluation_krw), colors.fg, mono, colors))
        .child(stat_tile(
            "평가손익",
            format!(
                "{} ({})",
                fmt_krw(h.profit_loss_krw),
                fmt_signed_pct(h.profit_loss_rate_pct)
            ),
            pl_color,
            mono,
            colors,
        ))
        .child(stat_tile(
            "비중 (전체/트랙)",
            format!(
                "{} / {}",
                fmt_pct(h.portfolio_weight_pct),
                fmt_pct(h.track_weight_pct)
            ),
            colors.accent,
            mono,
            colors,
        ));

    let tech_block = if let Some(raw) = app.candles_cache.get(&h.symbol) {
        let (_, bars) = convert_to_ely_candles(raw);
        if let Some(tech) = compute_technicals(&h.symbol, &bars) {
            let rsi_text = tech
                .rsi14
                .map(|r| {
                    let zone = if r >= Decimal::from(70) {
                        "과매수"
                    } else if r <= Decimal::from(30) {
                        "과매도"
                    } else {
                        "중립"
                    };
                    format!("{r:.1} ({zone})")
                })
                .unwrap_or_else(|| "-".to_string());
            let ma20_gap = tech
                .ma20
                .filter(|m| *m > Decimal::ZERO)
                .map(|m| ((tech.last_close - m) / m) * Decimal::from(100))
                .map(|g| format!("이격 {}", fmt_signed_pct(g)))
                .unwrap_or_else(|| "MA20".to_string());
            let dd_color = market_pl_color(
                tech.drawdown_from_high_pct,
                app.ui_prefs.market_color,
                colors,
            );

            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(colors.fg_muted)
                                .child(format!("Rust 정량 기술지표 ({}일봉)", tech.bars_count)),
                        )
                        .child(
                            Badge::new(format!(
                                "{} · {}",
                                h.track.label(),
                                fmt_signed_pct(h.profit_loss_rate_pct)
                            ))
                            .tone(pl_tone),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .gap_2()
                        .child(stat_tile(
                            "최근 종가",
                            fmt_price(tech.last_close),
                            colors.fg,
                            mono,
                            colors,
                        ))
                        .child(stat_tile(
                            "MA20",
                            tech.ma20
                                .map(|v| format!("{} ({ma20_gap})", fmt_price(v)))
                                .unwrap_or_else(|| "-".to_string()),
                            colors.chart[0],
                            mono,
                            colors,
                        ))
                        .child(stat_tile(
                            "MA60",
                            tech.ma60.map(fmt_price).unwrap_or_else(|| "-".to_string()),
                            colors.chart[1],
                            mono,
                            colors,
                        ))
                        .child(stat_tile("RSI(14)", rsi_text, colors.fg, mono, colors))
                        .child(stat_tile(
                            "20일 연환산 변동성",
                            tech.volatility_20d_pct
                                .map(fmt_pct)
                                .unwrap_or_else(|| "-".to_string()),
                            colors.fg,
                            mono,
                            colors,
                        ))
                        .child(stat_tile(
                            "고점 대비 낙폭",
                            fmt_signed_pct(tech.drawdown_from_high_pct),
                            dd_color,
                            mono,
                            colors,
                        )),
                )
                .into_any_element()
        } else {
            div()
                .text_xs()
                .text_color(colors.fg_muted)
                .child("일봉 2봉 미만으로 기술지표를 계산할 수 없습니다.")
                .into_any_element()
        }
    } else {
        div()
            .text_xs()
            .text_color(colors.fg_muted)
            .child("일봉 데이터를 불러오면 MA20/60, RSI(14), 20일 변동성, 고점 대비 낙폭이 표시됩니다.")
            .into_any_element()
    };

    div().flex().flex_col().gap_2().child(pos_strip).child(tech_block)
}

fn render_inspector_classification(
    h: &HoldingMetric,
    colors: &Palette,
    entity: Entity<PbaiApp>,
) -> impl IntoElement {
    let sym = h.symbol.clone();
    let toggle_label = match h.fx_exposure {
        FxExposure::KrwUnhedgedGlobal => "환헤지(H)로 분류 전환",
        FxExposure::KrwHedgedGlobal => "환노출(UH)로 분류 전환",
        FxExposure::KrwPure => "국내상장 해외ETF(UH)로 전환",
        FxExposure::UsdDirect => "미국주식 ↔ 미국ETF 전환",
    };

    sub_panel(colors)
        .flex_row()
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
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(colors.fg)
                                .child(format!("{} ({})", h.name, h.symbol)),
                        )
                        .child(Badge::new(h.track.label()).tone(Tone::Neutral))
                        .child(Badge::new(fx_short_label(h.fx_exposure)).tone(Tone::Info)),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(colors.fg_muted)
                        .child(format!(
                            "자산군: {} · 환노출: {} · 실질 노출 판단에 반영됩니다.",
                            h.asset_class.label(),
                            h.fx_exposure.label()
                        )),
                ),
        )
        .child(
            div().flex_none().child(
                Button::new("inspector-toggle-fx", toggle_label)
                    .variant(ButtonVariant::Secondary)
                    .size(ControlSize::Sm)
                    .on_click(move |_, _, cx| {
                        entity.update(cx, |app, cx| {
                            app.toggle_holding_fx_override(&sym, cx);
                        });
                    }),
            ),
        )
}

fn toggle_chip(
    id: &'static str,
    label: &'static str,
    active: bool,
    on_click: impl Fn(&mut gpui::Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    Button::new(id, label)
        .variant(if active {
            ButtonVariant::Primary
        } else {
            ButtonVariant::Secondary
        })
        .size(ControlSize::Sm)
        .on_click(move |_, window, cx| on_click(window, cx))
}

fn stat_tile(
    label: &'static str,
    val: String,
    val_color: gpui::Hsla,
    mono: &gpui::SharedString,
    colors: &Palette,
) -> impl IntoElement {
    sub_panel(colors)
        .flex_1()
        .min_w(px(110.0))
        .gap_0p5()
        .p_2()
        .child(
            div()
                .text_xs()
                .text_color(colors.fg_muted)
                .truncate()
                .child(label),
        )
        .child(
            div()
                .text_xs()
                .font_family(mono.clone())
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(val_color)
                .truncate()
                .child(val),
        )
}
