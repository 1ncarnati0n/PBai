use ely_gpui_component::{
    buttons::{Button, ButtonVariant, SegmentedControl},
    charts::{Bullet, BulletChart, Slice, Sunburst, Treemap, WaterfallChart},
    data_display::{Badge, Gauge, KpiCard, Statistic, Tone, UsageBar},
    finance::{MarketHeatmap, PerformanceChart},
    forms::Choice,
    layout::{Card, CardHeader, SimpleGrid},
    navigation::Tabs,
    primitives::IconName,
    theme::{ActiveTheme, ControlSize, Palette, Radius, TextSize},
    typography::tabular,
};
use gpui::{App, Context, FontWeight, IntoElement, ParentElement, Styled, div, px};
use pbai_core::{
    AssetClass, Currency, PortfolioAnalytics, PortfolioSnapshot, StrategyHorizon, Track,
    TrackAnalytics,
};
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;

use crate::format::{fmt_krw, fmt_opt_krw, fmt_opt_pct, fmt_pct, fmt_signed_pct, fmt_usd, UNKNOWN};
use crate::state::{ActivePage, DashboardMapMode, DashboardTab, PbaiApp};
use crate::views::{market_pl_color, pl_pill, ratio_bar, sub_panel};

pub fn render_dashboard(app: &PbaiApp, cx: &mut Context<PbaiApp>) -> impl IntoElement {
    let theme = cx.theme();
    let colors = theme.colors.clone();
    let entity = cx.entity();

    let Some(a) = &app.analytics else {
        return div().flex().flex_col().gap_4().child(
            Card::new()
                .header(
                    CardHeader::new("계좌 데이터가 아직 로드되지 않았습니다.")
                        .description("우측 상단 [새로고침]을 누르면 보유 종목과 수익 현황을 불러옵니다."),
                ),
        );
    };

    // 1. Real Ely `SimpleGrid` + 4 `KpiCard` + `Statistic`
    let net_caption = if let Some(chg) = &a.period_change {
        format!(
            "USD {} · 직전 대비 {} ({})",
            fmt_usd(a.total_usd_equivalent),
            fmt_krw(chg.delta_krw),
            fmt_signed_pct(chg.delta_pct)
        )
    } else {
        format!(
            "USD {} · 환율 1달러 = {}원{}",
            fmt_usd(a.total_usd_equivalent),
            a.fx_usd_krw,
            fx_estimate_note(a)
        )
    };

    let kpi_strip = SimpleGrid::new("dash-kpi-grid", px(220.0), px(16.0))
        .w_full()
        .child(
            KpiCard::new(
                Statistic::new(
                    "kpi-worth",
                    "총 자산",
                    a.total_krw.to_f64().unwrap_or(0.0),
                )
                .suffix("원"),
            )
            .icon(IconName::Wallet)
            .caption(net_caption),
        )
        .child(
            KpiCard::new(
                Statistic::new(
                    "kpi-pl",
                    "평가 손익",
                    a.total_profit_loss_krw.to_f64().unwrap_or(0.0),
                )
                .suffix("원"),
            )
            .icon(IconName::TrendingUp)
            .caption(format!(
                "수익률 {}",
                fmt_signed_pct(a.total_profit_loss_rate_pct)
            )),
        )
        .child(
            KpiCard::new(
                Statistic::new(
                    "kpi-usd-fx",
                    "실질 USD 비중",
                    a.currency_exposure
                        .usd_fx_effective_pct
                        .to_f64()
                        .unwrap_or(0.0),
                )
                .decimals(1)
                .suffix("%"),
            )
            .icon(IconName::Globe)
            .caption(format!(
                "원화/헤지 {}",
                fmt_pct(a.currency_exposure.krw_effective_pct)
            )),
        )
        .child(match a.total_cash_krw.and_then(|c| c.to_f64()) {
            Some(cash) => KpiCard::new(Statistic::new("kpi-cash", "가용 현금", cash).suffix("원"))
                .icon(IconName::DollarSign)
                .caption(format!(
                    "비중 {} · 권고 {}%+",
                    fmt_opt_pct(a.total_cash_pct),
                    app.ips.min_total_cash_pct
                ))
                .into_any_element(),
            // A failed cash lookup stays visible as unknown instead of a 0원 tile.
            None => Card::new()
                .header(CardHeader::new("가용 현금").description(format!(
                    "{UNKNOWN} · {}",
                    a.data_quality
                        .cash_withheld_reason()
                        .unwrap_or_else(|| "현금 잔액 조회 실패".to_string())
                )))
                .into_any_element(),
        });

    // 2. Real Ely `Card` for Asset Allocation + Health Badges
    let ta_invested_pct = if a.total_krw > Decimal::ZERO {
        ((a.track_a.invested_krw / a.total_krw) * Decimal::from(100))
            .to_f64()
            .unwrap_or(0.0)
            .max(0.0)
    } else {
        0.0
    };
    let tb_invested_pct = if a.total_krw > Decimal::ZERO {
        ((a.track_b.invested_krw / a.total_krw) * Decimal::from(100))
            .to_f64()
            .unwrap_or(0.0)
            .max(0.0)
    } else {
        0.0
    };
    let cash_share_pct = a
        .total_cash_pct
        .and_then(|p| p.to_f64())
        .unwrap_or(0.0)
        .max(0.0);

    let allocation_bar = UsageBar::new(100.0)
        .part("원화 투자 (국내/ETF)", ta_invested_pct)
        .part("달러 투자 (미국직투)", tb_invested_pct)
        .part("가용 현금", cash_share_pct);

    let balance_ok = a.track_a.drift_pct.abs() < Decimal::from(5)
        && a.track_b.drift_pct.abs() < Decimal::from(5);
    // None when a cash balance is missing: the floor check cannot be made.
    let cash_ok = a.total_cash_pct.map(|p| p >= app.ips.min_total_cash_pct);

    let mut signal_bar = div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(
            Badge::new(if balance_ok {
                "트랙 균형"
            } else {
                "리밸런싱 검토"
            })
            .tone(if balance_ok { Tone::Success } else { Tone::Warning })
            .dot(),
        )
        .child(
            Badge::new(match cash_ok {
                Some(true) => "현금 적정",
                Some(false) => "현금 부족",
                None => "현금 확인 불가",
            })
            .tone(if cash_ok == Some(true) { Tone::Success } else { Tone::Warning })
            .dot(),
        );
    if let Some(g) = &a.contribution_guidance {
        signal_bar = signal_bar.child(Badge::new(g.fx_regime.clone()).tone(Tone::Info));
    }
    if !a.data_quality.fx_source.is_fetched() {
        signal_bar = signal_bar.child(
            Badge::new(format!("환율 추정: {}", a.data_quality.fx_source.label_ko()))
                .tone(Tone::Warning)
                .dot(),
        );
    }
    if !a.data_quality.totals_complete {
        signal_bar = signal_bar.child(
            Badge::new("합계는 빠진 현금을 뺀 부분합")
                .tone(Tone::Warning)
                .dot(),
        );
    }

    if !a.rule_warnings.is_empty() {
        signal_bar = signal_bar.child(
            Badge::new(format!("주의 항목 {}건", a.rule_warnings.len())).tone(Tone::Warning),
        );
    }

    let allocation_card = Card::new()
        .header(
            CardHeader::new("자산 배분")
                .description("Track A 원화 투자 · Track B 달러 투자 · 가용 현금 비중")
                .action(signal_bar),
        )
        .child(allocation_bar);

    let mut root = div()
        .w_full()
        .flex()
        .flex_col()
        .gap_4()
        .child(kpi_strip)
        .child(allocation_card);

    if !a.rule_warnings.is_empty() {
        let mut warn_box = div()
            .rounded(theme.radius(Radius::Md))
            .border_1()
            .border_color(colors.warning.opacity(0.45))
            .bg(colors.warning_subtle)
            .p_3()
            .flex()
            .flex_col()
            .gap_1();
        for w in &a.rule_warnings {
            warn_box = warn_box.child(
                div()
                    .text_size(theme.text_size(TextSize::Xs))
                    .text_color(colors.fg)
                    .child(format!("• {w}")),
            );
        }
        root = root.child(warn_box);
    }

    // 3. 3-Tab Sub-navigation
    let e_tab = entity.clone();
    let subtabs = Tabs::new(
        "dashboard-subtabs",
        [
            Choice::new(DashboardTab::Overview.as_str(), "개요")
                .icon(IconName::LayoutDashboard),
            Choice::new(DashboardTab::Allocation.as_str(), "배분 · 리스크")
                .icon(IconName::ChartPie),
            Choice::new(DashboardTab::Performance.as_str(), "성과 추이")
                .icon(IconName::TrendingUp),
        ],
        app.dashboard_tab.as_str(),
    )
    .on_change(move |val, _, cx| {
        let next = DashboardTab::from_str_lossy(val.as_ref());
        e_tab.update(cx, |app, cx| {
            app.dashboard_tab = next;
            cx.notify();
        });
    });

    let tab_body = match app.dashboard_tab {
        DashboardTab::Overview => {
            render_overview_tab(app, a, &colors, entity, cx).into_any_element()
        }
        DashboardTab::Allocation => {
            render_allocation_tab(app, a, &colors, cx).into_any_element()
        }
        DashboardTab::Performance => {
            render_performance_tab(app, a, &colors).into_any_element()
        }
    };

    root.child(subtabs).child(tab_body)
}

fn render_overview_tab(
    app: &PbaiApp,
    a: &PortfolioAnalytics,
    colors: &Palette,
    entity: gpui::Entity<PbaiApp>,
    _cx: &App,
) -> impl IntoElement {
    let daily_summary = app
        .reports_by_horizon
        .get(&StrategyHorizon::Daily)
        .map(|r| format!("[{}] {}", r.period_key, r.summary))
        .unwrap_or_else(|| {
            "오늘의 AI 브리핑이 아직 없습니다. 우측 [일간 분석 실행]을 눌러 생성하세요."
                .to_string()
        });

    let track_summary_row = |t: &TrackAnalytics| {
        let subtitle = match t.total_usd {
            Some(usd) => format!("{} ({})", fmt_krw(t.total_krw), fmt_usd(usd)),
            None => fmt_krw(t.total_krw),
        };
        let drift_tone = if t.drift_pct.abs() >= Decimal::from(5) {
            Tone::Warning
        } else {
            Tone::Success
        };
        sub_panel(colors)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .justify_between()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(colors.fg)
                            .child(t.track.label()),
                    )
                    .child(
                        Badge::new(format!(
                            "현재 {} / 목표 {}",
                            fmt_pct(t.portfolio_weight_pct),
                            fmt_pct(t.target_weight_pct)
                        ))
                        .tone(drift_tone),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .justify_between()
                    .items_center()
                    .gap_2()
                    .child(tabular(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_base()
                            .font_weight(FontWeight::BOLD)
                            .text_color(colors.fg)
                            .child(subtitle),
                    ))
                    .child(pl_pill(
                        fmt_signed_pct(t.profit_loss_rate_pct),
                        t.profit_loss_krw,
                        app.ui_prefs.market_color,
                        colors,
                    )),
            )
    };

    let right_col = Card::new()
        .header(
            CardHeader::new("트랙별 현황 · 적립금 배분")
                .description("목표 비중 대비 괴리율 및 신규 자금 배분 가이드")
                .action(
                    Badge::new(
                        a.contribution_guidance
                            .as_ref()
                            .map(|g| g.fx_regime.clone())
                            .unwrap_or_else(|| "배분 보류".to_string()),
                    )
                    .tone(Tone::Accent),
                ),
        )
        .child(track_summary_row(&a.track_a))
        .child(track_summary_row(&a.track_b))
        .child(
            sub_panel(colors)
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_between()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(colors.fg_muted)
                                .child("이번 달 권장 적립금 배분"),
                        )
                        .child(tabular(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(colors.fg)
                                .child(match &a.contribution_guidance {
                                    Some(g) => format!(
                                        "원화 {} · 달러 {}",
                                        fmt_krw(g.suggested_track_a_krw),
                                        fmt_krw(g.suggested_track_b_krw)
                                    ),
                                    None => UNKNOWN.to_string(),
                                }),
                        )),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(colors.fg_muted)
                        .child(match &a.contribution_guidance {
                            Some(g) => g.rationale.clone(),
                            None => format!(
                                "현금 잔액이 빠져 배분을 계산하지 않았습니다 ({}).",
                                a.data_quality
                                    .cash_withheld_reason()
                                    .unwrap_or_else(|| "현금 잔액 미확인".to_string())
                            ),
                        }),
                ),
        );

    let e_goto = entity.clone();
    let e_run = entity.clone();

    let briefing_actions = div()
        .flex()
        .flex_row()
        .gap_2()
        .child(
            Button::new("dash-open-strategy", "전체 전략 보기")
                .variant(ButtonVariant::Subtle)
                .size(ControlSize::Sm)
                .on_click(move |_, _, cx| {
                    e_goto.update(cx, |app, cx| {
                        app.open_strategy_horizon(StrategyHorizon::Daily, cx);
                    });
                }),
        )
        .child(
            Button::new("dash-run-daily", "일간 분석 실행")
                .primary()
                .size(ControlSize::Sm)
                .loading(app.is_analyzing)
                .on_click(move |_, _, cx| {
                    e_run.update(cx, |app, cx| {
                        app.navigate_to(ActivePage::Strategy, cx);
                        app.run_strategy_analysis(StrategyHorizon::Daily, cx);
                    });
                }),
        );

    div()
        .flex()
        .flex_col()
        .gap_4()
        .child(
            SimpleGrid::new("dash-overview-grid", px(440.0), px(16.0))
                .w_full()
                .child(render_portfolio_map_card(app, a, colors, entity))
                .child(right_col),
        )
        .child(
            Card::new()
                .header(
                    CardHeader::new("오늘의 AI 투자 브리핑")
                        .description("IPS 및 상위 전략과 연동된 일간 요약")
                        .action(briefing_actions),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(colors.fg_muted)
                        .child(daily_summary),
                ),
        )
}

fn render_allocation_tab(
    app: &PbaiApp,
    a: &PortfolioAnalytics,
    colors: &Palette,
    cx: &App,
) -> impl IntoElement {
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
    let cash_pct_f64 = a.total_cash_pct.and_then(|p| p.to_f64());
    let usd_fx_f64 = usd_fx_pct as f64;

    let gauges_card = Card::new()
        .header(
            CardHeader::new("핵심 리스크 게이지")
                .description("실질 USD 환노출 및 가용 현금 비중 다이얼")
                .action(Badge::new("실시간 스냅샷").tone(Tone::Neutral)),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .justify_around()
                .items_center()
                .gap_6()
                .py_2()
                .child(
                    Gauge::new(
                        "gauge-usd-fx",
                        "실질 USD 비중",
                        usd_fx_f64.clamp(0.0, 100.0),
                        0.0,
                        100.0,
                    )
                    .decimals(1)
                    .suffix("%"),
                )
                .child(
                    Gauge::new(
                        "gauge-cash",
                        if cash_pct_f64.is_some() { "가용 현금 비중" } else { "가용 현금 비중 · 확인 불가" },
                        cash_pct_f64.unwrap_or(0.0).clamp(0.0, 100.0),
                        0.0,
                        100.0,
                    )
                        .decimals(1)
                        .suffix("%"),
                ),
        );

    let ips_and_exposure_card = Card::new()
        .header(
            CardHeader::new("IPS 목표 대비 괴리 · 환율 노출")
                .description("트랙별 목표 비중 Bullet 차트 및 기초자산 지역 노출")
                .action(Badge::new("환헤지 구분 반영").tone(Tone::Info)),
        )
        .child(render_ips_bullets_content(app, a))
        .child(
            sub_panel(colors)
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.fg)
                        .child("실질 투자 지역 · 환율 노출"),
                )
                .child(exposure_row(
                    "글로벌(미국 등) 실질 비중",
                    fmt_pct(a.geography_exposure.global_underlying_pct),
                    global_geo_pct,
                    colors.chart[0],
                    cx,
                ))
                .child(exposure_row(
                    "한국 실질 비중",
                    fmt_pct(a.geography_exposure.kr_underlying_pct),
                    a.geography_exposure.kr_underlying_pct.to_f32().unwrap_or(0.0),
                    colors.chart[2],
                    cx,
                ))
                .child(exposure_row(
                    "실질 달러 환노출 (직접+언헤지)",
                    fmt_pct(a.currency_exposure.usd_fx_effective_pct),
                    usd_fx_pct,
                    colors.chart[4],
                    cx,
                )),
        );

    let track_a_pct = a.track_a.portfolio_weight_pct.to_f32().unwrap_or(0.0);
    let track_b_pct = a.track_b.portfolio_weight_pct.to_f32().unwrap_or(0.0);

    div()
        .flex()
        .flex_col()
        .gap_4()
        .child(gauges_card)
        .child(
            SimpleGrid::new("dash-alloc-grid", px(440.0), px(16.0))
                .w_full()
                .child(render_sunburst_card(a, colors))
                .child(ips_and_exposure_card),
        )
        .child(
            SimpleGrid::new("dash-track-grid", px(440.0), px(16.0))
                .w_full()
                .child(track_card(
                    &a.track_a,
                    track_a_pct,
                    colors.chart[1],
                    app.ui_prefs.market_color,
                    colors,
                    cx,
                ))
                .child(track_card(
                    &a.track_b,
                    track_b_pct,
                    colors.chart[0],
                    app.ui_prefs.market_color,
                    colors,
                    cx,
                )),
        )
}

fn render_performance_tab(
    app: &PbaiApp,
    a: &PortfolioAnalytics,
    colors: &Palette,
) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap_4()
        .child(render_snapshot_performance_card(app, colors))
        .child(render_pnl_waterfall_card(a, colors))
}

fn render_portfolio_map_card(
    app: &PbaiApp,
    a: &PortfolioAnalytics,
    colors: &Palette,
    entity: gpui::Entity<PbaiApp>,
) -> impl IntoElement {
    let e_mode = entity.clone();

    let positive_holdings: Vec<_> = a
        .holdings
        .iter()
        .filter(|h| h.evaluation_krw > Decimal::ZERO)
        .collect();

    let chart_el = if positive_holdings.is_empty() {
        div()
            .w_full()
            .h(px(280.0))
            .rounded(px(10.0))
            .bg(colors.sunken)
            .flex()
            .items_center()
            .justify_center()
            .text_sm()
            .text_color(colors.fg_muted)
            .child("표시할 보유 종목이 없어요.")
            .into_any_element()
    } else {
        match app.dashboard_map_mode {
            DashboardMapMode::Heatmap => {
                let mut hm = MarketHeatmap::new("dash-market-heatmap").full(0.15);
                if app.ui_prefs.market_color.is_red_up() {
                    hm = hm.red_up();
                }
                for h in &positive_holdings {
                    let weight = h.evaluation_krw.to_f64().unwrap_or(0.0);
                    let move_share = h.profit_loss_rate_pct.to_f64().unwrap_or(0.0) / 100.0;
                    if weight.is_finite() && weight > 0.0 && move_share.is_finite() {
                        hm = hm.tile(format!("{} {}", h.symbol, h.name), weight, move_share);
                    }
                }
                hm.w_full().h(px(280.0)).into_any_element()
            }
            DashboardMapMode::Treemap => {
                let mut tm =
                    Treemap::new("dash-weight-treemap").format(|v| format!("{v:.1}%"));
                for h in &positive_holdings {
                    let w = h.portfolio_weight_pct.to_f64().unwrap_or(0.0);
                    if w.is_finite() && w > 0.0 {
                        tm = tm.tile(format!("{} ({})", h.name, h.symbol), w);
                    }
                }
                let cash_pct = a.total_cash_pct.and_then(|p| p.to_f64()).unwrap_or(0.0);
                if cash_pct.is_finite() && cash_pct > 0.0 {
                    tm = tm.tile("현금성 자산", cash_pct);
                }
                tm.w_full().h(px(280.0)).into_any_element()
            }
        }
    };

    let mut top_chips = div().flex().flex_row().flex_wrap().gap_1();
    for (idx, h) in positive_holdings.iter().take(6).enumerate() {
        let sym = h.symbol.clone();
        let e_jump = entity.clone();
        top_chips = top_chips.child(
            Button::new(
                ("dash-map-jump", idx),
                format!("{} {}", h.name, fmt_signed_pct(h.profit_loss_rate_pct)),
            )
            .variant(ButtonVariant::Subtle)
            .size(ControlSize::Sm)
            .on_click(move |_, _, cx| {
                e_jump.update(cx, |app, cx| {
                    app.open_holding_drawer(sym.clone(), cx);
                });
            }),
        );
    }

    Card::new()
        .header(
            CardHeader::new("종목 비중 · 수익 맵")
                .description("종목 칩을 클릭하면 우측 퀵뷰 시트가 열립니다")
                .action(
                    SegmentedControl::new("dash-map-mode", app.dashboard_map_mode.as_str())
                        .size(ControlSize::Sm)
                        .segment(DashboardMapMode::Heatmap.as_str(), "수익 색상", None)
                        .segment(DashboardMapMode::Treemap.as_str(), "비중 맵", None)
                        .on_change(move |val, _, cx| {
                            let mode = if val.as_ref() == DashboardMapMode::Treemap.as_str() {
                                DashboardMapMode::Treemap
                            } else {
                                DashboardMapMode::Heatmap
                            };
                            e_mode.update(cx, |app, cx| {
                                app.dashboard_map_mode = mode;
                                cx.notify();
                            });
                        }),
                ),
        )
        .child(chart_el)
        .child(top_chips)
}

fn render_sunburst_card(a: &PortfolioAnalytics, colors: &Palette) -> impl IntoElement {
    let build_track_slice = |track: Track, label: &str, ta: &TrackAnalytics| -> Option<Slice> {
        let mut class_slices = Vec::new();
        for ac in &ta.asset_classes {
            if ac.asset_class.is_cash() {
                let cash_val = ac.value_krw.and_then(|v| v.to_f64()).unwrap_or(0.0);
                if cash_val.is_finite() && cash_val > 0.0 {
                    class_slices.push(Slice::new(ac.asset_class.label(), cash_val));
                }
                continue;
            }
            let children: Vec<Slice> = a
                .holdings
                .iter()
                .filter(|h| h.track == track && h.asset_class == ac.asset_class)
                .filter_map(|h| {
                    let v = h.evaluation_krw.to_f64().unwrap_or(0.0);
                    (v.is_finite() && v > 0.0).then(|| Slice::new(h.name.clone(), v))
                })
                .collect();
            let val = ac.value_krw.and_then(|v| v.to_f64()).unwrap_or(0.0);
            if !children.is_empty() {
                class_slices.push(Slice::new(ac.asset_class.label(), 0.0).children(children));
            } else if val.is_finite() && val > 0.0 {
                class_slices.push(Slice::new(ac.asset_class.label(), val));
            }
        }
        if class_slices.is_empty() {
            let total = ta.total_krw.to_f64().unwrap_or(0.0);
            (total.is_finite() && total > 0.0).then(|| Slice::new(label.to_string(), total))
        } else {
            Some(Slice::new(label.to_string(), 0.0).children(class_slices))
        }
    };

    let mut root_slices = Vec::new();
    if let Some(s) = build_track_slice(Track::KrwTrack, "원화 자산", &a.track_a) {
        root_slices.push(s);
    }
    if let Some(s) = build_track_slice(Track::UsdDirectTrack, "달러 자산", &a.track_b) {
        root_slices.push(s);
    }

    let sunburst_el = if root_slices.is_empty() {
        div()
            .w_full()
            .h(px(280.0))
            .rounded(px(10.0))
            .bg(colors.sunken)
            .flex()
            .items_center()
            .justify_center()
            .text_sm()
            .text_color(colors.fg_muted)
            .child("분해할 자산이 없어요.")
            .into_any_element()
    } else {
        Sunburst::new("dash-asset-sunburst", root_slices)
            .w_full()
            .h(px(280.0))
            .into_any_element()
    };

    Card::new()
        .header(
            CardHeader::new("자산 세부 구성")
                .description("마우스를 올리면 자산군과 종목 비중이 표시됩니다")
                .action(Badge::new("원화 · 달러").tone(Tone::Info)),
        )
        .child(sunburst_el)
        .child(tabular(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .justify_between()
                .gap_2()
                .text_xs()
                .text_color(colors.fg_muted)
                .child(format!(
                    "원화: {} ({})",
                    fmt_pct(a.track_a.portfolio_weight_pct),
                    fmt_krw(a.track_a.total_krw)
                ))
                .child(format!(
                    "달러: {} ({})",
                    fmt_pct(a.track_b.portfolio_weight_pct),
                    fmt_krw(a.track_b.total_krw)
                )),
        ))
}

fn safe_pct_bands(target: f64) -> [f64; 3] {
    let t = target.clamp(5.0, 90.0);
    let b0 = (t - 10.0).clamp(5.0, 75.0);
    let b1 = (t + 5.0).clamp(b0 + 5.0, 90.0);
    [b0, b1, 100.0]
}

fn render_ips_bullets_content(app: &PbaiApp, a: &PortfolioAnalytics) -> impl IntoElement {
    let val = |d: Decimal| d.to_f64().unwrap_or(0.0).clamp(0.0, 100.0);

    let ta_val = val(a.track_a.portfolio_weight_pct);
    let ta_tgt = val(app.ips.target_track_a_pct);
    let tb_val = val(a.track_b.portfolio_weight_pct);
    let tb_tgt = val(app.ips.target_track_b_pct);
    let cash_val = a.total_cash_pct.map(val).unwrap_or(0.0);
    let cash_tgt = val(app.ips.min_total_cash_pct);
    let fx_val = val(a.currency_exposure.usd_fx_effective_pct);

    let bullets = BulletChart::new("dash-ips-bullets")
        .format(|v| format!("{v:.1}%"))
        .bullet(Bullet::new("원화 자산 비중", ta_val, ta_tgt).bands(safe_pct_bands(ta_tgt)))
        .bullet(Bullet::new("달러 자산 비중", tb_val, tb_tgt).bands(safe_pct_bands(tb_tgt)))
        .bullet(
            Bullet::new(
                if a.total_cash_pct.is_some() { "현금 비중" } else { "현금 비중 · 확인 불가" },
                cash_val,
                cash_tgt,
            )
            .bands(safe_pct_bands(cash_tgt)),
        )
        .bullet(Bullet::new("실질 달러 노출", fx_val, tb_tgt).bands(safe_pct_bands(tb_tgt)))
        .w_full()
        .h(px(200.0));

    bullets
}

fn render_pnl_waterfall_card(a: &PortfolioAnalytics, colors: &Palette) -> impl IntoElement {
    let body = if a.holdings.is_empty() {
        div()
            .w_full()
            .h(px(230.0))
            .rounded(px(10.0))
            .bg(colors.sunken)
            .flex()
            .items_center()
            .justify_center()
            .text_sm()
            .text_color(colors.fg_muted)
            .child("수익 기여도를 계산할 종목이 없어요.")
            .into_any_element()
    } else {
        let mut sorted: Vec<_> = a.holdings.iter().collect();
        sorted.sort_by(|x, y| {
            y.profit_loss_krw
                .abs()
                .cmp(&x.profit_loss_krw.abs())
        });

        let mut wf = WaterfallChart::new("dash-pnl-waterfall");
        let mut rest_krw = Decimal::ZERO;
        for (idx, h) in sorted.iter().enumerate() {
            if idx < 6 {
                let manwon = h.profit_loss_krw.to_f64().unwrap_or(0.0) / 10_000.0;
                if manwon.is_finite() {
                    wf = wf.step(h.symbol.clone(), manwon);
                }
            } else {
                rest_krw += h.profit_loss_krw;
            }
        }
        if sorted.len() > 6 {
            let rest_manwon = rest_krw.to_f64().unwrap_or(0.0) / 10_000.0;
            if rest_manwon.is_finite() && rest_manwon.abs() > 0.01 {
                wf = wf.step("기타 종목", rest_manwon);
            }
        }
        wf = wf.total("전체 손익");
        wf.w_full().h(px(230.0)).into_any_element()
    };

    Card::new()
        .header(
            CardHeader::new("종목별 수익 기여")
                .description("전체 포트폴리오 손익에 대한 종목별 기여도")
                .action(Badge::new("단위: 만원").tone(Tone::Neutral)),
        )
        .child(body)
}

/// " [추정: …]" after a USD/KRW figure that did not come from a fetched rate, as the CLI prints it.
fn fx_estimate_note(a: &PortfolioAnalytics) -> String {
    if a.data_quality.fx_source.is_fetched() {
        String::new()
    } else {
        format!(" [추정: {}]", a.data_quality.fx_source.label_ko())
    }
}

/// Total value of a snapshot, or `None` when a cash balance is missing (a partial sum would read
/// as a drop in the performance line).
fn snapshot_total_krw_f64(snap: &PortfolioSnapshot) -> Option<f64> {
    let fx = if snap.fx_usd_krw > Decimal::ZERO {
        snap.fx_usd_krw
    } else {
        Decimal::from(1400)
    };
    let mut total = snap.cash_for(Currency::Krw)? + snap.cash_for(Currency::Usd)? * fx;
    for h in &snap.holdings {
        total += match h.currency {
            Currency::Krw => h.evaluation_amount,
            Currency::Usd => h.evaluation_amount * fx,
        };
    }
    total.to_f64()
}

fn render_snapshot_performance_card(app: &PbaiApp, colors: &Palette) -> impl IntoElement {
    let mut points: Vec<(String, f64)> = app
        .snapshot_history
        .iter()
        .rev()
        .filter_map(|s| {
            let v = snapshot_total_krw_f64(s)?;
            if v.is_finite() && v > 0.0 {
                let label = s.captured_at.format("%m/%d %H:%M").to_string();
                Some((label, v))
            } else {
                None
            }
        })
        .collect();

    if points.len() > 30 {
        points = points.split_off(points.len() - 30);
    }

    let count = points.len();
    let content = if count >= 2 && points[0].1 > 0.0 {
        let labels: Vec<String> = points.iter().map(|(l, _)| l.clone()).collect();
        let equity: Vec<f64> = points.iter().map(|(_, v)| *v).collect();
        div()
            .w_full()
            .min_h(px(240.0))
            .child(PerformanceChart::new("dash-equity-perf", labels, equity))
            .into_any_element()
    } else {
        sub_panel(colors)
            .p_4()
            .child(
                div()
                    .text_sm()
                    .text_color(colors.fg_muted)
                    .child(format!(
                        "현재 기록 {count}건 — [새로고침] 기록이 2번 이상 쌓이면 자산 변화와 고점 대비 하락폭이 자동으로 그려져요."
                    )),
            )
            .into_any_element()
    };

    Card::new()
        .header(
            CardHeader::new("자산 변화 추이 · 하락폭")
                .description("새로고침 시점마다 스냅샷이 누적되어 자산 곡선과 낙폭을 표시합니다")
                .action(Badge::new(format!("기록 {count}건")).tone(Tone::Neutral)),
        )
        .child(content)
}

fn track_card(
    t: &TrackAnalytics,
    weight_f32: f32,
    bar_color: gpui::Hsla,
    market_mode: pbai_core::MarketColorMode,
    colors: &Palette,
    cx: &App,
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

    let mut box_el = Card::new()
        .header(
            CardHeader::new(t.track.label()).action(
                Badge::new(format!("차이 {}p", fmt_signed_pct(t.drift_pct))).tone(drift_tone),
            ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(tabular(
                    div()
                        .text_lg()
                        .font_weight(FontWeight::BOLD)
                        .text_color(colors.fg)
                        .truncate()
                        .child(subtitle),
                ))
                .child(tabular(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(market_pl_color(t.profit_loss_krw, market_mode, colors))
                        .child(format!(
                            "현재 수익 {} ({})",
                            fmt_krw(t.profit_loss_krw),
                            fmt_signed_pct(t.profit_loss_rate_pct)
                        )),
                )),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(tabular(
                    div()
                        .flex()
                        .flex_row()
                        .justify_between()
                        .text_xs()
                        .text_color(colors.fg_muted)
                        .child(format!("현재 비중 {}", fmt_pct(t.portfolio_weight_pct)))
                        .child(format!("목표 {}", fmt_pct(t.target_weight_pct))),
                ))
                .child(ratio_bar(weight_f32, bar_color, cx)),
        );

    for ac in &t.asset_classes {
        box_el = box_el.child(
            sub_panel(colors)
                .flex_row()
                .justify_between()
                .items_center()
                .px_2p5()
                .py_1p5()
                .text_xs()
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_color(colors.fg)
                        .child(ac.asset_class.label()),
                )
                .child(tabular(
                    div()
                        .flex_none()
                        .text_color(colors.fg_muted)
                        .child(format!(
                            "{} · {} (목표 {})",
                            fmt_opt_krw(ac.value_krw),
                            fmt_opt_pct(ac.track_weight_pct),
                            fmt_pct(ac.target_track_weight_pct)
                        )),
                )),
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
                .gap_2()
                .text_xs()
                .child(div().min_w_0().truncate().text_color(colors.fg).child(label))
                .child(tabular(
                    div()
                        .flex_none()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.fg)
                        .child(pct_text),
                )),
        )
        .child(ratio_bar(pct_f32, bar_color, cx))
}

#[allow(dead_code)]
fn _use_ac(_: &AssetClass) {}
