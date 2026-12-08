pub mod advisor;
pub mod charts;
pub mod dashboard;
pub mod portfolio;
pub mod settings;
pub mod strategy;

use ely_gpui_component::{
    data_display::Tone,
    forms::Choice,
    theme::{ActiveTheme, Palette},
};
use gpui::{App, Div, Hsla, IntoElement, ParentElement, Styled, div, px};
use pbai_core::{ClaudeModelInfo, EffortLevel, MarketColorMode};
use rust_decimal::Decimal;

/// Creates a standard elevated card surface container with hairline border, `min_w_0()`, and rounded corners.
pub fn card(colors: &Palette) -> Div {
    div()
        .min_w_0()
        .bg(colors.surface)
        .border_1()
        .border_color(colors.border)
        .rounded(px(10.0))
        .p_4()
        .flex()
        .flex_col()
        .gap_3()
}

/// Creates a recessed inset sub-panel inside cards with a subtle hairline border for crisp Light-mode separation.
pub fn sub_panel(colors: &Palette) -> Div {
    div()
        .min_w_0()
        .bg(colors.sunken)
        .border_1()
        .border_color(colors.border)
        .rounded(px(8.0))
        .p_3()
        .flex()
        .flex_col()
        .gap_2()
}

/// Renders a horizontal progress/ratio bar comparing an actual percentage against 100%.
pub fn ratio_bar(pct_value: f32, bar_color: Hsla, cx: &App) -> impl IntoElement {
    let colors = &cx.theme().colors;
    let clamped = pct_value.clamp(0.0, 100.0) / 100.0;
    div()
        .w_full()
        .h(px(8.0))
        .rounded(px(4.0))
        .bg(colors.sunken)
        .overflow_hidden()
        .child(
            div()
                .h_full()
                .w(gpui::relative(clamped))
                .rounded(px(4.0))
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
