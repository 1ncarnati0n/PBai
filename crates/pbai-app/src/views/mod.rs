pub mod activity;
pub mod charts;
pub mod dashboard;
pub mod drawer;
pub mod memory;
pub mod portfolio;
pub mod quant_lab;
pub mod settings;
pub mod side_panel;
pub mod strategy;

use ely_gpui_component::{
    data_display::Tone,
    forms::Choice,
    theme::{ActiveTheme, Palette, Radius},
    typography::tabular,
};
use gpui::{App, Div, Hsla, IntoElement, ParentElement, Styled, div, px};
use pbai_core::{ClaudeModelInfo, EffortLevel, MarketColorMode};
use rust_decimal::Decimal;

use crate::chart::convert_to_ely_candles;
use crate::state::PbaiApp;

/// Creates a crisp flat Ely surface card with a hairline border and `min_w_0()`.
pub fn card(colors: &Palette) -> Div {
    div()
        .min_w_0()
        .bg(colors.surface)
        .border_1()
        .border_color(colors.border)
        .rounded(px(8.0))
        .p_4()
        .flex()
        .flex_col()
        .gap_3()
}

/// Primary Ely summary card matching `DashboardCard` and `KpiCard` geometry.
#[allow(dead_code)]
pub fn elevated_card(cx: &App) -> Div {
    let theme = cx.theme();
    div()
        .min_w_0()
        .bg(theme.colors.surface)
        .border_1()
        .border_color(theme.colors.border)
        .rounded(theme.radius(Radius::Lg))
        .p_4()
        .flex()
        .flex_col()
        .gap_3()
}

/// Recessed Ely well inside cards for quiet nested groupings.
pub fn sub_panel(colors: &Palette) -> Div {
    div()
        .min_w_0()
        .bg(colors.sunken)
        .border_1()
        .border_color(colors.border.opacity(0.65))
        .rounded(px(6.0))
        .p_3()
        .flex()
        .flex_col()
        .gap_2()
}

/// Crisp tinted tag for returns / PnL respecting Korea/Global market color mode.
pub fn pl_pill(
    text: String,
    value: Decimal,
    mode: MarketColorMode,
    colors: &Palette,
) -> impl IntoElement {
    let bg = if value > Decimal::ZERO {
        match mode {
            MarketColorMode::Korea => colors.danger_subtle,
            MarketColorMode::Global => colors.success_subtle,
        }
    } else if value < Decimal::ZERO {
        match mode {
            MarketColorMode::Korea => colors.info_subtle,
            MarketColorMode::Global => colors.danger_subtle,
        }
    } else {
        colors.sunken
    };
    let fg = market_pl_color(value, mode, colors);
    tabular(
        div()
            .px_1p5()
            .py_0p5()
            .rounded(px(4.0))
            .bg(bg)
            .text_xs()
            .font_weight(gpui::FontWeight::MEDIUM)
            .text_color(fg)
            .child(text),
    )
}

/// Extracts up to the last 30 finite daily closing prices for `Sparkline::new`.
pub fn holding_sparkline_closes(app: &PbaiApp, symbol: &str) -> Option<Vec<f32>> {
    let dtos = app.candles_cache.get(symbol)?;
    let (candles, _) = convert_to_ely_candles(dtos);
    let mut closes: Vec<f32> = candles
        .into_iter()
        .map(|c| c.close as f32)
        .filter(|v| v.is_finite())
        .collect();
    if closes.len() < 2 {
        return None;
    }
    if closes.len() > 30 {
        closes = closes.split_off(closes.len() - 30);
    }
    Some(closes)
}

/// Renders a horizontal progress/ratio bar comparing an actual percentage against 100%.
pub fn ratio_bar(pct_value: f32, bar_color: Hsla, cx: &App) -> impl IntoElement {
    let colors = &cx.theme().colors;
    let clamped = pct_value.clamp(0.0, 100.0) / 100.0;
    div()
        .w_full()
        .h(px(6.0))
        .rounded(px(3.0))
        .bg(colors.sunken)
        .overflow_hidden()
        .child(
            div()
                .h_full()
                .w(gpui::relative(clamped))
                .rounded(px(3.0))
                .bg(bar_color),
        )
}

/// Builds non-empty `Choice` entries from a model catalog, ensuring `current_id` is always selectable.
pub fn model_choices(catalog: &[ClaudeModelInfo], current_id: &str) -> Vec<Choice> {
    let mut choices: Vec<Choice> = catalog
        .iter()
        .map(|m| {
            let label = if m.display_name.is_empty() || m.display_name == m.id {
                m.id.clone()
            } else {
                format!("{} ({})", m.display_name, m.id)
            };
            Choice::new(m.id.clone(), label)
        })
        .collect();

    if !current_id.is_empty() && !catalog.iter().any(|m| m.id == current_id) {
        choices.insert(0, Choice::new(current_id.to_string(), current_id.to_string()));
    }
    if choices.is_empty() {
        choices.push(Choice::new("claude-sonnet-5-5", "claude-sonnet-5-5"));
    }
    choices
}

/// Market-aware profit/loss color following Korean (Red Up / Blue Down) or Global (Green Up / Red Down) convention.
pub fn market_pl_color(value: Decimal, mode: MarketColorMode, colors: &Palette) -> Hsla {
    if value > Decimal::ZERO {
        match mode {
            MarketColorMode::Korea => colors.danger,
            MarketColorMode::Global => colors.success,
        }
    } else if value < Decimal::ZERO {
        match mode {
            MarketColorMode::Korea => colors.info,
            MarketColorMode::Global => colors.danger,
        }
    } else {
        colors.fg_muted
    }
}

/// Market-aware badge tone matching `market_pl_color`.
#[allow(dead_code)]
pub fn market_pl_tone(value: Decimal, mode: MarketColorMode) -> Tone {
    if value > Decimal::ZERO {
        match mode {
            MarketColorMode::Korea => Tone::Danger,
            MarketColorMode::Global => Tone::Success,
        }
    } else if value < Decimal::ZERO {
        match mode {
            MarketColorMode::Korea => Tone::Info,
            MarketColorMode::Global => Tone::Danger,
        }
    } else {
        Tone::Neutral
    }
}

pub fn effort_choices() -> Vec<Choice> {
    vec![
        Choice::new("low", "Effort: Low"),
        Choice::new("medium", "Effort: Medium"),
        Choice::new("high", "Effort: High"),
        Choice::new("max", "Effort: Max"),
    ]
}

pub fn parse_effort(raw: &str) -> EffortLevel {
    match raw {
        "low" => EffortLevel::Low,
        "high" => EffortLevel::High,
        "max" => EffortLevel::Max,
        _ => EffortLevel::Medium,
    }
}
