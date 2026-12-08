use ely_gpui_component::{
    buttons::{Button, ButtonVariant, IconButton, SegmentedControl},
    data_display::{Badge, Sparkline, Tone},
    finance::{Arrangement, CandlestickChart, ChartKind, Overlay, Study},
    forms::{Choice, Input, Select},
    layout::{Panel, SplitPane},
    overlays::Popover,
    primitives::IconName,
    shell::{Toolbar, ToolbarGroup, ToolbarSeparator},
    theme::{ActiveTheme, ControlSize, Palette},
    typography::tabular,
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
use crate::views::{
    card, holding_sparkline_closes, market_pl_color, market_pl_tone, sub_panel,
};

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
                    .child("계좌 데이터가 로드되지 않았습니다."),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(colors.fg_muted)
                    .child("우측 상단 [새로고침]을 눌러 보유 종목과 일봉 데이터를 불러오세요."),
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
                .sizes(&[0.24, 0.76])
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
            format!("원화 자산 ({})", track_a.len()),
            colors,
        ));
        for h in track_a {
            scroll = scroll.child(render_watchlist_row(
                row_idx,
                app,
                h,
                active_symbol.is_some_and(|s| s.eq_ignore_ascii_case(&h.symbol)),
                mono,
                colors,
                entity.clone(),
            ));
            row_idx += 1;
        }
    }

    if !track_b.is_empty() {
        scroll = scroll.child(watchlist_section_header(
            format!("달러 자산 ({})", track_b.len()),
            colors,
        ));
        for h in track_b {
            scroll = scroll.child(render_watchlist_row(
                row_idx,
                app,
                h,
                active_symbol.is_some_and(|s| s.eq_ignore_ascii_case(&h.symbol)),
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
                .child("검색 조건에 맞는 종목이 없어요."),
        );
    }

    let mut inner = div()
        .size_full()
        .min_h_0()
        .overflow_hidden()
        .p_3()
        .flex()
        .flex_col()
        .gap_2()
        .child(Input::new(&app.watchlist_filter_input).size(ControlSize::Sm));

    if app.chart_arrangement != Arrangement::One {
        inner = inner.child(
            div()
                .text_xs()
                .text_color(colors.fg_subtle)
                .child(format!("클릭 시 #{} 차트에 열림", app.active_chart_slot + 1)),
        );
    }

    Panel::new(format!("종목 ({total_count})"))
        .size_full()
        .min_h_0()
        .child(inner.child(scroll))
}

fn watchlist_section_header(title: String, colors: &Palette) -> impl IntoElement {
    div()
        .px_2()
        .py_1()
        .mt_1()
        .rounded(px(6.0))
        .bg(colors.sunken)
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(colors.fg_muted)
        .child(title)
}

fn render_watchlist_row(
    idx: usize,
    app: &PbaiApp,
    h: &HoldingMetric,
    is_active: bool,
    mono: &gpui::SharedString,
    colors: &Palette,
    entity: Entity<PbaiApp>,
) -> impl IntoElement {
    let symbol = h.symbol.clone();
    let pl_color = market_pl_color(h.profit_loss_rate_pct, app.ui_prefs.market_color, colors);
    let price_str = match h.currency {
        Currency::Krw => fmt_krw(h.last_price),
        Currency::Usd => fmt_usd(h.last_price),
    };

    let mini_spark = holding_sparkline_closes(app, &h.symbol).map(|closes| {
        Sparkline::new(closes)
            .color(pl_color)
            .w(px(36.0))
            .h(px(18.0))
    });

    div()
        .id(("wl-row", idx))
        .flex()
        .flex_row()
        .justify_between()
        .items_center()
        .gap_1p5()
        .px_2()
        .py_1p5()
        .rounded(px(8.0))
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
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_1()
                        .text_xs()
                        .text_color(colors.fg_subtle)
                        .truncate()
                        .child(div().font_family(mono.clone()).child(h.symbol.clone()))
                        .child(tabular(div().child(format!(
                            "· {}",
                            fmt_pct(h.portfolio_weight_pct)
                        )))),
                ),
        )
        .children(mini_spark)
        .child(tabular(
            div()
                .flex_none()
                .flex()
                .flex_col()
                .items_end()
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors.fg)
                        .child(price_str),
                )
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pl_color)
                        .child(fmt_signed_pct(h.profit_loss_rate_pct)),
                ),
        ))
}

fn render_chart_stage(
    app: &PbaiApp,
    analytics: &pbai_core::PortfolioAnalytics,
    colors: &Palette,
    entity: Entity<PbaiApp>,
) -> impl IntoElement {
    let e_kind = entity.clone();
    let e_range = entity.clone();
    let e_ind_pop = entity.clone();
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
                    ButtonVariant::Subtle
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

    let active_ind_count = [
        app.chart_show_ma,
        app.chart_show_bb,
        app.chart_show_volume,
        app.chart_show_rsi,
        app.chart_show_macd,
    ]
    .into_iter()
    .filter(|b| *b)
    .count();

    let indicators_popover = Popover::new(
        "chart-indicators-pop",
        format!("지표 ({active_ind_count})"),
        move |_, cx| {
            let cur = e_ind_pop.read(cx);
            let show_ma = cur.chart_show_ma;
            let show_bb = cur.chart_show_bb;
            let show_vol = cur.chart_show_volume;
            let show_rsi = cur.chart_show_rsi;
            let show_macd = cur.chart_show_macd;

            let e1 = e_ind_pop.clone();
            let e2 = e_ind_pop.clone();
            let e3 = e_ind_pop.clone();
            let e4 = e_ind_pop.clone();
            let e5 = e_ind_pop.clone();

            let row_btn = |id: &'static str,
                           label: &'static str,
                           active: bool,
                           cb: Box<dyn Fn(&mut PbaiApp, &mut Context<PbaiApp>)>,
                           ent: Entity<PbaiApp>| {
                Button::new(
                    id,
                    format!("{} {}", if active { "✓" } else { "○" }, label),
                )
                .variant(if active {
                    ButtonVariant::Primary
                } else {
                    ButtonVariant::Subtle
                })
                .size(ControlSize::Sm)
                .full_width()
                .on_click(move |_, _, cx| {
                    ent.update(cx, |app, cx| {
                        cb(app, cx);
                        cx.notify();
                    });
                })
            };

            div()
                .w(px(200.0))
                .flex()
                .flex_col()
                .gap_1p5()
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(cx.theme().colors.fg_muted)
                        .child("오버레이 · 보조지표"),
                )
                .child(row_btn(
                    "pop-ma",
                    "이동평균선 (MA 20/60)",
                    show_ma,
                    Box::new(|a, _| a.chart_show_ma = !a.chart_show_ma),
                    e1,
                ))
                .child(row_btn(
                    "pop-bb",
                    "볼린저 밴드 (20, 2.0)",
                    show_bb,
                    Box::new(|a, _| a.chart_show_bb = !a.chart_show_bb),
                    e2,
                ))
                .child(row_btn(
                    "pop-vol",
                    "거래량 막대",
                    show_vol,
                    Box::new(|a, _| a.chart_show_volume = !a.chart_show_volume),
                    e3,
                ))
                .child(row_btn(
                    "pop-rsi",
                    "RSI (14일 강도)",
                    show_rsi,
                    Box::new(|a, _| a.chart_show_rsi = !a.chart_show_rsi),
                    e4,
                ))
                .child(row_btn(
                    "pop-macd",
                    "MACD (추세 오실레이터)",
                    show_macd,
                    Box::new(|a, _| a.chart_show_macd = !a.chart_show_macd),
                    e5,
                ))
        },
    )
    .icon(IconName::SlidersHorizontal)
    .variant(ButtonVariant::Subtle)
    .size(ControlSize::Sm);

    let toolbar = div()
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
            Toolbar::new()
                .child(
                    ToolbarGroup::new()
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
                                SegmentedControl::new(
                                    "terminal-chart-range",
                                    app.chart_range.as_str(),
                                )
                                .size(ControlSize::Sm)
                                .segment(ChartRange::M1.as_str(), "1개월", None)
                                .segment(ChartRange::M3.as_str(), "3개월", None)
                                .segment(ChartRange::M6.as_str(), "6개월", None)
                                .segment(ChartRange::All.as_str(), "전체", None)
                                .on_change(move |val, _, cx| {
                                    let next = ChartRange::from_str_lossy(val.as_ref());
                                    e_range.update(cx, |app, cx| {
                                        app.chart_range = next;
                                        cx.notify();
                                    });
                                }),
                            ),
                        ),
                )
                .child(ToolbarSeparator)
                .child(ToolbarGroup::new().child(indicators_popover)),
        )
        .child(
            Toolbar::new()
                .child(ToolbarGroup::new().child(arr_strip))
                .child(ToolbarSeparator)
                .child(
                    ToolbarGroup::new()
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
                                "상세 지표 펼치기"
                            } else {
                                "차트 크게 보기"
                            })
                            .on_click(move |_, _, cx| {
                                e_collapse.update(cx, |app, cx| app.toggle_inspector_collapsed(cx));
                            }),
                        ),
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
        .rounded(px(6.0))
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
        .rounded(px(10.0))
        .border_1()
        .border_color(if is_active {
            colors.accent
        } else {
            colors.border.opacity(0.65)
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
            .rounded(px(10.0))
            .bg(colors.sunken)
            .flex()
            .items_center()
            .justify_center()
            .text_xs()
            .text_color(colors.fg_muted)
            .child("왼쪽 목록에서 종목을 선택해 주세요.")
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
                .rounded(px(10.0))
                .bg(colors.sunken)
                .flex()
                .items_center()
                .justify_center()
                .text_xs()
                .text_color(colors.fg_muted)
                .child(format!("{symbol}: 표시할 일봉이 없어요."))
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
            "{} ({}) · {}",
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
        .rounded(px(10.0))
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
                    format!("{symbol} 일봉 데이터를 가져오고 있어요...")
                } else {
                    format!("{symbol} 일봉을 불러오면 차트가 표시돼요.")
                }),
        )
        .child(
            Button::new(("slot-fetch", slot_idx), "일봉 불러오기")
                .variant(ButtonVariant::Subtle)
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
        .unwrap_or_else(|| "상세 지표 접힘".to_string());

    let e_ask = entity;
    let ask_btn = if let Some(sym) = active_symbol.map(|s| s.to_string()) {
        Button::new("collapsed-ask-ai", "AI에게 묻기")
            .icon(IconName::Sparkles)
            .variant(ButtonVariant::Subtle)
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
        .border_color(colors.border.opacity(0.65))
        .rounded(px(12.0))
        .px_3()
        .flex()
        .flex_row()
        .justify_between()
        .items_center()
        .gap_2()
        .child(tabular(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_xs()
                .text_color(colors.fg_muted)
                .child(summary),
        ))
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
                        .tooltip("상세 지표 펼치기")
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
    colors: &Palette,
    entity: Entity<PbaiApp>,
) -> impl IntoElement {
    let e_tab = entity.clone();
    let e_collapse = entity.clone();
    let sym_opt = active_symbol.map(|s| s.to_string());
    let e_ask = entity.clone();

    let ask_btn = if let Some(sym) = sym_opt {
        Button::new("inspector-ask-ai", "AI에게 묻기")
            .icon(IconName::Sparkles)
            .variant(ButtonVariant::Subtle)
            .size(ControlSize::Sm)
            .on_click(move |_, _, cx| {
                e_ask.update(cx, |app, cx| app.ask_advisor_about_symbol(&sym, cx));
            })
            .into_any_element()
    } else {
        div().into_any_element()
    };

    let seg = SegmentedControl::new("inspector-tab-seg", app.inspector_tab.as_str())
        .size(ControlSize::Sm)
        .segment(InspectorTab::Technicals.as_str(), "보유 · 기술 지표", None)
        .segment(
            InspectorTab::Classification.as_str(),
            "자산 · 환율 구분",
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
        });

    let collapse_btn = IconButton::new("collapse-inspector-btn", IconName::ChevronDown)
        .variant(ButtonVariant::Ghost)
        .size(ControlSize::Sm)
        .tooltip("차트 크게 보기 (상세 접기)")
        .on_click(move |_, _, cx| {
            e_collapse.update(cx, |app, cx| app.toggle_inspector_collapsed(cx));
        });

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
                render_inspector_technicals(app, h, colors).into_any_element()
            }
            InspectorTab::Classification => {
                render_inspector_classification(h, colors, entity).into_any_element()
            }
        },
    };

    Panel::new("인스펙터")
        .size_full()
        .min_h_0()
        .action(seg)
        .action(ask_btn)
        .action(collapse_btn)
        .child(
            div()
                .id("inspector-scroll")
                .size_full()
                .min_h_0()
                .overflow_y_scroll()
                .p_3()
                .child(body),
        )
}

fn render_inspector_technicals(
    app: &PbaiApp,
    h: &HoldingMetric,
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
        .child(stat_tile("현재가", fmt_price(h.last_price), colors.fg, colors))
        .child(stat_tile("평균단가", fmt_price(h.avg_purchase_price), colors.fg, colors))
        .child(stat_tile("보유 수량", format!("{}주", h.quantity), colors.fg, colors))
        .child(stat_tile("평가금액", fmt_krw(h.evaluation_krw), colors.fg, colors))
        .child(stat_tile(
            "현재 수익",
            format!(
                "{} ({})",
                fmt_krw(h.profit_loss_krw),
                fmt_signed_pct(h.profit_loss_rate_pct)
            ),
            pl_color,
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
            colors,
        ));

    let tech_block = if let Some(raw) = app.candles_cache.get(&h.symbol) {
        let (_, bars) = convert_to_ely_candles(raw);
        if let Some(tech) = compute_technicals(&h.symbol, &bars) {
            let rsi_text = tech
                .rsi14
                .map(|r| {
                    let zone = if r >= Decimal::from(70) {
                        "과열"
                    } else if r <= Decimal::from(30) {
                        "침체"
                    } else {
                        "적정"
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
                                .child(format!("주요 기술 지표 ({}거래일 기준)", tech.bars_count)),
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
                            colors,
                        ))
                        .child(stat_tile(
                            "20일 평균",
                            tech.ma20
                                .map(|v| format!("{} ({ma20_gap})", fmt_price(v)))
                                .unwrap_or_else(|| "-".to_string()),
                            colors.chart[0],
                            colors,
                        ))
                        .child(stat_tile(
                            "60일 평균",
                            tech.ma60.map(fmt_price).unwrap_or_else(|| "-".to_string()),
                            colors.chart[1],
                            colors,
                        ))
                        .child(stat_tile("과열도 (RSI)", rsi_text, colors.fg, colors))
                        .child(stat_tile(
                            "연환산 변동성",
                            tech.volatility_20d_pct
                                .map(fmt_pct)
                                .unwrap_or_else(|| "-".to_string()),
                            colors.fg,
                            colors,
                        ))
                        .child(stat_tile(
                            "고점 대비 낙폭",
                            fmt_signed_pct(tech.drawdown_from_high_pct),
                            dd_color,
                            colors,
                        )),
                )
                .into_any_element()
        } else {
            div()
                .text_xs()
                .text_color(colors.fg_muted)
                .child("일봉 데이터가 부족해 지표를 계산할 수 없어요.")
                .into_any_element()
        }
    } else {
        div()
            .text_xs()
            .text_color(colors.fg_muted)
            .child("일봉을 불러오면 평균단가, 과열도, 변동성이 자동으로 계산돼요.")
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
        FxExposure::KrwPure => "해외지수(환노출)로 전환",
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
                            "자산군: {} · 환율 구분: {} · 전체 환노출 분석에 반영됩니다.",
                            h.asset_class.label(),
                            h.fx_exposure.label()
                        )),
                ),
        )
        .child(
            div().flex_none().child(
                Button::new("inspector-toggle-fx", toggle_label)
                    .variant(ButtonVariant::Subtle)
                    .size(ControlSize::Sm)
                    .on_click(move |_, _, cx| {
                        entity.update(cx, |app, cx| {
                            app.toggle_holding_fx_override(&sym, cx);
                        });
                    }),
            ),
        )
}

fn stat_tile(
    label: &'static str,
    val: String,
    val_color: gpui::Hsla,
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
        .child(tabular(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(val_color)
                .truncate()
                .child(val),
        ))
}
