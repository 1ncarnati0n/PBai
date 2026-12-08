use ely_gpui_component::{
    buttons::{Button, ButtonVariant, SegmentedControl},
    data_display::{Badge, Tone},
    forms::Input,
    layout::{Card, CardHeader},
    primitives::IconName,
    tables::{Aggregate, Cell, Column, DataTable, Row},
    theme::{ActiveTheme, ControlSize},
    typography::tabular,
};
use gpui::{Context, IntoElement, ParentElement, SharedString, Styled, div, px, rems};
use pbai_core::{Currency, FxExposure, HoldingMetric, Track};
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;

use crate::format::{fmt_krw, fmt_usd, fx_short_label};
use crate::state::{FxFilter, PbaiApp, TrackFilter};
use crate::views::{holding_sparkline_closes, market_pl_tone};

pub fn render_portfolio(app: &PbaiApp, cx: &mut Context<PbaiApp>) -> impl IntoElement {
    let colors = cx.theme().colors.clone();
    let entity = cx.entity();

    let Some(a) = &app.analytics else {
        return div().child(
            Card::new().header(
                CardHeader::new("계좌 데이터가 아직 로드되지 않았습니다.")
                    .description("우측 상단 [새로고침]을 눌러 보유 종목을 불러오세요."),
            ),
        );
    };

    let query = app
        .portfolio_filter_input
        .read(cx)
        .text()
        .trim()
        .to_string();

    let mut filtered: Vec<&HoldingMetric> = a
        .holdings
        .iter()
        .filter(|h| match app.track_filter {
            TrackFilter::All => true,
            TrackFilter::TrackA => h.track == Track::KrwTrack,
            TrackFilter::TrackB => h.track == Track::UsdDirectTrack,
        })
        .filter(|h| app.portfolio_fx_filter.matches(h.fx_exposure))
        .collect();

    filtered.sort_by(|x, y| y.evaluation_krw.cmp(&x.evaluation_krw));

    let sum_eval: Decimal = filtered.iter().map(|h| h.evaluation_krw).sum();
    let sum_pl: Decimal = filtered.iter().map(|h| h.profit_loss_krw).sum();

    let columns = vec![
        Column::new("name", "종목").width(rems(13.5)),
        Column::new("symbol", "티커").width(rems(6.0)),
        Column::new("trend", "30일 추이").width(rems(5.5)).unsorted(),
        Column::new("fx", "환노출").width(rems(6.5)),
        Column::new("qty", "수량").width(rems(5.0)).end().decimals(0),
        Column::new("eval", "평가금액")
            .width(rems(8.5))
            .end()
            .decimals(0)
            .suffix("원")
            .aggregate(Aggregate::Sum),
        Column::new("pl", "평가손익")
            .width(rems(8.0))
            .end()
            .decimals(0)
            .suffix("원")
            .aggregate(Aggregate::Sum),
        Column::new("rate", "수익률")
            .width(rems(6.0))
            .end()
            .decimals(2)
            .suffix("%"),
        Column::new("weight", "비중").width(rems(6.5)).end(),
    ];

    let rows: Vec<Row> = filtered
        .iter()
        .map(|h| {
            let fx_tone = match h.fx_exposure {
                FxExposure::KrwPure => Tone::Neutral,
                FxExposure::KrwHedgedGlobal => Tone::Success,
                FxExposure::KrwUnhedgedGlobal => Tone::Info,
                FxExposure::UsdDirect => Tone::Accent,
            };
            let spark_cell = holding_sparkline_closes(app, &h.symbol)
                .map(Cell::Spark)
                .unwrap_or(Cell::Empty);
            let weight_share = (h.portfolio_weight_pct.to_f32().unwrap_or(0.0) / 100.0).clamp(0.0, 1.0);

            Row::new(
                h.symbol.clone(),
                [
                    Cell::Text(h.name.clone().into()),
                    Cell::Text(h.symbol.clone().into()),
                    spark_cell,
                    Cell::Tag(fx_short_label(h.fx_exposure).into(), fx_tone),
                    Cell::Number(h.quantity.to_f64().unwrap_or(0.0)),
                    Cell::Number(h.evaluation_krw.to_f64().unwrap_or(0.0)),
                    Cell::Number(h.profit_loss_krw.to_f64().unwrap_or(0.0)),
                    Cell::Number(h.profit_loss_rate_pct.to_f64().unwrap_or(0.0)),
                    Cell::Progress(weight_share),
                ],
            )
        })
        .collect();

    let selected_keys: Vec<String> = app
        .drawer_symbol
        .iter()
        .chain(app.selected_symbol.iter())
        .take(1)
        .cloned()
        .collect();

    let e_fx_filter = entity.clone();
    let e_select = entity.clone();
    let e_detail = entity.clone();

    let filter_controls = div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(
            Badge::new(format!(
                "평가 {} · 손익 {}",
                fmt_krw(sum_eval),
                fmt_krw(sum_pl)
            ))
            .tone(market_pl_tone(sum_pl, app.ui_prefs.market_color)),
        )
        .child(div().w(px(180.0)).child(Input::new(&app.portfolio_filter_input).size(ControlSize::Sm)))
        .child(
            SegmentedControl::new("port-fx-filter", app.portfolio_fx_filter.as_str())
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
        );

    let table = DataTable::new("portfolio-holdings-table", columns)
        .rows(rows)
        .query(query)
        .density(cx.theme().density)
        .selected(selected_keys)
        .on_select(move |keys, _, cx| {
            if let Some(sym) = keys.first() {
                let s = sym.to_string();
                e_select.update(cx, |app, cx| app.open_holding_drawer(s, cx));
            }
        })
        .detail(move |sym, _, cx| {
            let sym_str = sym.to_string();
            let holding_info = e_detail.read(cx).analytics.as_ref().and_then(|an| {
                an.holdings
                    .iter()
                    .find(|h| h.symbol.eq_ignore_ascii_case(&sym_str))
                    .cloned()
            });
            let Some(h) = holding_info else {
                return div().into_any_element();
            };
            let fmt_price = |d: Decimal| match h.currency {
                Currency::Krw => fmt_krw(d),
                Currency::Usd => fmt_usd(d),
            };
            let e_chart = e_detail.clone();
            let e_drawer = e_detail.clone();
            let s1 = h.symbol.clone();
            let s2 = h.symbol.clone();
            let c = cx.theme().colors.clone();

            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .justify_between()
                .items_center()
                .gap_3()
                .child(tabular(
                    div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap_4()
                        .text_xs()
                        .text_color(c.fg_muted)
                        .child(format!("분류: {} · {}", h.track.label(), h.asset_class.label()))
                        .child(format!("현재가: {}", fmt_price(h.last_price)))
                        .child(format!("평균단가: {}", fmt_price(h.avg_purchase_price)))
                        .child(format!("평가금액: {}", fmt_krw(h.evaluation_krw))),
                ))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap_2()
                        .child(
                            Button::new(
                                SharedString::from(format!("dt-detail-drawer-{}", h.symbol)),
                                "퀵뷰 시트",
                            )
                            .icon(IconName::Eye)
                            .variant(ButtonVariant::Secondary)
                            .size(ControlSize::Sm)
                            .on_click(move |_, _, cx| {
                                e_drawer.update(cx, |app, cx| {
                                    app.open_holding_drawer(s1.clone(), cx);
                                });
                            }),
                        )
                        .child(
                            Button::new(
                                SharedString::from(format!("dt-detail-chart-{}", h.symbol)),
                                "차트 터미널",
                            )
                            .icon(IconName::ChartCandlestick)
                            .variant(ButtonVariant::Subtle)
                            .size(ControlSize::Sm)
                            .on_click(move |_, _, cx| {
                                e_chart.update(cx, |app, cx| {
                                    app.open_symbol_in_charts(s2.clone(), cx);
                                });
                            }),
                        ),
                )
                .into_any_element()
        });

    let _ = &colors;

    div().child(
        Card::new()
            .header(
                CardHeader::new(format!("보유 종목 ({})", filtered.len()))
                    .description("컬럼 헤더 클릭 시 정렬되며, 행 선택 시 우측 퀵뷰 시트가 열립니다")
                    .action(filter_controls),
            )
            .child(table),
    )
}
