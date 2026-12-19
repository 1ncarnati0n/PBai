use ely_gpui_component::{
    buttons::{Button, ButtonVariant, SegmentedControl},
    data_display::{Badge, KpiCard, Statistic, Tone},
    finance::PerformanceChart,
    forms::{Choice, Input, Switch},
    layout::{Card, CardHeader, SimpleGrid},
    navigation::Tabs,
    primitives::IconName,
    tables::{Cell, Column, DataTable, Row},
    theme::{ActiveTheme, ControlSize, Palette, Radius},
    typography::tabular,
};
use gpui::{
    App, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, px, rems,
};
use pbai_core::{
    BacktestResult, Currency, PortfolioQuantReport, RebalanceMode, RebalanceSchedule,
    RebalanceSide, Track,
};
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;

use crate::format::{fmt_krw, fmt_signed_pct, fmt_usd};
use crate::state::{PbaiApp, QuantLabTab};
use crate::views::sub_panel;

pub fn render_quant_lab(app: &PbaiApp, cx: &mut Context<PbaiApp>) -> impl IntoElement {
    let colors = cx.theme().colors.clone();
    let entity = cx.entity();

    let e_tab = entity.clone();
    let e_sync = entity.clone();
    let sync_disabled = app.is_fetching_all_candles || app.analytics.is_none();

    let header_bar = div()
        .flex()
        .flex_row()
        .flex_wrap()
        .justify_between()
        .items_center()
        .gap_3()
        .child(
            Tabs::new(
                "quant-lab-tabs",
                [
                    Choice::new(QuantLabTab::RiskMatrix.as_str(), "리스크 · 상관계수")
                        .icon(IconName::Shield),
                    Choice::new(QuantLabTab::Rebalance.as_str(), "Cash-First 리밸런싱")
                        .icon(IconName::SlidersHorizontal),
                    Choice::new(QuantLabTab::Backtest.as_str(), "백테스트 랩")
                        .icon(IconName::TrendingUp),
                    Choice::new(QuantLabTab::Watchlist.as_str(), "관심 종목")
                        .icon(IconName::Eye),
                ],
                app.quant_lab_tab.as_str(),
            )
            .on_change(move |val, _, cx| {
                let next = QuantLabTab::from_str_lossy(val.as_ref());
                e_tab.update(cx, |app, cx| {
                    app.quant_lab_tab = next;
                    cx.notify();
                });
            }),
        )
        .child(
            div()
                .flex_none()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .child(
                    Badge::new(format!("일봉 캐시 {}종", app.candles_cache.len()))
                        .tone(Tone::Neutral),
                )
                .child(
                    Button::new("quant-sync-all-candles", "전 종목 일봉 동기화 (120봉)")
                        .icon(IconName::RefreshCw)
                        .variant(ButtonVariant::Secondary)
                        .size(ControlSize::Sm)
                        .loading(app.is_fetching_all_candles)
                        .disabled(sync_disabled)
                        .on_click(move |_, _, cx| {
                            e_sync.update(cx, |app, cx| app.fetch_all_holding_candles(120, cx));
                        }),
                ),
        );

    let body = match app.quant_lab_tab {
        QuantLabTab::RiskMatrix => render_risk_tab(app, &colors, entity, cx).into_any_element(),
        QuantLabTab::Rebalance => render_rebalance_tab(app, &colors, entity, cx).into_any_element(),
        QuantLabTab::Backtest => render_backtest_tab(app, &colors, entity).into_any_element(),
        QuantLabTab::Watchlist => render_watchlist_tab(app, &colors, entity).into_any_element(),
    };

    div().flex().flex_col().gap_4().child(header_bar).child(body)
}

fn render_risk_tab(
    app: &PbaiApp,
    colors: &Palette,
    entity: gpui::Entity<PbaiApp>,
    cx: &App,
) -> impl IntoElement {
    let Some(quant) = &app.quant_report else {
        return div().child(
            Card::new().header(
                CardHeader::new("포트폴리오 스냅샷 대기 중")
                    .description("우측 상단 [새로고침]을 실행하면 정량 리스크 및 상관계수 분석이 활성화됩니다."),
            ),
        );
    };

    if quant.aligned_days < 2 {
        let e_fetch = entity;
        return div().flex().flex_col().gap_4().child(
            Card::new()
                .header(
                    CardHeader::new("공통 거래일 일봉 데이터가 부족합니다")
                        .description("Sharpe · MDD · 95% VaR/CVaR · N×N 상관계수 행렬을 계산하려면 보유 종목의 일봉 데이터를 먼저 불러와야 합니다.")
                        .action(
                            Button::new("risk-empty-sync-candles", "전 종목 일봉 불러오기")
                                .icon(IconName::RefreshCw)
                                .primary()
                                .size(ControlSize::Sm)
                                .loading(app.is_fetching_all_candles)
                                .disabled(app.is_fetching_all_candles)
                                .on_click(move |_, _, cx| {
                                    e_fetch.update(cx, |app, cx| app.fetch_all_holding_candles(120, cx));
                                }),
                        ),
                )
                .child(tabular(
                    div()
                        .text_sm()
                        .text_color(colors.fg_muted)
                        .child(format!(
                            "현재 HHI 집중도 {} · 유효 보유 종목수(Effective N) {}",
                            quant.herfindahl_hhi, quant.effective_num_positions
                        )),
                )),
        );
    }

    let kpi_strip = SimpleGrid::new("quant-risk-kpi-grid", px(220.0), px(16.0))
        .w_full()
        .child(
            KpiCard::new(
                Statistic::new(
                    "q-kpi-sharpe",
                    "Sharpe 비율",
                    quant.sharpe_ratio.to_f64().unwrap_or(0.0),
                )
                .decimals(2),
            )
            .icon(IconName::TrendingUp)
            .caption(format!(
                "Sortino {} · Calmar {}",
                quant.sortino_ratio, quant.calmar_ratio
            )),
        )
        .child(
            KpiCard::new(
                Statistic::new(
                    "q-kpi-mdd",
                    "최대 낙폭 (MDD)",
                    -quant.max_drawdown_pct.to_f64().unwrap_or(0.0),
                )
                .decimals(2)
                .suffix("%"),
            )
            .icon(IconName::Shield)
            .caption(format!(
                "연수익 {}% · 연변동성 {}%",
                quant.annualized_return_pct, quant.annualized_volatility_pct
            )),
        )
        .child(
            KpiCard::new(
                Statistic::new(
                    "q-kpi-var",
                    "일간 95% VaR",
                    quant.var_95_daily_pct.to_f64().unwrap_or(0.0),
                )
                .decimals(2)
                .suffix("%"),
            )
            .icon(IconName::DollarSign)
            .caption(format!(
                "-{} · CVaR -{}% (-{})",
                fmt_krw(quant.var_95_daily_krw),
                quant.cvar_95_daily_pct,
                fmt_krw(quant.cvar_95_daily_krw)
            )),
        )
        .child(
            KpiCard::new(
                Statistic::new(
                    "q-kpi-dr",
                    "분산 비율 (DR)",
                    quant.diversification_ratio.to_f64().unwrap_or(1.0),
                )
                .decimals(2),
            )
            .icon(IconName::SlidersHorizontal)
            .caption(format!(
                "Effective N {} · HHI {} · {}거래일",
                quant.effective_num_positions, quant.herfindahl_hhi, quant.aligned_days
            )),
        );

    let warnings_card = Card::new()
        .header(
            CardHeader::new("정량 리스크 경보 · 진단")
                .description("상관 집중도(≥0.85), 단일 종목 편중 및 변동성 경고")
                .action(if quant.warnings.is_empty() {
                    Badge::new("이상 없음").tone(Tone::Success)
                } else {
                    Badge::new(format!("경고 {}건", quant.warnings.len())).tone(Tone::Warning)
                }),
        )
        .child(if quant.warnings.is_empty() {
            sub_panel(colors)
                .child(
                    div()
                        .text_sm()
                        .text_color(colors.fg_muted)
                        .child("포트폴리오 분산도와 상관 구조가 양호합니다."),
                )
                .into_any_element()
        } else {
            let mut list = div().flex().flex_col().gap_1p5();
            for w in &quant.warnings {
                list = list.child(
                    div()
                        .px_3()
                        .py_2()
                        .rounded(px(6.0))
                        .bg(colors.warning_subtle)
                        .border_1()
                        .border_color(colors.warning.opacity(0.4))
                        .text_xs()
                        .text_color(colors.fg)
                        .child(format!("• {w}")),
                );
            }
            list.into_any_element()
        });

    let corr_card = render_correlation_matrix_card(quant, colors, cx);
    let assets_card = render_asset_risk_table(quant, entity, cx);

    div()
        .flex()
        .flex_col()
        .gap_4()
        .child(kpi_strip)
        .child(warnings_card)
        .child(corr_card)
        .child(assets_card)
}

fn render_correlation_matrix_card(
    quant: &PortfolioQuantReport,
    colors: &Palette,
    cx: &App,
) -> impl IntoElement {
    let corr = &quant.correlation;
    let avg_badge = Badge::new(format!("평균 상관 {}", corr.avg_pairwise_correlation))
        .tone(Tone::Neutral);
    let hi_desc = corr
        .highest_pair
        .as_ref()
        .map(|(a, b, v)| format!("최고 상관: {a}↔{b} ({v})"))
        .unwrap_or_else(|| "상관 쌍 없음".to_string());

    if corr.symbols.is_empty() {
        return Card::new().header(CardHeader::new("N×N 수익률 상관계수 행렬")).child(
            div()
                .text_sm()
                .text_color(colors.fg_muted)
                .child("상관계수를 계산할 종목이 없습니다."),
        );
    }

    let name_col_w = px(88.0);
    let cell_w = px(64.0);
    let radius_sm = cx.theme().radius(Radius::Sm);

    let mut header_row = div()
        .flex()
        .flex_row()
        .items_center()
        .gap_1()
        .child(div().w(name_col_w).flex_none());
    for sym in &corr.symbols {
        header_row = header_row.child(
            div()
                .w(cell_w)
                .flex_none()
                .text_center()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.fg_muted)
                .truncate()
                .child(sym.clone()),
        );
    }

    let mut matrix_col = div().flex().flex_col().gap_1().child(header_row);
    for (r_idx, row_sym) in corr.symbols.iter().enumerate() {
        let mut row_el = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_1()
            .child(
                div()
                    .w(name_col_w)
                    .flex_none()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(colors.fg)
                    .truncate()
                    .child(row_sym.clone()),
            );

        if let Some(vals) = corr.matrix.get(r_idx) {
            for (c_idx, val_dec) in vals.iter().enumerate() {
                let v = val_dec.to_f64().unwrap_or(0.0);
                let (bg, fg) = if r_idx == c_idx {
                    (colors.sunken, colors.fg_muted)
                } else if v >= 0.85 {
                    (colors.danger_subtle, colors.danger)
                } else if v >= 0.50 {
                    (colors.warning_subtle, colors.warning)
                } else if v <= 0.10 {
                    (colors.info_subtle, colors.info)
                } else {
                    (colors.bg, colors.fg)
                };
                row_el = row_el.child(tabular(
                    div()
                        .w(cell_w)
                        .h(px(28.0))
                        .flex_none()
                        .rounded(radius_sm)
                        .border_1()
                        .border_color(colors.border.opacity(0.6))
                        .bg(bg)
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_xs()
                        .font_weight(if r_idx == c_idx {
                            FontWeight::NORMAL
                        } else {
                            FontWeight::MEDIUM
                        })
                        .text_color(fg)
                        .child(format!("{v:.2}")),
                ));
            }
        }
        matrix_col = matrix_col.child(row_el);
    }

    Card::new()
        .header(
            CardHeader::new("종목 간 N×N 수익률 상관계수 히트맵")
                .description(format!(
                    "{hi_desc} · 빨강(≥0.85 고상관) · 노랑(≥0.50) · 파랑(≤0.10 분산)"
                ))
                .action(avg_badge),
        )
        .child(
            div()
                .id("corr-matrix-scroll")
                .w_full()
                .overflow_x_scroll()
                .pb_1()
                .child(matrix_col),
        )
}

fn render_asset_risk_table(
    quant: &PortfolioQuantReport,
    entity: gpui::Entity<PbaiApp>,
    cx: &App,
) -> impl IntoElement {
    let columns = vec![
        Column::new("name", "종목").width(rems(13.0)),
        Column::new("weight", "비중").width(rems(5.5)).end().decimals(2).suffix("%"),
        Column::new("ret", "연수익률").width(rems(6.5)).end().decimals(2).suffix("%"),
        Column::new("vol", "연변동성").width(rems(6.5)).end().decimals(2).suffix("%"),
        Column::new("sharpe", "Sharpe").width(rems(5.5)).end().decimals(2),
        Column::new("mdd", "MDD").width(rems(5.5)).end().decimals(2).suffix("%"),
        Column::new("var95", "95% VaR").width(rems(6.0)).end().decimals(2).suffix("%"),
    ];

    let rows: Vec<Row> = quant
        .assets
        .iter()
        .map(|m| {
            Row::new(
                m.symbol.clone(),
                [
                    Cell::Text(format!("{} ({})", m.name, m.symbol).into()),
                    Cell::Number(m.weight_pct.to_f64().unwrap_or(0.0)),
                    Cell::Number(m.annualized_return_pct.to_f64().unwrap_or(0.0)),
                    Cell::Number(m.annualized_volatility_pct.to_f64().unwrap_or(0.0)),
                    Cell::Number(m.sharpe_ratio.to_f64().unwrap_or(0.0)),
                    Cell::Number(-m.max_drawdown_pct.to_f64().unwrap_or(0.0)),
                    Cell::Number(m.var_95_daily_pct.to_f64().unwrap_or(0.0)),
                ],
            )
        })
        .collect();

    let table = DataTable::new("quant-asset-risk-table", columns)
        .rows(rows)
        .density(cx.theme().density)
        .on_select(move |keys, _, cx| {
            if let Some(sym) = keys.first() {
                let s = sym.to_string();
                entity.update(cx, |app, cx| app.open_holding_drawer(s, cx));
            }
        });

    Card::new()
        .header(
            CardHeader::new(format!("종목별 정량 리스크 분해 ({}종)", quant.assets.len()))
                .description("행을 클릭하면 해당 종목의 상세 퀵뷰 시트가 열립니다"),
        )
        .child(table)
}

fn render_rebalance_tab(
    app: &PbaiApp,
    colors: &Palette,
    entity: gpui::Entity<PbaiApp>,
    cx: &App,
) -> impl IntoElement {
    let Some(plan) = &app.rebalance_plan else {
        if let Some(reason) = &app.rebalance_withheld {
            return div().child(
                Card::new().header(CardHeader::new("리밸런싱 보류").description(format!(
                    "{reason}. 빈 현금을 0으로 보고 계산하지 않았습니다. 계좌를 다시 조회하면 다시 시뮬레이션합니다."
                ))),
            );
        }
        return div().child(
            Card::new().header(
                CardHeader::new("포트폴리오 스냅샷 대기 중")
                    .description("계좌를 새로고침하면 Cash-First 리밸런싱 시뮬레이터가 실행됩니다."),
            ),
        );
    };

    let mode_key = match app.rebalance_mode {
        RebalanceMode::CashOnly => "cash_only",
        RebalanceMode::CashFirstWithTrim => "trim_and_cash",
    };

    let e_mode = entity.clone();
    let e_m50 = entity.clone();
    let e_m10 = entity.clone();
    let e_p10 = entity.clone();
    let e_p50 = entity.clone();
    let e_ips = entity.clone();
    let e_excess = entity.clone();
    let e_save = entity;

    let controls_card = Card::new()
        .header(
            CardHeader::new("Cash-First 리밸런싱 시뮬레이터 (조회·모의전용)")
                .description(if plan.fx_source.is_fetched() {
                    "신규 적립 현금과 환율 레짐 틸트를 반영해 최소 괴리 매수안을 산출합니다".to_string()
                } else {
                    format!(
                        "달러 종목 수량은 추정 환율 기준입니다 [추정: {}]",
                        plan.fx_source.label_ko()
                    )
                })
                .action(
                    Button::new("rebalance-save-plan", "플랜 저장")
                        .primary()
                        .size(ControlSize::Sm)
                        .on_click(move |_, _, cx| {
                            e_save.update(cx, |app, cx| app.save_current_rebalance_plan(cx));
                        }),
                ),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .justify_between()
                .items_center()
                .gap_3()
                .child(
                    SegmentedControl::new("rebalance-mode-seg", mode_key)
                        .size(ControlSize::Sm)
                        .segment("cash_only", "현금 우선 무매도", None)
                        .segment("trim_and_cash", "한도초과 축소+현금", None)
                        .on_change(move |val, _, cx| {
                            let mode = if val.as_ref() == "trim_and_cash" {
                                RebalanceMode::CashFirstWithTrim
                            } else {
                                RebalanceMode::CashOnly
                            };
                            e_mode.update(cx, |app, cx| app.set_rebalance_mode(mode, cx));
                        }),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .child(tabular(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(colors.fg)
                                .child(format!(
                                    "신규 현금: {}",
                                    fmt_krw(app.rebalance_new_cash_krw)
                                )),
                        ))
                        .child(
                            Button::new("reb-cash-m500k", "-50만")
                                .variant(ButtonVariant::Secondary)
                                .size(ControlSize::Sm)
                                .on_click(move |_, _, cx| {
                                    e_m50.update(cx, |app, cx| {
                                        app.adjust_rebalance_cash(-500_000, cx)
                                    });
                                }),
                        )
                        .child(
                            Button::new("reb-cash-m100k", "-10만")
                                .variant(ButtonVariant::Secondary)
                                .size(ControlSize::Sm)
                                .on_click(move |_, _, cx| {
                                    e_m10.update(cx, |app, cx| {
                                        app.adjust_rebalance_cash(-100_000, cx)
                                    });
                                }),
                        )
                        .child(
                            Button::new("reb-cash-p100k", "+10만")
                                .variant(ButtonVariant::Secondary)
                                .size(ControlSize::Sm)
                                .on_click(move |_, _, cx| {
                                    e_p10.update(cx, |app, cx| {
                                        app.adjust_rebalance_cash(100_000, cx)
                                    });
                                }),
                        )
                        .child(
                            Button::new("reb-cash-p500k", "+50만")
                                .variant(ButtonVariant::Secondary)
                                .size(ControlSize::Sm)
                                .on_click(move |_, _, cx| {
                                    e_p50.update(cx, |app, cx| {
                                        app.adjust_rebalance_cash(500_000, cx)
                                    });
                                }),
                        )
                        .child(
                            Button::new("reb-cash-ips", "월적립금")
                                .variant(ButtonVariant::Subtle)
                                .size(ControlSize::Sm)
                                .on_click(move |_, _, cx| {
                                    e_ips.update(cx, |app, cx| app.reset_rebalance_cash_to_ips(cx));
                                }),
                        ),
                )
                .child(
                    Switch::new("reb-excess-cash-switch", app.rebalance_use_excess_cash)
                        .label("여유현금 추가투입")
                        .on_change(move |_, _, cx| {
                            e_excess.update(cx, |app, cx| app.toggle_rebalance_excess_cash(cx));
                        }),
                ),
        );

    let kpi_strip = SimpleGrid::new("quant-rebalance-kpi-grid", px(220.0), px(16.0))
        .w_full()
        .child(
            KpiCard::new(
                Statistic::new(
                    "r-kpi-budget",
                    "총 가용 예산",
                    plan.total_deployable_krw.to_f64().unwrap_or(0.0),
                )
                .suffix("원"),
            )
            .icon(IconName::Wallet)
            .caption(format!(
                "신규 {} + 여유현금 {}",
                fmt_krw(plan.new_cash_krw),
                fmt_krw(plan.excess_cash_deployed_krw)
            )),
        )
        .child(
            KpiCard::new(
                Statistic::new(
                    "r-kpi-drift",
                    "리밸런싱 후 L1 괴리",
                    plan.drift_l1_after_pct.to_f64().unwrap_or(0.0),
                )
                .decimals(2)
                .suffix("%p"),
            )
            .icon(IconName::SlidersHorizontal)
            .caption(format!(
                "사전 {}%p → 사후 {}%p",
                plan.drift_l1_before_pct, plan.drift_l1_after_pct
            )),
        )
        .child(
            KpiCard::new(
                Statistic::new(
                    "r-kpi-track",
                    "Track B 배분액",
                    plan.allocated_track_b_krw.to_f64().unwrap_or(0.0),
                )
                .suffix("원"),
            )
            .icon(IconName::TrendingUp)
            .caption(format!(
                "Track A {} · Track B {}",
                fmt_krw(plan.allocated_track_a_krw),
                fmt_krw(plan.allocated_track_b_krw)
            )),
        )
        .child(
            KpiCard::new(
                Statistic::new(
                    "r-kpi-fee",
                    "예상 수수료 · 환전비용",
                    plan.estimated_total_fee_krw.to_f64().unwrap_or(0.0),
                )
                .suffix("원"),
            )
            .icon(IconName::DollarSign)
            .caption(format!(
                "미배분 현금 {} · 현금비중 {}%→{}%",
                fmt_krw(plan.unallocated_cash_krw),
                plan.before_cash_pct,
                plan.after_cash_pct
            )),
        );

    let columns = vec![
        Column::new("side", "구분").width(rems(6.0)),
        Column::new("track", "트랙").width(rems(6.5)),
        Column::new("name", "종목").width(rems(13.0)),
        Column::new("shares", "수량").width(rems(5.5)).end().decimals(2),
        Column::new("krw", "제안 금액").width(rems(8.0)).end().decimals(0).suffix("원"),
        Column::new("fee", "수수료").width(rems(5.5)).end().decimals(0).suffix("원"),
        Column::new("weight", "비중 변화").width(rems(8.0)).end(),
        Column::new("rationale", "산출 근거").width(rems(16.0)),
    ];

    let rows: Vec<Row> = plan
        .suggestions
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let side_tone = match s.side {
                RebalanceSide::Buy => Tone::Success,
                RebalanceSide::Trim => Tone::Warning,
            };
            let track_label = match s.track {
                Track::KrwTrack => "Track A",
                Track::UsdDirectTrack => "Track B",
            };
            let native_hint = match s.currency {
                Currency::Usd => format!(" ({})", fmt_usd(s.suggested_native)),
                Currency::Krw => String::new(),
            };
            Row::new(
                format!("{}-{i}", s.symbol),
                [
                    Cell::Tag(s.side.label_ko().into(), side_tone),
                    Cell::Text(track_label.into()),
                    Cell::Text(format!("{} ({}){}", s.name, s.symbol, native_hint).into()),
                    Cell::Number(s.estimated_shares.to_f64().unwrap_or(0.0)),
                    Cell::Number(s.suggested_krw.to_f64().unwrap_or(0.0)),
                    Cell::Number(s.estimated_fee_krw.to_f64().unwrap_or(0.0)),
                    Cell::Text(format!("{}% → {}%", s.before_weight_pct, s.after_weight_pct).into()),
                    Cell::Text(s.rationale.clone().into()),
                ],
            )
        })
        .collect();

    let table_card = Card::new()
        .header(
            CardHeader::new(format!("모의 주문 제안 ({}건)", plan.suggestions.len()))
                .description(format!(
                    "비중 A: {}%→{}% · B: {}%→{}% (실제 주문은 토스증권 WTS/MTS에서 직접 실행)",
                    plan.before_track_a_pct,
                    plan.after_track_a_pct,
                    plan.before_track_b_pct,
                    plan.after_track_b_pct
                )),
        )
        .child(if plan.suggestions.is_empty() {
            sub_panel(colors)
                .child(
                    div()
                        .text_sm()
                        .text_color(colors.fg_muted)
                        .child("현재 배분 예산 내에서 제안할 매수/축소 항목이 없습니다. 신규 현금을 늘려보세요."),
                )
                .into_any_element()
        } else {
            DataTable::new("quant-rebalance-table", columns)
                .rows(rows)
                .density(cx.theme().density)
                .into_any_element()
        });

    let mut root = div()
        .flex()
        .flex_col()
        .gap_4()
        .child(controls_card)
        .child(kpi_strip)
        .child(table_card);

    if !plan.notes.is_empty() || !app.rebalance_history.is_empty() {
        let mut hist_col = div().flex().flex_col().gap_1p5();
        for note in &plan.notes {
            hist_col = hist_col.child(
                div()
                    .text_xs()
                    .text_color(colors.fg_muted)
                    .child(format!("• {note}")),
            );
        }
        for (_, ts, p) in app.rebalance_history.iter().take(5) {
            hist_col = hist_col.child(tabular(
                sub_panel(colors)
                    .flex_row()
                    .justify_between()
                    .items_center()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(colors.fg)
                            .child(format!(
                                "{} · {} · 예산 {}",
                                ts.format("%m/%d %H:%M"),
                                p.mode.label_ko(),
                                fmt_krw(p.total_deployable_krw)
                            )),
                    )
                    .child(
                        Badge::new(format!(
                            "L1 {}%p→{}%p · {}건",
                            p.drift_l1_before_pct,
                            p.drift_l1_after_pct,
                            p.suggestions.len()
                        ))
                        .tone(Tone::Info),
                    ),
            ));
        }
        root = root.child(
            Card::new()
                .header(CardHeader::new("시뮬레이션 메모 · 저장 이력"))
                .child(hist_col),
        );
    }

    root
}

fn render_backtest_tab(
    app: &PbaiApp,
    colors: &Palette,
    entity: gpui::Entity<PbaiApp>,
) -> impl IntoElement {
    let sched_key = match app.backtest_schedule {
        RebalanceSchedule::BuyAndHold => "bh",
        RebalanceSchedule::Monthly => "monthly",
        RebalanceSchedule::Quarterly => "quarterly",
        RebalanceSchedule::ThresholdPct(_) => "threshold",
    };

    let e_sched = entity.clone();
    let e_m50 = entity.clone();
    let e_p50 = entity.clone();
    let e_zero = entity.clone();
    let e_run = entity.clone();

    let ctrl_card = Card::new()
        .header(
            CardHeader::new("멀티 에셋 포트폴리오 백테스트 랩")
                .description("보유 비중 기반 과거 일봉 교집합 구간 시뮬레이션 (DCA · 수수료 10bps 반영)")
                .action(
                    Button::new("bt-run-btn", "백테스트 실행")
                        .icon(IconName::Sparkles)
                        .primary()
                        .size(ControlSize::Sm)
                        .disabled(app.analytics.is_none())
                        .on_click(move |_, _, cx| {
                            e_run.update(cx, |app, cx| app.run_portfolio_backtest(cx));
                        }),
                ),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .justify_between()
                .items_center()
                .gap_3()
                .child(
                    SegmentedControl::new("bt-schedule-seg", sched_key)
                        .size(ControlSize::Sm)
                        .segment("bh", "단순 보유", None)
                        .segment("monthly", "월간 리밸런싱", None)
                        .segment("quarterly", "분기 리밸런싱", None)
                        .segment("threshold", "괴리 ±5%p", None)
                        .on_change(move |val, _, cx| {
                            let sched = match val.as_ref() {
                                "bh" => RebalanceSchedule::BuyAndHold,
                                "monthly" => RebalanceSchedule::Monthly,
                                "threshold" => RebalanceSchedule::ThresholdPct(Decimal::from(5)),
                                _ => RebalanceSchedule::Quarterly,
                            };
                            e_sched.update(cx, |app, cx| app.set_backtest_schedule(sched, cx));
                        }),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(tabular(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(colors.fg)
                                .child(format!(
                                    "월 적립(DCA): {}",
                                    fmt_krw(app.backtest_monthly_dca_krw)
                                )),
                        ))
                        .child(
                            Button::new("bt-dca-m500k", "-50만")
                                .variant(ButtonVariant::Secondary)
                                .size(ControlSize::Sm)
                                .on_click(move |_, _, cx| {
                                    e_m50.update(cx, |app, cx| app.adjust_backtest_dca(-500_000, cx));
                                }),
                        )
                        .child(
                            Button::new("bt-dca-p500k", "+50만")
                                .variant(ButtonVariant::Secondary)
                                .size(ControlSize::Sm)
                                .on_click(move |_, _, cx| {
                                    e_p50.update(cx, |app, cx| app.adjust_backtest_dca(500_000, cx));
                                }),
                        )
                        .child(
                            Button::new("bt-dca-zero", "0원(거치식)")
                                .variant(ButtonVariant::Subtle)
                                .size(ControlSize::Sm)
                                .on_click(move |_, _, cx| {
                                    e_zero.update(cx, |app, cx| app.reset_backtest_dca(cx, true));
                                }),
                        ),
                ),
        );

    let mut root = div().flex().flex_col().gap_4().child(ctrl_card);

    if let Some(bt) = &app.latest_backtest {
        root = root.child(render_backtest_tearsheet(bt, colors));
    } else {
        root = root.child(
            Card::new().header(
                CardHeader::new("실행된 백테스트 결과가 없습니다")
                    .description("상단 [전 종목 일봉 동기화]를 먼저 실행한 뒤 [백테스트 실행]을 누르세요."),
            ),
        );
    }

    if !app.backtest_history.is_empty() {
        let mut list = div().flex().flex_col().gap_1p5();
        for (idx, (_, ts, run)) in app.backtest_history.iter().take(5).enumerate() {
            let e_pick = entity.clone();
            list = list.child(
                sub_panel(colors)
                    .flex_row()
                    .justify_between()
                    .items_center()
                    .child(tabular(
                        div()
                            .text_xs()
                            .text_color(colors.fg)
                            .child(format!(
                                "{} · {} ({}~{}, {}일)",
                                ts.format("%m/%d %H:%M"),
                                run.schedule.label_ko(),
                                run.start_date,
                                run.end_date,
                                run.trading_days
                            )),
                    ))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(
                                Badge::new(format!(
                                    "CAGR {}% · Sharpe {} · MDD -{}%",
                                    run.cagr_pct, run.sharpe_ratio, run.max_drawdown_pct
                                ))
                                .tone(Tone::Neutral),
                            )
                            .child(
                                Button::new(("bt-hist-load", idx), "보기")
                                    .variant(ButtonVariant::Secondary)
                                    .size(ControlSize::Sm)
                                    .on_click(move |_, _, cx| {
                                        e_pick.update(cx, |app, cx| {
                                            app.select_backtest_history(idx, cx)
                                        });
                                    }),
                            ),
                    ),
            );
        }
        root = root.child(
            Card::new()
                .header(CardHeader::new("최근 백테스트 실행 이력"))
                .child(list),
        );
    }

    root
}

fn render_backtest_tearsheet(bt: &BacktestResult, colors: &Palette) -> impl IntoElement {
    let kpi_strip = SimpleGrid::new("quant-bt-kpi-grid", px(220.0), px(16.0))
        .w_full()
        .child(
            KpiCard::new(
                Statistic::new(
                    "bt-kpi-final",
                    "최종 평가액",
                    bt.final_equity_krw.to_f64().unwrap_or(0.0),
                )
                .suffix("원"),
            )
            .icon(IconName::Wallet)
            .caption(format!(
                "총수익률 {} · 투입 {}",
                fmt_signed_pct(bt.total_return_pct),
                fmt_krw(bt.total_contributed_krw)
            )),
        )
        .child(
            KpiCard::new(
                Statistic::new(
                    "bt-kpi-cagr",
                    "연평균 수익률 (CAGR)",
                    bt.cagr_pct.to_f64().unwrap_or(0.0),
                )
                .decimals(2)
                .suffix("%"),
            )
            .icon(IconName::TrendingUp)
            .caption(format!("연변동성 {}%", bt.annualized_volatility_pct)),
        )
        .child(
            KpiCard::new(
                Statistic::new(
                    "bt-kpi-sharpe",
                    "Sharpe 비율",
                    bt.sharpe_ratio.to_f64().unwrap_or(0.0),
                )
                .decimals(2),
            )
            .icon(IconName::Sparkles)
            .caption(format!(
                "Sortino {} · Calmar {}",
                bt.sortino_ratio, bt.calmar_ratio
            )),
        )
        .child(
            KpiCard::new(
                Statistic::new(
                    "bt-kpi-mdd",
                    "최대 낙폭 (MDD)",
                    -bt.max_drawdown_pct.to_f64().unwrap_or(0.0),
                )
                .decimals(2)
                .suffix("%"),
            )
            .icon(IconName::Shield)
            .caption(format!(
                "리밸런싱 {}회 · 수수료 {} · 회전율 {}%",
                bt.rebalance_count,
                fmt_krw(bt.total_fees_krw),
                bt.turnover_pct
            )),
        );

    let total_pts = bt.equity_curve.len();
    let step = (total_pts / 90).max(1);
    let sampled: Vec<_> = bt
        .equity_curve
        .iter()
        .enumerate()
        .filter(|(i, _)| i % step == 0 || *i + 1 == total_pts)
        .map(|(_, p)| (p.date.clone(), p.equity_krw.to_f64().unwrap_or(0.0)))
        .collect();

    let chart_el = if sampled.len() >= 2 && sampled[0].1 > 0.0 {
        let labels: Vec<String> = sampled.iter().map(|(d, _)| d.clone()).collect();
        let equity: Vec<f64> = sampled.iter().map(|(_, v)| *v).collect();
        div()
            .w_full()
            .min_h(px(260.0))
            .child(PerformanceChart::new("quant-bt-perf-chart", labels, equity))
            .into_any_element()
    } else {
        sub_panel(colors)
            .child(
                div()
                    .text_sm()
                    .text_color(colors.fg_muted)
                    .child("자산 곡선을 표시할 데이터가 부족합니다."),
            )
            .into_any_element()
    };

    let chart_card = Card::new()
        .header(
            CardHeader::new("백테스트 자산 곡선 · 낙폭")
                .description(format!(
                    "{} ~ {} ({}거래일) · {}{}",
                    bt.start_date,
                    bt.end_date,
                    bt.trading_days,
                    bt.schedule.label_ko(),
                    if bt.fx_source.is_fetched() {
                        String::new()
                    } else {
                        format!(" · 목표 비중 추정 환율 [추정: {}]", bt.fx_source.label_ko())
                    }
                ))
                .action(Badge::new(format!("{}% CAGR", bt.cagr_pct)).tone(Tone::Info)),
        )
        .child(chart_el);

    div().flex().flex_col().gap_4().child(kpi_strip).child(chart_card)
}

fn render_watchlist_tab(
    app: &PbaiApp,
    colors: &Palette,
    entity: gpui::Entity<PbaiApp>,
) -> impl IntoElement {
    let track_key = match app.watchlist_add_track {
        Track::KrwTrack => "track_a",
        Track::UsdDirectTrack => "track_b",
    };
    let e_track = entity.clone();
    let e_add = entity.clone();

    let add_card = Card::new()
        .header(
            CardHeader::new("관심 종목 (Watchlist) 등록")
                .description("보유 외 후보 종목을 등록해 차트 터미널과 AI 어드바이저에서 즉시 점검합니다"),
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
                        .child(Input::new(&app.watchlist_add_symbol_input).size(ControlSize::Sm).clearable()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(180.0))
                        .child(Input::new(&app.watchlist_add_name_input).size(ControlSize::Sm).clearable()),
                )
                .child(
                    SegmentedControl::new("wl-add-track-seg", track_key)
                        .size(ControlSize::Sm)
                        .segment("track_a", "Track A (원화)", None)
                        .segment("track_b", "Track B (미국달러)", None)
                        .on_change(move |val, _, cx| {
                            let next = if val.as_ref() == "track_a" {
                                Track::KrwTrack
                            } else {
                                Track::UsdDirectTrack
                            };
                            e_track.update(cx, |app, cx| app.set_watchlist_add_track(next, cx));
                        }),
                )
                .child(
                    Button::new("wl-add-submit-btn", "종목 추가")
                        .primary()
                        .size(ControlSize::Sm)
                        .on_click(move |_, _, cx| {
                            e_add.update(cx, |app, cx| app.add_watchlist_item(cx));
                        }),
                ),
        );

    let list_body = if app.watchlist.is_empty() {
        sub_panel(colors)
            .child(
                div()
                    .text_sm()
                    .text_color(colors.fg_muted)
                    .child("등록된 관심 종목이 없습니다. 위 입력란에서 티커(예: NVDA, 005930, QQQM)를 추가하세요."),
            )
            .into_any_element()
    } else {
        let mut col = div().flex().flex_col().gap_2();
        for item in &app.watchlist {
            let sym_chart = item.symbol.clone();
            let sym_ask = item.symbol.clone();
            let sym_del = item.symbol.clone();
            let e_chart = entity.clone();
            let e_ask = entity.clone();
            let e_del = entity.clone();
            let track_tone = match item.track {
                Track::KrwTrack => Tone::Neutral,
                Track::UsdDirectTrack => Tone::Accent,
            };

            col = col.child(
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
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(colors.fg)
                                    .child(format!("{} ({})", item.name, item.symbol)),
                            )
                            .child(Badge::new(item.track.label()).tone(track_tone))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(colors.fg_muted)
                                    .child(format!("등록 {}", item.added_at.format("%Y-%m-%d"))),
                            ),
                    )
                    .child(
                        div()
                            .flex_none()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1p5()
                            .child(
                                Button::new(
                                    SharedString::from(format!("wl-chart-{}", item.symbol)),
                                    "차트",
                                )
                                .icon(IconName::ChartCandlestick)
                                .variant(ButtonVariant::Secondary)
                                .size(ControlSize::Sm)
                                .on_click(move |_, _, cx| {
                                    e_chart.update(cx, |app, cx| {
                                        app.open_symbol_in_charts(sym_chart.clone(), cx);
                                    });
                                }),
                            )
                            .child(
                                Button::new(
                                    SharedString::from(format!("wl-ask-{}", item.symbol)),
                                    "AI 질문",
                                )
                                .icon(IconName::Sparkles)
                                .variant(ButtonVariant::Subtle)
                                .size(ControlSize::Sm)
                                .on_click(move |_, _, cx| {
                                    e_ask.update(cx, |app, cx| {
                                        app.ask_advisor_about_symbol(&sym_ask, cx);
                                    });
                                }),
                            )
                            .child(
                                Button::new(
                                    SharedString::from(format!("wl-del-{}", item.symbol)),
                                    "삭제",
                                )
                                .icon(IconName::Trash2)
                                .variant(ButtonVariant::Ghost)
                                .size(ControlSize::Sm)
                                .on_click(move |_, _, cx| {
                                    e_del.update(cx, |app, cx| {
                                        app.remove_watchlist_item(sym_del.clone(), cx);
                                    });
                                }),
                            ),
                    ),
            );
        }
        col.into_any_element()
    };

    let list_card = Card::new()
        .header(
            CardHeader::new(format!("등록된 관심 종목 ({}건)", app.watchlist.len()))
                .description("SQLite watchlist_items 테이블과 실시간 동기화됩니다"),
        )
        .child(list_body);

    div().flex().flex_col().gap_4().child(add_card).child(list_card)
}
