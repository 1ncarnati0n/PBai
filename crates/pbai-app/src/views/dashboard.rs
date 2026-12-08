use ely_gpui_component::{
    buttons::{Button, ButtonVariant, SegmentedControl},
    charts::{Bullet, BulletChart, Slice, Sunburst, Treemap, WaterfallChart},
    data_display::{Badge, Tone},
    finance::{MarketHeatmap, PerformanceChart},
    primitives::IconName,
    theme::{ActiveTheme, ControlSize, Palette},
};
use gpui::{Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, px};
use pbai_core::{
    AssetClass, Currency, PortfolioAnalytics, PortfolioSnapshot, StrategyHorizon, Track,
    TrackAnalytics,
};
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;

use crate::format::{fmt_krw, fmt_pct, fmt_signed_pct, fmt_usd};
use crate::state::{ActivePage, DashboardMapMode, PbaiApp};
use crate::views::{card, market_pl_color, market_pl_tone, ratio_bar};

pub fn render_dashboard(app: &PbaiApp, cx: &mut Context<PbaiApp>) -> impl IntoElement {
    let colors = cx.theme().colors.clone();
    let mono = cx.theme().mono_family.clone();
    let entity = cx.entity();

    let Some(a) = &app.analytics else {
        return div().flex().flex_col().gap_4().child(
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
                        .child(
                            "우측 상단 [계좌 새로고침] 버튼을 눌러 토스증권 또는 MOCK 데이터를 조회하세요.",
                        ),
                ),
        );
    };

    let total_pl_color = market_pl_color(
        a.total_profit_loss_krw,
        app.ui_prefs.market_color,
        &colors,
    );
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

    let total_subtitle = if let Some(chg) = &a.period_change {
        format!(
            "{} · 직전 대비 {} ({})",
            fmt_usd(a.total_usd_equivalent),
            fmt_krw(chg.delta_krw),
            fmt_signed_pct(chg.delta_pct)
        )
    } else {
        format!("{} · 환율 {}원", fmt_usd(a.total_usd_equivalent), a.fx_usd_krw)
    };

    let daily_summary = app
        .reports_by_horizon
        .get(&StrategyHorizon::Daily)
        .map(|r| format!("[{}] {}", r.period_key, r.summary))
        .unwrap_or_else(|| {
            "아직 생성된 일간 전략 리포트가 없습니다. 전략 센터에서 [Claude 분석 실행]을 눌러 오늘의 브리핑을 생성하세요."
                .to_string()
        });

    let mut root = div()
        .flex()
        .flex_col()
        .gap_4()
        // 1. KPI Strip
        .child(
            div()
                .flex()
                .flex_row()
                .gap_3()
                .child(kpi_box(
                    "총 평가자산 (원/달러 통합)",
                    fmt_krw(a.total_krw),
                    total_subtitle,
                    colors.fg,
                    &mono,
                    &colors,
                ))
                .child(kpi_box(
                    "총 평가손익 / 수익률",
                    fmt_krw(a.total_profit_loss_krw),
                    fmt_signed_pct(a.total_profit_loss_rate_pct),
                    total_pl_color,
                    &mono,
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
                    &mono,
                    &colors,
                ))
                .child(kpi_box(
                    "총 현금성 자산",
                    fmt_krw(a.total_cash_krw),
                    format!(
                        "비중 {} (최소 권고 {}%)",
                        fmt_pct(a.total_cash_pct),
                        app.ips.min_total_cash_pct
                    ),
                    colors.chart[1],
                    &mono,
                    &colors,
                )),
        )
        // 2. Bento Row 1: Portfolio Heatmap / Treemap (Left 58%) + Sunburst Breakdown (Right 42%)
        .child(
            div()
                .flex()
                .flex_row()
                .gap_4()
                .child(render_portfolio_map_card(app, a, &colors, entity.clone()))
                .child(render_sunburst_card(a, &colors)),
        )
        // 3. Bento Row 2: IPS Drift BulletChart (Left) + Holding PnL Waterfall (Right)
        .child(
            div()
                .flex()
                .flex_row()
                .gap_4()
                .child(render_ips_bullet_card(app, a, &colors))
                .child(render_pnl_waterfall_card(app, a, &colors)),
        )
        // 4. Snapshot Performance Curve & Drawdown
        .child(render_snapshot_performance_card(app, &colors))
        // 5. Two-Track Side-by-Side Details
        .child(
            div()
                .flex()
                .flex_row()
                .gap_4()
                .child(track_card(
                    &a.track_a,
                    track_a_pct,
                    colors.chart[1],
                    app.ui_prefs.market_color,
                    &mono,
                    &colors,
                    cx,
                ))
                .child(track_card(
                    &a.track_b,
                    track_b_pct,
                    colors.chart[0],
                    app.ui_prefs.market_color,
                    &mono,
                    &colors,
                    cx,
                )),
        )
        // 6. Geography / FX exposure + Contribution Guidance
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
                                                .font_family(mono.clone())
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
                                                .font_family(mono.clone())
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
    let entity_run = entity;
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
            .rounded(px(8.0))
            .bg(colors.sunken)
            .flex()
            .items_center()
            .justify_center()
            .text_sm()
            .text_color(colors.fg_muted)
            .child("표시할 보유 종목 평가금액이 없습니다.")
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
                let cash_pct = a.total_cash_pct.to_f64().unwrap_or(0.0);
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
                format!("{} {}", h.symbol, fmt_signed_pct(h.profit_loss_rate_pct)),
            )
            .icon(IconName::ChartCandlestick)
            .variant(ButtonVariant::Ghost)
            .size(ControlSize::Sm)
            .on_click(move |_, _, cx| {
                e_jump.update(cx, |app, cx| {
                    app.open_symbol_in_charts(sym.clone(), cx);
                });
            }),
        );
    }

    card(colors)
        .flex_1()
        .min_w(px(420.0))
        .child(
            div()
                .flex()
                .flex_row()
                .justify_between()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .child(
                            div()
                                .text_base()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(colors.fg)
                                .child("포트폴리오 비중 · 수익률 맵"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(colors.fg_muted)
                                .child(format!(
                                    "타일 크기=평가금액 · 색상={} (하단 종목 클릭 시 차트 터미널 이동)",
                                    app.ui_prefs.market_color.short_label_ko()
                                )),
                        ),
                )
                .child(
                    SegmentedControl::new("dash-map-mode", app.dashboard_map_mode.as_str())
                        .size(ControlSize::Sm)
                        .segment(DashboardMapMode::Heatmap.as_str(), "수익률 히트맵", None)
                        .segment(DashboardMapMode::Treemap.as_str(), "비중 트리맵", None)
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
                let cash_val = ac.value_krw.to_f64().unwrap_or(0.0);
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
            let val = ac.value_krw.to_f64().unwrap_or(0.0);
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
    if let Some(s) = build_track_slice(Track::KrwTrack, "Track A (원화)", &a.track_a) {
        root_slices.push(s);
    }
    if let Some(s) = build_track_slice(Track::UsdDirectTrack, "Track B (달러)", &a.track_b) {
        root_slices.push(s);
    }

    let sunburst_el = if root_slices.is_empty() {
        div()
            .w_full()
            .h(px(280.0))
            .rounded(px(8.0))
            .bg(colors.sunken)
            .flex()
            .items_center()
            .justify_center()
            .text_sm()
            .text_color(colors.fg_muted)
            .child("계층 분해할 자산이 없습니다.")
            .into_any_element()
    } else {
        Sunburst::new("dash-asset-sunburst", root_slices)
            .w_full()
            .h(px(280.0))
            .into_any_element()
    };

    card(colors)
        .w(px(420.0))
        .flex_none()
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
                        .gap_0p5()
                        .child(
                            div()
                                .text_base()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(colors.fg)
                                .child("계층형 자산 분해 (Sunburst)"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(colors.fg_muted)
                                .child("호버 시 2-Track › 자산군 › 종목 경로와 비중 확인"),
                        ),
                )
                .child(Badge::new("2-Track").tone(Tone::Info)),
        )
        .child(sunburst_el)
        .child(
            div()
                .flex()
                .flex_row()
                .justify_between()
                .text_xs()
                .text_color(colors.fg_muted)
                .child(format!(
                    "Track A: {} ({})",
                    fmt_pct(a.track_a.portfolio_weight_pct),
                    fmt_krw(a.track_a.total_krw)
                ))
                .child(format!(
                    "Track B: {} ({})",
                    fmt_pct(a.track_b.portfolio_weight_pct),
                    fmt_krw(a.track_b.total_krw)
                )),
        )
}

fn safe_pct_bands(target: f64) -> [f64; 3] {
    let t = target.clamp(5.0, 90.0);
    let b0 = (t - 10.0).clamp(5.0, 75.0);
    let b1 = (t + 5.0).clamp(b0 + 5.0, 90.0);
    [b0, b1, 100.0]
}

fn render_ips_bullet_card(
    app: &PbaiApp,
    a: &PortfolioAnalytics,
    colors: &Palette,
) -> impl IntoElement {
    let val = |d: Decimal| d.to_f64().unwrap_or(0.0).clamp(0.0, 100.0);

    let ta_val = val(a.track_a.portfolio_weight_pct);
    let ta_tgt = val(app.ips.target_track_a_pct);
    let tb_val = val(a.track_b.portfolio_weight_pct);
    let tb_tgt = val(app.ips.target_track_b_pct);
    let cash_val = val(a.total_cash_pct);
    let cash_tgt = val(app.ips.min_total_cash_pct);
    let fx_val = val(a.currency_exposure.usd_fx_effective_pct);

    let bullets = BulletChart::new("dash-ips-bullets")
        .format(|v| format!("{v:.1}%"))
        .bullet(
            Bullet::new("Track A 비중", ta_val, ta_tgt).bands(safe_pct_bands(ta_tgt)),
        )
        .bullet(
            Bullet::new("Track B 비중", tb_val, tb_tgt).bands(safe_pct_bands(tb_tgt)),
        )
        .bullet(
            Bullet::new("총 현금 비중", cash_val, cash_tgt).bands(safe_pct_bands(cash_tgt)),
        )
        .bullet(
            Bullet::new("달러 실질 환노출", fx_val, tb_tgt).bands(safe_pct_bands(tb_tgt)),
        )
        .w_full()
        .h(px(220.0));

    card(colors)
        .flex_1()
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
                        .gap_0p5()
                        .child(
                            div()
                                .text_base()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(colors.fg)
                                .child("IPS 목표 대비 비중 드리프트"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(colors.fg_muted)
                                .child("진한 막대=현재 비중 · 세로 마크=IPS 목표치 · 배경=허용 밴드"),
                        ),
                )
                .child(Badge::new("IPS Benchmark").tone(Tone::Neutral)),
        )
        .child(bullets)
}

fn render_pnl_waterfall_card(
    app: &PbaiApp,
    a: &PortfolioAnalytics,
    colors: &Palette,
) -> impl IntoElement {
    let body = if a.holdings.is_empty() {
        div()
            .w_full()
            .h(px(220.0))
            .rounded(px(8.0))
            .bg(colors.sunken)
            .flex()
            .items_center()
            .justify_center()
            .text_sm()
            .text_color(colors.fg_muted)
            .child("손익 기여도를 계산할 보유 종목이 없습니다.")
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
        wf = wf.total("총 손익");
        wf.w_full().h(px(220.0)).into_any_element()
    };

    let pl_tone = market_pl_tone(a.total_profit_loss_krw, app.ui_prefs.market_color);

    card(colors)
        .flex_1()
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
                        .gap_0p5()
                        .child(
                            div()
                                .text_base()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(colors.fg)
                                .child("종목별 평가손익 기여도 (Waterfall)"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(colors.fg_muted)
                                .child("상위 6개 종목 + 기타 종목의 누적 평가손익 합산 기여"),
                        ),
                )
                .child(Badge::new("단위: 만원").tone(pl_tone)),
        )
        .child(body)
}

fn snapshot_total_krw_f64(snap: &PortfolioSnapshot) -> f64 {
    let fx = if snap.fx_usd_krw > Decimal::ZERO {
        snap.fx_usd_krw
    } else {
        Decimal::from(1400)
    };
    let mut total = snap.cash_for(Currency::Krw) + snap.cash_for(Currency::Usd) * fx;
    for h in &snap.holdings {
        total += match h.currency {
            Currency::Krw => h.evaluation_amount,
            Currency::Usd => h.evaluation_amount * fx,
        };
    }
    total.to_f64().unwrap_or(0.0)
}

fn render_snapshot_performance_card(app: &PbaiApp, colors: &Palette) -> impl IntoElement {
    let mut points: Vec<(String, f64)> = app
        .snapshot_history
        .iter()
        .rev() // oldest first
        .filter_map(|s| {
            let v = snapshot_total_krw_f64(s);
            if v.is_finite() && v > 0.0 {
                let label = s.captured_at.format("%m/%d %H:%M").to_string();
                Some((label, v))
            } else {
                None
            }
        })
        .collect();

    // Limit to last 30 points for clean axis ticks
    if points.len() > 30 {
        points = points.split_off(points.len() - 30);
    }

    let count = points.len();
    let content = if count >= 2 && points[0].1 > 0.0 {
        let labels: Vec<String> = points.iter().map(|(l, _)| l.clone()).collect();
        let equity: Vec<f64> = points.iter().map(|(_, v)| *v).collect();
        div()
            .w_full()
            .child(PerformanceChart::new("dash-equity-perf", labels, equity))
            .into_any_element()
    } else {
        div()
            .p_4()
            .rounded(px(8.0))
            .bg(colors.sunken)
            .text_sm()
            .text_color(colors.fg_muted)
            .child(format!(
                "누적 스냅샷 {count}건 — 우측 상단 [계좌 새로고침]이 2회 이상 누적되면 자산 성장 곡선(Growth)과 낙폭(Underwater Drawdown)이 자동으로 그려집니다."
            ))
            .into_any_element()
    };

    card(colors)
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
                        .gap_0p5()
                        .child(
                            div()
                                .text_base()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(colors.fg)
                                .child("누적 자산 추이 · 고점 대비 낙폭 (Drawdown)"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(colors.fg_muted)
                                .child("SQLite에 저장된 계좌 스냅샷 시계열 기반"),
                        ),
                )
                .child(Badge::new(format!("스냅샷 {count}건")).tone(Tone::Neutral)),
        )
        .child(content)
}

fn kpi_box(
    title: &'static str,
    value: String,
    subtitle: String,
    value_color: gpui::Hsla,
    mono: &SharedString,
    colors: &Palette,
) -> impl IntoElement {
    card(colors)
        .flex_1()
        .gap_1()
        .child(div().text_xs().text_color(colors.fg_muted).child(title))
        .child(
            div()
                .text_xl()
                .font_family(mono.clone())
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
    market_mode: pbai_core::MarketColorMode,
    mono: &SharedString,
    colors: &Palette,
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
                    Badge::new(format!("괴리 {}p", fmt_signed_pct(t.drift_pct))).tone(drift_tone),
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
                        .font_family(mono.clone())
                        .font_weight(FontWeight::BOLD)
                        .text_color(colors.fg)
                        .child(subtitle),
                )
                .child(
                    div()
                        .text_sm()
                        .font_family(mono.clone())
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(market_pl_color(t.profit_loss_krw, market_mode, colors))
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

#[allow(dead_code)]
fn _use_ac(_: &AssetClass) {}
