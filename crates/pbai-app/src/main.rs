mod format;
mod runtime;
mod state;
mod views;

use ely_gpui_component::{
    Assets,
    buttons::{Button, ButtonVariant},
    data_display::{Badge, Tone},
    primitives::FocusScope,
    theme::{ActiveTheme, ControlSize, Mode, Theme},
};
use gpui::{
    App, AppContext, Bounds, Context, FontWeight, IntoElement, ParentElement, Render, Styled,
    Window, WindowBounds, WindowOptions, div, prelude::*, px, size,
};
use pbai_core::{ProgressSnapshot, StageStatus};
use tracing_subscriber::EnvFilter;

use crate::format::{fmt_krw, fmt_usd};
use crate::state::{ActivePage, DataSource, PbaiApp, TrackFilter};
use crate::views::{
    advisor::render_advisor, card, dashboard::render_dashboard, portfolio::render_portfolio,
    ratio_bar, settings::render_settings, strategy::render_strategy,
};

const NAV_ITEMS: [(ActivePage, &str); 5] = [
    (ActivePage::Dashboard, "대시보드"),
    (ActivePage::Portfolio, "포트폴리오"),
    (ActivePage::Strategy, "전략 센터"),
    (ActivePage::Advisor, "AI 어드바이저"),
    (ActivePage::Settings, "설정 & IPS"),
];

impl Render for PbaiApp {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors.clone();
        let entity = cx.entity();

        let mut nav_col = div().flex().flex_col().gap_1();
        for (idx, (page, label)) in NAV_ITEMS.iter().copied().enumerate() {
            let active = self.active_page == page;
            let e = entity.clone();
            nav_col = nav_col.child(
                Button::new(("nav-btn", idx), label)
                    .variant(if active {
                        ButtonVariant::Primary
                    } else {
                        ButtonVariant::Ghost
                    })
                    .size(ControlSize::Md)
                    .full_width()
                    .on_click(move |_, _, cx| {
                        e.update(cx, |app, cx| {
                            app.active_page = page;
                            cx.notify();
                        });
                    }),
            );
        }

        let e_source = entity.clone();
        let e_theme = entity.clone();
        let e_reload = entity.clone();

        let sidebar = div()
            .w(px(230.0))
            .h_full()
            .flex_none()
            .bg(colors.surface)
            .border_r_1()
            .border_color(colors.border)
            .p_4()
            .flex()
            .flex_col()
            .justify_between()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .justify_between()
                            .items_center()
                            .child(
                                div()
                                    .text_xl()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(colors.fg)
                                    .child("PBai"),
                            )
                            .child(Badge::new("Read-Only").tone(Tone::Info)),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(colors.fg_muted)
                            .child("토스증권 2-Track · Claude 전략"),
                    )
                    .child(nav_col),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        Button::new(
                            "toggle-source",
                            match self.data_source {
                                DataSource::Live => "소스: 토스 실계좌 (LIVE)",
                                DataSource::Mock => "소스: 시뮬레이션 (MOCK)",
                            },
                        )
                        .variant(ButtonVariant::Secondary)
                        .size(ControlSize::Sm)
                        .full_width()
                        .on_click(move |_, _, cx| {
                            e_source.update(cx, |app, cx| app.toggle_data_source(cx));
                        }),
                    )
                    .child(
                        Button::new(
                            "toggle-theme",
                            if self.dark_mode {
                                "테마: 다크 모드"
                            } else {
                                "테마: 라이트 모드"
                            },
                        )
                        .variant(ButtonVariant::Secondary)
                        .size(ControlSize::Sm)
                        .full_width()
                        .on_click(move |_, _, cx| {
                            e_theme.update(cx, |app, cx| app.toggle_theme(cx));
                        }),
                    )
                    .child(
                        Button::new("sidebar-reload-env", ".env 리로드")
                            .variant(ButtonVariant::Ghost)
                            .size(ControlSize::Sm)
                            .full_width()
                            .on_click(move |_, _, cx| {
                                e_reload.update(cx, |app, cx| app.reload_env(cx));
                            }),
                    ),
            );

        let header_summary = match &self.analytics {
            Some(a) => format!(
                "총 자산 {} ({}) · USD/KRW {}원",
                fmt_krw(a.total_krw),
                fmt_usd(a.total_usd_equivalent),
                a.fx_usd_krw
            ),
            None => "계좌 데이터 미조회".to_string(),
        };

        let mut filter_group = div().flex().flex_row().gap_1();
        for (idx, (filter, label)) in [
            (TrackFilter::All, "전체"),
            (TrackFilter::TrackA, "Track A"),
            (TrackFilter::TrackB, "Track B"),
        ]
        .iter()
        .copied()
        .enumerate()
        {
            let active = self.track_filter == filter;
            let e = entity.clone();
            filter_group = filter_group.child(
                Button::new(("track-filter", idx), label)
                    .variant(if active {
                        ButtonVariant::Primary
                    } else {
                        ButtonVariant::Secondary
                    })
                    .size(ControlSize::Sm)
                    .on_click(move |_, _, cx| {
                        e.update(cx, |app, cx| {
                            app.track_filter = filter;
                            cx.notify();
                        });
                    }),
            );
        }

        let e_refresh = entity.clone();
        let top_bar = div()
            .h(px(60.0))
            .flex_none()
            .px_6()
            .bg(colors.surface)
            .border_b_1()
            .border_color(colors.border)
            .flex()
            .flex_row()
            .justify_between()
            .items_center()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(colors.fg)
                            .child(header_summary),
                    )
                    .child(
                        Badge::new(if self.config.toss.is_configured() {
                            "Toss 키 OK"
                        } else {
                            "Toss 미설정"
                        })
                        .tone(if self.config.toss.is_configured() {
                            Tone::Success
                        } else {
                            Tone::Warning
                        })
                        .dot(),
                    )
                    .child(
                        Badge::new(if self.config.claude.is_configured() {
                            "Claude 키 OK"
                        } else {
                            "Claude 미설정"
                        })
                        .tone(if self.config.claude.is_configured() {
                            Tone::Success
                        } else {
                            Tone::Warning
                        })
                        .dot(),
                    )
                    .child(
                        Badge::new(if self.config.openai.is_configured() {
                            "GPT 서브 OK"
                        } else {
                            "GPT 서브 미설정"
                        })
                        .tone(if self.config.openai.is_configured() {
                            Tone::Success
                        } else {
                            Tone::Neutral
                        })
                        .dot(),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_3()
                    .child(filter_group)
                    .child(
                        Button::new("refresh-portfolio-btn", "계좌 새로고침")
                            .primary()
                            .size(ControlSize::Sm)
                            .loading(self.is_fetching)
                            .disabled(self.is_fetching)
                            .on_click(move |_, _, cx| {
                                e_refresh.update(cx, |app, cx| app.refresh_portfolio(cx));
                            }),
                    ),
            );

        let page_content = match self.active_page {
            ActivePage::Dashboard => render_dashboard(self, cx).into_any_element(),
            ActivePage::Portfolio => render_portfolio(self, cx).into_any_element(),
            ActivePage::Strategy => render_strategy(self, cx).into_any_element(),
            ActivePage::Advisor => render_advisor(self, cx).into_any_element(),
            ActivePage::Settings => render_settings(self, cx).into_any_element(),
        };

        let mut content_col = div()
            .id("main-scroll-area")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p_6()
            .flex()
            .flex_col()
            .gap_4();

        if let Some(snap) = &self.active_progress {
            content_col = content_col.child(render_progress_banner(snap, entity.clone(), cx));
        }

        if let Some((is_err, msg)) = &self.status_message {
            content_col = content_col.child(
                div()
                    .px_4()
                    .py_2()
                    .rounded(px(8.0))
                    .border_1()
                    .border_color(if *is_err { colors.danger } else { colors.info })
                    .bg(if *is_err {
                        colors.danger_subtle
                    } else {
                        colors.info_subtle
                    })
                    .text_sm()
                    .text_color(colors.fg)
                    .child(msg.clone()),
            );
        }

        content_col = content_col.child(page_content);

        FocusScope::new(&self.focus_handle)
            .root()
            .size_full()
            .flex()
            .flex_row()
            .bg(colors.bg)
            .text_color(colors.fg)
            .child(sidebar)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_col()
                    .child(top_bar)
                    .child(content_col),
            )
    }
}

fn render_progress_banner(
    snap: &ProgressSnapshot,
    entity: gpui::Entity<PbaiApp>,
    cx: &App,
) -> impl IntoElement {
    let colors = &cx.theme().colors;
    let bar_color = if snap.is_error {
        colors.danger
    } else if snap.is_finished {
        colors.success
    } else {
        colors.info
    };

    let mut stage_row = div().flex().flex_row().flex_wrap().gap_2();
    for st in &snap.stages {
        let (prefix, tone) = match st.status {
            StageStatus::Pending => ("○", Tone::Neutral),
            StageStatus::Running => ("●", Tone::Info),
            StageStatus::Completed => ("✓", Tone::Success),
            StageStatus::Skipped => ("–", Tone::Warning),
            StageStatus::Failed => ("✕", Tone::Danger),
        };
        let label = match &st.detail {
            Some(d) if !d.is_empty() => format!("{prefix} {} ({d})", st.label),
            _ => format!("{prefix} {}", st.label),
        };
        stage_row = stage_row.child(Badge::new(label).tone(tone));
    }

    let elapsed_s = (snap.elapsed_ms as f64) / 1000.0;
    let mut header = div()
        .flex()
        .flex_row()
        .justify_between()
        .items_center()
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
                        .child(format!(
                            "{} — {}",
                            snap.title, snap.active_label
                        )),
                )
                .child(
                    Badge::new(format!(
                        "{}% ({}/{}) · {:.1}s",
                        snap.percent, snap.current_step, snap.total_steps, elapsed_s
                    ))
                    .tone(if snap.is_error {
                        Tone::Danger
                    } else if snap.is_finished {
                        Tone::Success
                    } else {
                        Tone::Info
                    }),
                ),
        );

    if snap.is_finished {
        header = header.child(
            Button::new("dismiss-progress-btn", "닫기")
                .variant(ButtonVariant::Ghost)
                .size(ControlSize::Sm)
                .on_click(move |_, _, cx| {
                    entity.update(cx, |app, cx| app.dismiss_progress(cx));
                }),
        );
    }

    card(colors)
        .border_color(bar_color)
        .gap_2()
        .child(header)
        .child(ratio_bar(snap.percent as f32, bar_color, cx))
        .when_some(snap.detail.clone(), |el, d| {
            el.child(div().text_xs().text_color(colors.fg_muted).child(d))
        })
        .child(stage_row)
}

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("warn")),
        )
        .init();

    gpui_platform::application()
        .with_assets(Assets)
        .run(|cx: &mut App| {
            ely_gpui_component::init(cx).expect("Ely failed to start");
            Theme::set_mode_now(Mode::Dark, cx);

            let bounds = Bounds::centered(None, size(px(1400.0), px(900.0)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            };

            cx.open_window(options, |window, cx| {
                cx.new(|cx| {
                    let app = PbaiApp::new(window, cx);
                    window.focus(&app.focus_handle, cx);
                    app
                })
            })
            .expect("window failed to open");

            cx.activate(true);
        });
}
