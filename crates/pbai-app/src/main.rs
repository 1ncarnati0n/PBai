mod chart;
mod format;
mod runtime;
mod state;
mod views;

use chrono::{Datelike, Timelike, Weekday};
use ely_gpui_component::{
    Assets,
    buttons::{Button, ButtonVariant, IconButton, SegmentedControl},
    data_display::{Badge, Tone},
    navigation::NavItem,
    primitives::{FocusScope, IconName},
    shell::{StatusBar, StatusBarItem},
    theme::{ActiveTheme, ControlSize},
};
use gpui::{
    App, AppContext, Bounds, Context, FontWeight, IntoElement, ParentElement, Render, Styled,
    Window, WindowBounds, WindowOptions, div, prelude::*, px, size,
};
use pbai_core::{ProgressSnapshot, StageStatus, ThemePreference};
use tracing_subscriber::EnvFilter;

use crate::format::{fmt_krw, fmt_usd};
use crate::state::{ActivePage, DataSource, PbaiApp, TrackFilter};
use crate::views::{
    advisor::render_advisor, card, charts::render_charts, dashboard::render_dashboard,
    portfolio::render_portfolio, ratio_bar, settings::render_settings, strategy::render_strategy,
};

const NAV_ITEMS: [(ActivePage, &str, IconName); 6] = [
    (ActivePage::Dashboard, "대시보드", IconName::LayoutDashboard),
    (ActivePage::Charts, "차트 터미널", IconName::ChartCandlestick),
    (ActivePage::Portfolio, "포트폴리오", IconName::Wallet),
    (ActivePage::Strategy, "전략 센터", IconName::Sparkles),
    (ActivePage::Advisor, "AI 어드바이저", IconName::MessageSquare),
    (ActivePage::Settings, "설정 & IPS", IconName::Settings),
];

fn page_title(page: ActivePage) -> &'static str {
    match page {
        ActivePage::Dashboard => "대시보드",
        ActivePage::Charts => "차트 터미널",
        ActivePage::Portfolio => "포트폴리오",
        ActivePage::Strategy => "전략 센터",
        ActivePage::Advisor => "AI 어드바이저",
        ActivePage::Settings => "설정 & IPS",
    }
}

impl Render for PbaiApp {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors.clone();
        let mono = cx.theme().mono_family.clone();
        let entity = cx.entity();
        let collapsed = self.ui_prefs.sidebar_collapsed;

        let mut nav_col = div().w_full().flex().flex_col().gap_1();
        if collapsed {
            nav_col = nav_col.items_center();
        }
        for (idx, (page, label, icon)) in NAV_ITEMS.iter().copied().enumerate() {
            let active = self.active_page == page;
            let e = entity.clone();
            nav_col = nav_col.child(
                NavItem::new(("nav-item", idx), icon, label)
                    .active(active)
                    .folded(collapsed)
                    .on_click(move |_, cx| {
                        e.update(cx, |app, cx| {
                            app.active_page = page;
                            cx.notify();
                        });
                    }),
            );
        }

        let e_collapse = entity.clone();
        let e_source = entity.clone();
        let e_theme = entity.clone();
        let e_reload = entity.clone();

        let theme_icon = match self.ui_prefs.theme {
            ThemePreference::Light => IconName::Sun,
            ThemePreference::System => IconName::Monitor,
            ThemePreference::Dark => IconName::Moon,
        };
        let theme_label = format!(
            "{} · {}",
            self.ui_prefs.theme.label_ko(),
            self.ui_prefs.market_color.short_label_ko()
        );
        let source_label = match self.data_source {
            DataSource::Live => "소스: LIVE",
            DataSource::Mock => "소스: MOCK",
        };

        let header_row = if collapsed {
            div()
                .w_full()
                .flex()
                .justify_center()
                .child(
                    IconButton::new("toggle-sidebar-rail", IconName::PanelLeft)
                        .variant(ButtonVariant::Ghost)
                        .size(ControlSize::Md)
                        .tooltip("사이드바 펼치기")
                        .on_click(move |_, _, cx| {
                            e_collapse.update(cx, |app, cx| app.toggle_sidebar_collapsed(cx));
                        }),
                )
        } else {
            div()
                .w_full()
                .flex()
                .flex_row()
                .justify_between()
                .items_center()
                .px_1()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text_lg()
                                .font_weight(FontWeight::BOLD)
                                .text_color(colors.fg)
                                .child("PBai"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(colors.fg_muted)
                                .child("2-Track Quant"),
                        ),
                )
                .child(
                    IconButton::new("toggle-sidebar-rail", IconName::PanelLeft)
                        .variant(ButtonVariant::Ghost)
                        .size(ControlSize::Md)
                        .tooltip("사이드바 접기")
                        .on_click(move |_, _, cx| {
                            e_collapse.update(cx, |app, cx| app.toggle_sidebar_collapsed(cx));
                        }),
                )
        };

        let mut sidebar_bottom = div().w_full().flex().flex_col().gap_1p5();
        if collapsed {
            sidebar_bottom = sidebar_bottom
                .items_center()
                .child(
                    IconButton::new("toggle-source", IconName::RefreshCw)
                        .variant(ButtonVariant::Secondary)
                        .size(ControlSize::Md)
                        .tooltip(source_label)
                        .on_click(move |_, _, cx| {
                            e_source.update(cx, |app, cx| app.toggle_data_source(cx));
                        }),
                )
                .child(
                    IconButton::new("toggle-theme", theme_icon)
                        .variant(ButtonVariant::Secondary)
                        .size(ControlSize::Md)
                        .tooltip(format!("테마 전환 ({theme_label})"))
                        .on_click(move |_, window, cx| {
                            e_theme.update(cx, |app, cx| {
                                app.cycle_theme_preference(window, cx);
                            });
                        }),
                )
                .child(
                    IconButton::new("sidebar-reload-env", IconName::Settings)
                        .variant(ButtonVariant::Ghost)
                        .size(ControlSize::Md)
                        .tooltip(".env 설정 리로드")
                        .on_click(move |_, _, cx| {
                            e_reload.update(cx, |app, cx| app.reload_env(cx));
                        }),
                );
        } else {
            sidebar_bottom = sidebar_bottom
                .child(
                    Button::new("toggle-source", source_label)
                        .icon(IconName::RefreshCw)
                        .variant(ButtonVariant::Secondary)
                        .size(ControlSize::Sm)
                        .full_width()
                        .on_click(move |_, _, cx| {
                            e_source.update(cx, |app, cx| app.toggle_data_source(cx));
                        }),
                )
                .child(
                    Button::new("toggle-theme", theme_label.clone())
                        .icon(theme_icon)
                        .variant(ButtonVariant::Secondary)
                        .size(ControlSize::Sm)
                        .full_width()
                        .on_click(move |_, window, cx| {
                            e_theme.update(cx, |app, cx| {
                                app.cycle_theme_preference(window, cx);
                            });
                        }),
                )
                .child(
                    Button::new("sidebar-reload-env", ".env 리로드")
                        .icon(IconName::Settings)
                        .variant(ButtonVariant::Ghost)
                        .size(ControlSize::Sm)
                        .full_width()
                        .on_click(move |_, _, cx| {
                            e_reload.update(cx, |app, cx| app.reload_env(cx));
                        }),
                );
        }

        let sidebar = div()
            .w(px(if collapsed { 56.0 } else { 200.0 }))
            .h_full()
            .flex_none()
            .bg(colors.bg)
            .border_r_1()
            .border_color(colors.border)
            .p_2()
            .flex()
            .flex_col()
            .justify_between()
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(header_row)
                    .child(nav_col),
            )
            .child(sidebar_bottom);

        let header_summary = match &self.analytics {
            Some(a) => format!("{} ({})", fmt_krw(a.total_krw), fmt_usd(a.total_usd_equivalent)),
            None => "계좌 데이터 미조회".to_string(),
        };

        let show_track_filter = matches!(self.active_page, ActivePage::Charts | ActivePage::Portfolio);
        let filter_key = match self.track_filter {
            TrackFilter::All => "all",
            TrackFilter::TrackA => "track_a",
            TrackFilter::TrackB => "track_b",
        };
        let e_filter = entity.clone();

        let mut right_bar = div().flex_none().flex().flex_row().items_center().gap_2();
        if show_track_filter {
            right_bar = right_bar.child(
                SegmentedControl::new("top-track-filter", filter_key)
                    .size(ControlSize::Sm)
                    .segment("all", "전체", None)
                    .segment("track_a", "Track A", None)
                    .segment("track_b", "Track B", None)
                    .on_change(move |val, _, cx| {
                        let next = match val.as_ref() {
                            "track_a" => TrackFilter::TrackA,
                            "track_b" => TrackFilter::TrackB,
                            _ => TrackFilter::All,
                        };
                        e_filter.update(cx, |app, cx| {
                            app.track_filter = next;
                            cx.notify();
                        });
                    }),
            );
        }

        let e_refresh = entity.clone();
        right_bar = right_bar.child(
            Button::new("refresh-portfolio-btn", "새로고침")
                .icon(IconName::RefreshCw)
                .primary()
                .size(ControlSize::Sm)
                .loading(self.is_fetching)
                .disabled(self.is_fetching)
                .on_click(move |_, _, cx| {
                    e_refresh.update(cx, |app, cx| app.refresh_portfolio(cx));
                }),
        );

        let top_bar = div()
            .h(px(46.0))
            .flex_none()
            .px_4()
            .bg(colors.bg)
            .border_b_1()
            .border_color(colors.border)
            .flex()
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
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .flex_none()
                            .text_sm()
                            .font_weight(FontWeight::BOLD)
                            .text_color(colors.fg)
                            .child(page_title(self.active_page)),
                    )
                    .child(div().w_px().h(px(14.0)).bg(colors.border))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .font_family(mono)
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(colors.fg_muted)
                            .child(header_summary),
                    ),
            )
            .child(right_bar);

        let page_content = match self.active_page {
            ActivePage::Dashboard => render_dashboard(self, cx).into_any_element(),
            ActivePage::Charts => render_charts(self, cx).into_any_element(),
            ActivePage::Portfolio => render_portfolio(self, cx).into_any_element(),
            ActivePage::Strategy => render_strategy(self, cx).into_any_element(),
            ActivePage::Advisor => render_advisor(self, cx).into_any_element(),
            ActivePage::Settings => render_settings(self, cx).into_any_element(),
        };

        let mut banner_col = div().flex_none().flex().flex_col().gap_2();
        if self.active_progress.is_some() || self.status_message.is_some() {
            banner_col = banner_col.px_4().pt_3();
        }
        if let Some(snap) = &self.active_progress {
            banner_col = banner_col.child(render_progress_banner(snap, entity.clone(), cx));
        }
        if let Some((is_err, msg)) = &self.status_message {
            let e_dismiss = entity.clone();
            banner_col = banner_col.child(
                div()
                    .px_3()
                    .py_1p5()
                    .rounded(px(8.0))
                    .border_1()
                    .border_color(if *is_err { colors.danger } else { colors.info })
                    .bg(if *is_err {
                        colors.danger_subtle
                    } else {
                        colors.info_subtle
                    })
                    .flex()
                    .flex_row()
                    .justify_between()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_xs()
                            .text_color(colors.fg)
                            .child(msg.clone()),
                    )
                    .child(
                        IconButton::new("dismiss-status-btn", IconName::X)
                            .variant(ButtonVariant::Ghost)
                            .size(ControlSize::Sm)
                            .tooltip("알림 닫기")
                            .on_click(move |_, _, cx| {
                                e_dismiss.update(cx, |app, cx| app.dismiss_status(cx));
                            }),
                    ),
            );
        }

        let fixed_viewport = matches!(self.active_page, ActivePage::Charts | ActivePage::Advisor);
        let body_area = if fixed_viewport {
            div()
                .flex_1()
                .min_h_0()
                .overflow_hidden()
                .p_3()
                .flex()
                .flex_col()
                .child(page_content)
                .into_any_element()
        } else {
            div()
                .id("main-scroll-area")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .p_5()
                .flex()
                .flex_col()
                .gap_4()
                .child(page_content)
                .into_any_element()
        };

        let now_utc = chrono::Utc::now();
        let krx_dt = now_utc + chrono::Duration::hours(9);
        let krx_weekday = krx_dt.weekday();
        let krx_is_weekday = !matches!(krx_weekday, Weekday::Sat | Weekday::Sun);
        let krx_min = krx_dt.hour() * 60 + krx_dt.minute();
        let krx_open = krx_is_weekday && (9 * 60..=15 * 60 + 30).contains(&krx_min);

        let nyse_dt = now_utc - chrono::Duration::hours(5);
        let nyse_weekday = nyse_dt.weekday();
        let nyse_is_weekday = !matches!(nyse_weekday, Weekday::Sat | Weekday::Sun);
        let us_min = nyse_dt.hour() * 60 + nyse_dt.minute();
        let nyse_open = nyse_is_weekday && (9 * 60 + 30..=16 * 60).contains(&us_min);

        let market_status_text = format!(
            "KRX {} · NYSE {}",
            if krx_open { "장중" } else { "휴장" },
            if nyse_open { "개장" } else { "휴장" }
        );
        let configured_keys = [
            self.config.toss.is_configured(),
            self.config.claude.is_configured(),
            self.config.openai.is_configured(),
        ]
        .into_iter()
        .filter(|b| *b)
        .count();
        let e_status_api = entity.clone();
        let e_status_source = entity.clone();
        let e_status_theme = entity.clone();
        let fx_rate_str = self
            .analytics
            .as_ref()
            .map(|a| format!("USD/KRW {}원", a.fx_usd_krw))
            .unwrap_or_else(|| "USD/KRW -".to_string());

        let status_bar = StatusBar::new()
            .left(
                StatusBarItem::new("sb-readonly")
                    .icon(IconName::Shield)
                    .label("Read-Only")
                    .tooltip("주문/이체 API가 없는 읽기 전용 모드입니다"),
            )
            .left(StatusBarItem::new("sb-markets").label(market_status_text))
            .left(
                StatusBarItem::new("sb-keys")
                    .label(format!("API {configured_keys}/3"))
                    .tooltip("Toss · Claude · OpenAI 키 상태 (클릭 시 설정 이동)")
                    .on_click(move |_, _, cx| {
                        e_status_api.update(cx, |app, cx| {
                            app.settings_tab = crate::state::SettingsTab::ApiKeys;
                            app.active_page = ActivePage::Settings;
                            cx.notify();
                        });
                    }),
            )
            .left(
                StatusBarItem::new("sb-source")
                    .label(match self.data_source {
                        DataSource::Live => "Toss LIVE",
                        DataSource::Mock => "Mock",
                    })
                    .tooltip("클릭하여 LIVE / MOCK 전환")
                    .on_click(move |_, _, cx| {
                        e_status_source.update(cx, |app, cx| app.toggle_data_source(cx));
                    }),
            )
            .right(StatusBarItem::new("sb-fx").label(fx_rate_str))
            .right(
                StatusBarItem::new("sb-ui-prefs")
                    .icon(theme_icon)
                    .label(theme_label)
                    .tooltip("클릭하여 화면·테마 설정 열기")
                    .on_click(move |_, _, cx| {
                        e_status_theme.update(cx, |app, cx| {
                            app.settings_tab = crate::state::SettingsTab::Appearance;
                            app.active_page = ActivePage::Settings;
                            cx.notify();
                        });
                    }),
            );

        FocusScope::new(&self.focus_handle)
            .root()
            .size_full()
            .flex()
            .flex_row()
            .bg(colors.sunken)
            .text_color(colors.fg)
            .child(sidebar)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_col()
                    .bg(colors.sunken)
                    .child(top_bar)
                    .child(banner_col)
                    .child(body_area)
                    .child(status_bar),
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
