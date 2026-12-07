pub mod advisor;
pub mod dashboard;
pub mod portfolio;
pub mod settings;
pub mod strategy;

use ely_gpui_component::theme::{ActiveTheme, Palette};
use gpui::{App, Div, Hsla, IntoElement, ParentElement, Styled, div, px};

/// Creates a standard card surface container with hairline border and rounded corners.
pub fn card(colors: &Palette) -> Div {
    div()
        .bg(colors.surface)
        .border_1()
        .border_color(colors.border)
        .rounded(px(10.0))
        .p_4()
        .flex()
        .flex_col()
        .gap_3()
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
