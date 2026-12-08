use ely_gpui_component::{
    buttons::{Button, ButtonVariant, SegmentedControl},
    data_display::{Badge, Tone},
    finance::{
        Arrangement, CandlestickChart, ChartTypeSwitcher, MultiChartLayout, Overlay, Study,
    },
    forms::Input,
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
use crate::views::{card, market_pl_color, market_pl_tone};

pub fn render_charts(app: &PbaiApp, cx: &mut Context<PbaiApp>) -> impl IntoElement {
    let colors = cx.theme().colors.clone();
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
                    .child("우측 상단 [계좌 새로고침]을 눌러 보유 종목과 일봉 데이터를 조회하세요."),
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
        &colors,
        entity.clone(),
        cx,
    );

    let chart_stage = render_chart_stage(app, analytics, &colors, entity.clone());
    let inspector = render_inspector(
        app,
        analytics,
        active_symbol.as_deref(),
        &colors,
        entity,
    );

    let right_split = SplitPane::new("charts-right-split", Axis::Vertical, px(170.0))
        .edges()
        .sizes(&[0.68, 0.32])
        .pane(chart_stage)
        .pane(inspector);

    div()
        .size_full()
        .min_h_0()
        .flex()
        .flex_col()
        .child(
            SplitPane::new("charts-main-split", Axis::Horizontal, px(240.0))
                .edges()
                .sizes(&[0.24, 0.76])
                .pane(watchlist_pane)
                .pane(right_split),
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
    colors: &Palette,
    entity: Entity<PbaiApp>,
    cx: &mut Context<PbaiApp>,
) -> impl IntoElement {
    let mono = cx.theme().mono_family.clone();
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
            format!("Track A · 원화/국내 ({})", track_a.len()),
            colors,
        ));
        for h in track_a {
            scroll = scroll.child(render_watchlist_row(
                row_idx,
                h,
                active_symbol.is_some_and(|s| s.eq_ignore_ascii_case(&h.symbol)),
                app.ui_prefs.market_color,
                &mono,
                colors,
                entity.clone(),
            ));
            row_idx += 1;
        }
    }

    if !track_b.is_empty() {
        scroll = scroll.child(watchlist_section_header(
            format!("Track B · 달러/미국 ({})", track_b.len()),
            colors,
        ));
        for h in track_b {
            scroll = scroll.child(render_watchlist_row(
                row_idx,
                h,
                active_symbol.is_some_and(|s| s.eq_ignore_ascii_case(&h.symbol)),
                app.ui_prefs.market_color,
                &mono,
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

    div()
        .size_full()
        .min_h_0()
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
                .child(Badge::new(format!("{total_count}종목")).tone(Tone::Neutral)),
        )
        .child(Input::new(&app.watchlist_filter_input).size(ControlSize::Sm))
        .child(
            div()
                .text_xs()
                .text_color(colors.fg_subtle)
                .child(format!(
                    "클릭 시 슬롯 {} 차트에 즉시 반영",
                    app.active_chart_slot + 1
                )),
        )
        .child(scroll)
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
        .py_2()
        .rounded(px(6.0))
        .border_1()
        .border_color(if is_active {
            colors.accent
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
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_1()
                        .child(
                            div()
                                .text_xs()
                                .font_family(mono.clone())
                                .font_weight(FontWeight::BOLD)
                                .text_color(colors.fg)
                                .child(h.symbol.clone()),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(colors.fg_subtle)
                                .child(format!("· {}", fmt_pct(h.portfolio_weight_pct))),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(colors.fg_muted)
                        .truncate()
                        .child(h.name.clone()),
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
    let e_arr = entity.clone();
    let e_refresh = entity.clone();

    let needed_slots = app.chart_arrangement.cells().min(4);
    let mut slot_selector = div().flex().flex_row().items_center().gap_1();
    if needed_slots > 1 {
        for slot_i in 0..needed_slots {
            let sym_label = app.chart_slots[slot_i]
                .as_deref()
                .unwrap_or("-");
            let active = app.active_chart_slot == slot_i;
            let e_slot = entity.clone();
            slot_selector = slot_selector.child(
                Button::new(("chart-slot-btn", slot_i), format!("#{}: {}", slot_i + 1, sym_label))
                    .variant(if active {
                        ButtonVariant::Primary
                    } else {
                        ButtonVariant::Secondary
                    })
                    .size(ControlSize::Sm)
                    .on_click(move |_, _, cx| {
                        e_slot.update(cx, |app, cx| {
                            app.active_chart_slot = slot_i;
                            if let Some(s) = app.chart_slots[slot_i].clone() {
                                app.selected_symbol = Some(s);
                            }
                            cx.notify();
                        });
                    }),
            );
        }
    }

    let active_sym = app.chart_slots[app.active_chart_slot.min(3)]
        .clone()
        .or_else(|| app.selected_symbol.clone());

    let refresh_btn = if let Some(sym) = active_sym.clone() {
        let is_loading = app.is_symbol_loading(&sym);
        Button::new("terminal-refresh-candles", "일봉 재조회")
            .icon(IconName::RefreshCw)
            .variant(ButtonVariant::Secondary)
            .size(ControlSize::Sm)
            .loading(is_loading)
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

    let toolbar = div()
        .flex()
        .flex_row()
        .flex_wrap()
        .justify_between()
        .items_center()
        .gap_2()
        .pb_2()
        .border_b_1()
        .border_color(colors.border)
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .child(ChartTypeSwitcher::new("terminal-chart-kind", app.chart_kind).on_change(
                    move |kind, _, cx| {
                        e_kind.update(cx, |app, cx| {
                            app.chart_kind = kind;
                            cx.notify();
                        });
                    },
                ))
                .child(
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
                )
                .child(slot_selector),
        )
        .child(
            div()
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
                .child(toggle_chip("term-vol", "거래량", app.chart_show_volume, move |_, cx| {
                    e_vol.update(cx, |app, cx| {
                        app.chart_show_volume = !app.chart_show_volume;
                        cx.notify();
                    });
                }))
                .child(toggle_chip("term-rsi", "RSI", app.chart_show_rsi, move |_, cx| {
                    e_rsi.update(cx, |app, cx| {
                        app.chart_show_rsi = !app.chart_show_rsi;
                        cx.notify();
                    });
                }))
                .child(toggle_chip("term-macd", "MACD", app.chart_show_macd, move |_, cx| {
                    e_macd.update(cx, |app, cx| {
                        app.chart_show_macd = !app.chart_show_macd;
                        cx.notify();
                    });
                }))
                .child(refresh_btn),
        );

    let cell_height = match app.chart_arrangement {
        Arrangement::One => px(430.0),
        Arrangement::Across => px(400.0),
        Arrangement::Down | Arrangement::Four => px(205.0),
    };

    let chart_body = if app.chart_arrangement == Arrangement::One {
        let sym = active_sym.as_deref();
        render_single_chart_cell(app, analytics, sym, 0, cell_height, colors, entity.clone())
            .into_any_element()
    } else {
        let mut grid = MultiChartLayout::new("terminal-multi-chart", app.chart_arrangement)
            .on_arrange(move |arr, _, cx| {
                e_arr.update(cx, |app, cx| {
                    app.set_chart_arrangement(arr, cx);
                });
            });
        for slot_i in 0..needed_slots {
            let sym = app.chart_slots[slot_i].as_deref();
            grid = grid.cell(render_single_chart_cell(
                app,
                analytics,
                sym,
                slot_i,
                cell_height,
                colors,
                entity.clone(),
            ));
        }
        grid.into_any_element()
    };

    let layout_bar = if app.chart_arrangement == Arrangement::One {
        let e_multi_2 = entity.clone();
        let e_multi_4 = entity;
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap_1()
            .child(
                Button::new("btn-split-2", "2분할 비교")
                    .icon(IconName::Columns2)
                    .variant(ButtonVariant::Ghost)
                    .size(ControlSize::Sm)
                    .on_click(move |_, _, cx| {
                        e_multi_2.update(cx, |app, cx| {
                            app.set_chart_arrangement(Arrangement::Across, cx);
                        });
                    }),
            )
            .child(
                Button::new("btn-split-4", "4분할")
                    .variant(ButtonVariant::Ghost)
                    .size(ControlSize::Sm)
                    .on_click(move |_, _, cx| {
                        e_multi_4.update(cx, |app, cx| {
                            app.set_chart_arrangement(Arrangement::Four, cx);
                        });
                    }),
            )
            .into_any_element()
    } else {
        div()
            .text_xs()
            .text_color(colors.fg_muted)
            .child("크로스헤어 · 시간축 동기화 활성 (우측 레이아웃 아이콘으로 1/2/4분할 전환)")
            .into_any_element()
    };

    div()
        .id("chart-stage-scroll")
        .size_full()
        .min_h_0()
        .overflow_y_scroll()
        .bg(colors.surface)
        .border_1()
        .border_color(colors.border)
        .rounded(px(10.0))
        .p_3()
        .flex()
        .flex_col()
        .gap_2()
        .child(toolbar)
        .child(
            div()
                .flex()
                .flex_row()
                .justify_between()
                .items_center()
                .child(
                    div()
                        .text_xs()
                        .text_color(colors.fg_subtle)
                        .child(format!(
                            "드래그/스크롤: 기간 이동 · Cmd+스크롤: 확대/축소 · 더블클릭: 최신 봉 · 시세 컬러: {}",
                            app.ui_prefs.market_color.short_label_ko()
                        )),
                )
                .child(layout_bar),
        )
        .child(chart_body)
}

fn render_single_chart_cell(
    app: &PbaiApp,
    analytics: &pbai_core::PortfolioAnalytics,
    symbol_opt: Option<&str>,
    slot_idx: usize,
    height: gpui::Pixels,
    colors: &Palette,
    entity: Entity<PbaiApp>,
) -> impl IntoElement {
    let Some(symbol) = symbol_opt else {
        return div()
            .w_full()
            .h(height)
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
                .w_full()
                .h(height)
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
        .w_full()
        .h(height);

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

        return chart.into_any_element();
    }

    let sym_owned = symbol.to_string();
    let loading = app.is_symbol_loading(symbol);
    let e_fetch = entity;
    div()
        .w_full()
        .h(height)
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

fn render_inspector(
    app: &PbaiApp,
    analytics: &pbai_core::PortfolioAnalytics,
    active_symbol: Option<&str>,
    colors: &Palette,
    entity: Entity<PbaiApp>,
) -> impl IntoElement {
    let e_tab = entity.clone();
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
        .flex()
        .flex_row()
        .justify_between()
        .items_center()
        .pb_2()
        .border_b_1()
        .border_color(colors.border)
        .child(
            SegmentedControl::new("inspector-tab-seg", app.inspector_tab.as_str())
                .size(ControlSize::Sm)
                .segment(InspectorTab::Technicals.as_str(), "기술지표 · 포지션", None)
                .segment(InspectorTab::Classification.as_str(), "환노출 · IPS 분류", None)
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
        )
        .child(ask_btn);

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
            InspectorTab::Technicals => render_inspector_technicals(app, h, colors).into_any_element(),
            InspectorTab::Classification => {
                render_inspector_classification(h, colors, entity).into_any_element()
            }
        },
    };

    div()
        .id("inspector-scroll")
        .size_full()
        .min_h_0()
        .overflow_y_scroll()
        .bg(colors.surface)
        .border_1()
        .border_color(colors.border)
        .rounded(px(10.0))
        .p_3()
        .flex()
        .flex_col()
        .gap_2()
        .child(header)
        .child(body)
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
        .child(stat_tile("평균매수가", fmt_price(h.avg_purchase_price), colors.fg, colors))
        .child(stat_tile("보유 수량", h.quantity.to_string(), colors.fg, colors))
        .child(stat_tile("평가금액", fmt_krw(h.evaluation_krw), colors.fg, colors))
        .child(stat_tile(
            "평가손익",
            format!("{} ({})", fmt_krw(h.profit_loss_krw), fmt_signed_pct(h.profit_loss_rate_pct)),
            pl_color,
            colors,
        ))
        .child(stat_tile(
            "비중 (전체/트랙)",
            format!("{} / {}", fmt_pct(h.portfolio_weight_pct), fmt_pct(h.track_weight_pct)),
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
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(colors.fg_muted)
                                .child(format!("Rust 정량 기술지표 ({}일봉 기준)", tech.bars_count)),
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
                        .gap_2()
                        .child(stat_tile(
                            "최근 종가",
                            fmt_price(tech.last_close),
                            colors.fg,
                            colors,
                        ))
                        .child(stat_tile(
                            "MA20",
                            tech.ma20
                                .map(|v| format!("{} ({ma20_gap})", fmt_price(v)))
                                .unwrap_or_else(|| "-".to_string()),
                            colors.chart[0],
                            colors,
                        ))
                        .child(stat_tile(
                            "MA60",
                            tech.ma60.map(fmt_price).unwrap_or_else(|| "-".to_string()),
                            colors.chart[1],
                            colors,
                        ))
                        .child(stat_tile("RSI(14)", rsi_text, colors.fg, colors))
                        .child(stat_tile(
                            "20일 연환산 변동성",
                            tech.volatility_20d_pct
                                .map(fmt_pct)
                                .unwrap_or_else(|| "-".to_string()),
                            colors.fg,
                            colors,
                        ))
                        .child(stat_tile(
                            "기간 고점 대비 낙폭",
                            fmt_signed_pct(tech.drawdown_from_high_pct),
                            colors.fg,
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

    div()
        .flex()
        .flex_row()
        .justify_between()
        .items_center()
        .gap_3()
        .p_3()
        .rounded(px(8.0))
        .bg(colors.sunken)
        .child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .flex()
                        .flex_row()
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
                            "자산군: {} · 환노출 분류: {} · 실질 노출 판단에 반영됩니다.",
                            h.asset_class.label(),
                            h.fx_exposure.label()
                        )),
                ),
        )
        .child(
            Button::new("inspector-toggle-fx", toggle_label)
                .variant(ButtonVariant::Secondary)
                .size(ControlSize::Sm)
                .on_click(move |_, _, cx| {
                    entity.update(cx, |app, cx| {
                        app.toggle_holding_fx_override(&sym, cx);
                    });
                }),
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
    colors: &Palette,
) -> impl IntoElement {
    div()
        .flex_1()
        .min_w(px(110.0))
        .p_2()
        .rounded(px(6.0))
        .bg(colors.sunken)
        .flex()
        .flex_col()
        .gap_1()
        .child(div().text_xs().text_color(colors.fg_muted).child(label))
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(val_color)
                .child(val),
        )
}
