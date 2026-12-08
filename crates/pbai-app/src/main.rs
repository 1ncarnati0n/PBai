mod chart;
mod format;
mod runtime;
mod state;
mod theme;
mod views;

use chrono::{Datelike, Timelike, Weekday};
use ely_gpui_component::{
    Assets,
    buttons::{Button, ButtonVariant, IconButton, SegmentedControl},
    data_display::{Badge, Tone},
    layout::{AppShell, Page, Sidebar},
    navigation::{Command, CommandPalette, NavItem},
    primitives::{FocusScope, IconName},
    shell::{StatusBar, StatusBarItem, Toolbar, ToolbarGroup, ToolbarSeparator},
    theme::{ActiveTheme, ControlSize, Radius, TextSize},
    typography::tabular,
};
use gpui::{
    App, AppContext, Bounds, Context, FontWeight, IntoElement, KeyBinding, ParentElement, Render,
    Styled, Window, WindowBounds, WindowOptions, actions, div, prelude::*, px, size,
};
use pbai_core::{MarketColorMode, ProgressSnapshot, StageStatus, ThemePreference};
use tracing_subscriber::EnvFilter;

use crate::format::{fmt_krw, fmt_usd};
use crate::state::{ActivePage, DataSource, PbaiApp, SettingsTab, TrackFilter};
use crate::views::{
    advisor::render_advisor, card, charts::render_charts, dashboard::render_dashboard,
    drawer::render_holding_drawer, portfolio::render_portfolio, quant_lab::render_quant_lab,
    ratio_bar, settings::render_settings, strategy::render_strategy,
};

actions!(pbai, [OpenCommandPalette]);

const NAV_ITEMS: [(ActivePage, &str, IconName); 7] = [
    (ActivePage::Dashboard, "개요", IconName::LayoutDashboard),
    (ActivePage::Portfolio, "보유 종목", IconName::Wallet),
    (ActivePage::QuantLab, "퀀트 랩", IconName::TrendingUp),
    (ActivePage::Charts, "차트", IconName::ChartCandlestick),
    (ActivePage::Strategy, "투자 전략", IconName::Sparkles),
    (ActivePage::Advisor, "어드바이저", IconName::MessageSquare),
    (ActivePage::Settings, "설정", IconName::Settings),
];

fn nav_label(page: ActivePage) -> &'static str {
    NAV_ITEMS
        .iter()
        .find(|(p, _, _)| *p == page)
        .map(|(_, label, _)| *label)
        .unwrap_or("개요")
}

fn page_title(page: ActivePage) -> &'static str {
    match page {
        ActivePage::Dashboard => "포트폴리오 개요",
        ActivePage::Portfolio => "보유 종목",
        ActivePage::QuantLab => "퀀트 랩 · 리밸런싱",
        ActivePage::Charts => "차트 터미널",
        ActivePage::Strategy => "AI 투자 전략",
        ActivePage::Advisor => "AI 어드바이저",
        ActivePage::Settings => "설정",
    }
}

fn page_subtitle(page: ActivePage) -> &'static str {
    match page {
        ActivePage::Dashboard => "2-Track 자산 현황, 환노출 및 투자 원칙 점검",
        ActivePage::Portfolio => "종목별 평가액·손익·30일 추이 및 상세 드로어",
        ActivePage::QuantLab => "정량 리스크 · N×N 상관계수 · Cash-First 리밸런싱 · 백테스트 · 관심종목",
        ActivePage::Charts => "실시간 캔들·기술지표 멀티뷰 워크벤치",
        ActivePage::Strategy => "분기→월간→주간→일간 계층형 전략 리포트",
        ActivePage::Advisor => "IPS·2-Track 컨텍스트 연동 투자 상담",
        ActivePage::Settings => "테마·시세 컬러·API 연결·IPS 투자정책 관리",
    }
}

impl Render for PbaiApp {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let theme_font = theme.font_family.clone();
        let colors = theme.colors.clone();
        let radius_md = theme.radius(Radius::Md);
        let radius_lg = theme.radius(Radius::Lg);
        let text_xs = theme.text_size(TextSize::Xs);
        let text_sm = theme.text_size(TextSize::Sm);
        let text_base = theme.text_size(TextSize::Base);
        let text_md = theme.text_size(TextSize::Md);
        let entity = cx.entity();
        let collapsed = self.ui_prefs.sidebar_collapsed;

        // 1. Sidebar using real Ely `Sidebar` + `NavItem`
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
        let e_theme_cycle = entity.clone();
        let e_market = entity.clone();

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

        let sidebar_bottom = if collapsed {
            div()
                .w_full()
                .flex()
                .flex_col()
                .items_center()
                .gap_1()
                .child(
                    IconButton::new("toggle-theme", theme_icon)
                        .variant(ButtonVariant::Subtle)
                        .size(ControlSize::Md)
                        .tooltip(format!("테마 전환 ({theme_label})"))
                        .on_click(move |_, window, cx| {
                            e_theme_cycle.update(cx, |app, cx| {
                                app.cycle_theme_preference(window, cx);
                            });
                        }),
                )
        } else {
            let theme_options = [
                (ThemePreference::Light, IconName::Sun, "theme-light", "라이트"),
                (ThemePreference::Dark, IconName::Moon, "theme-dark", "다크"),
                (
                    ThemePreference::System,
                    IconName::Monitor,
                    "theme-system",
                    "시스템",
                ),
            ];
            let switcher = div()
                .flex_none()
                .flex()
                .gap_0p5()
                .p_0p5()
                .rounded(radius_lg)
                .border_1()
                .border_color(colors.border)
                .children(theme_options.map(|(pref, icon, id, name)| {
                    let variant = if pref == self.ui_prefs.theme {
                        ButtonVariant::Subtle
                    } else {
                        ButtonVariant::Ghost
                    };
                    let e_pick = entity.clone();
                    IconButton::new(id, icon)
                        .tooltip(name)
                        .variant(variant)
                        .size(ControlSize::Sm)
                        .on_click(move |_, window, cx| {
                            e_pick.update(cx, |app, cx| {
                                app.set_theme_preference(pref, window, cx);
                            });
                        })
                }));

            let next_market = match self.ui_prefs.market_color {
                MarketColorMode::Korea => MarketColorMode::Global,
                MarketColorMode::Global => MarketColorMode::Korea,
            };
            let market_chip = Button::new(
                "sidebar-market-chip",
                self.ui_prefs.market_color.short_label_ko(),
            )
            .variant(ButtonVariant::Outline)
            .size(ControlSize::Sm)
            .on_click(move |_, _, cx| {
                e_market.update(cx, |app, cx| {
                    app.set_market_color_mode(next_market, cx);
                });
            });

            div()
                .w_full()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_2()
                .child(switcher)
                .child(market_chip)
        };

        let mut sidebar_inner = div()
            .size_full()
            .flex()
            .flex_col()
            .justify_between()
            .p_2p5()
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .when(!collapsed, |col| {
                        col.child(
                            div()
                                .px_2()
                                .pb_2()
                                .text_size(text_xs)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(colors.fg_subtle)
                                .child("WORKSPACE"),
                        )
                    })
                    .child(nav_col),
            )
            .child(sidebar_bottom);

        if collapsed {
            sidebar_inner = sidebar_inner.items_center();
        }

        let sidebar = Sidebar::new("pbai-sidebar", collapsed).child(sidebar_inner);

        // 2. Single-row full-width TitleBar with Ely `Toolbar`
        let header_summary = match &self.analytics {
            Some(a) => format!("{} ({})", fmt_krw(a.total_krw), fmt_usd(a.total_usd_equivalent)),
            None => "계좌 연결 대기".to_string(),
        };

        let show_track_filter = matches!(self.active_page, ActivePage::Charts | ActivePage::Portfolio);
        let filter_key = match self.track_filter {
            TrackFilter::All => "all",
            TrackFilter::TrackA => "track_a",
            TrackFilter::TrackB => "track_b",
        };
        let e_filter = entity.clone();
        let e_cmd_open = entity.clone();
        let e_refresh = entity.clone();

        let mut toolbar = Toolbar::new();
        if show_track_filter {
            toolbar = toolbar
                .child(
                    ToolbarGroup::new().child(
                        SegmentedControl::new("top-track-filter", filter_key)
                            .size(ControlSize::Sm)
                            .segment("all", "전체", None)
                            .segment("track_a", "원화 자산", None)
                            .segment("track_b", "달러 자산", None)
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
                    ),
                )
                .child(ToolbarSeparator);
        }
        toolbar = toolbar.child(
            ToolbarGroup::new()
                .child(
                    Button::new("open-cmd-palette-btn", "검색 ⌘K")
                        .icon(IconName::Search)
                        .variant(ButtonVariant::Outline)
                        .size(ControlSize::Sm)
                        .on_click(move |_, _, cx| {
                            e_cmd_open.update(cx, |app, cx| app.toggle_command_palette(cx));
                        }),
                )
                .child(
                    Button::new("refresh-portfolio-btn", "새로고침")
                        .icon(IconName::RefreshCw)
                        .primary()
                        .size(ControlSize::Sm)
                        .loading(self.is_fetching)
                        .disabled(self.is_fetching)
                        .on_click(move |_, _, cx| {
                            e_refresh.update(cx, |app, cx| app.refresh_portfolio(cx));
                        }),
                ),
        );

        let title_bar = div()
            .h(px(44.0))
            .flex_none()
            .px_4()
            .bg(colors.surface)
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
                    .gap_2()
                    .child(
                        IconButton::new("toggle-sidebar-rail", IconName::PanelLeft)
                            .variant(ButtonVariant::Ghost)
                            .size(ControlSize::Sm)
                            .tooltip(if collapsed {
                                "사이드바 펼치기"
                            } else {
                                "사이드바 접기"
                            })
                            .on_click(move |_, _, cx| {
                                e_collapse.update(cx, |app, cx| app.toggle_sidebar_collapsed(cx));
                            }),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text_size(text_md)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(colors.fg)
                            .child("PBai"),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text_size(text_sm)
                            .text_color(colors.fg_subtle)
                            .child("/"),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text_size(text_sm)
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(colors.fg_muted)
                            .child(nav_label(self.active_page)),
                    )
                    .child(ToolbarSeparator)
                    .child(tabular(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_size(text_sm)
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(colors.fg_muted)
                            .child(header_summary),
                    )),
            )
            .child(div().flex_none().child(toolbar));

        // 3. Page Content & Ely `Page` Wrapper
        let page_content = match self.active_page {
            ActivePage::Dashboard => render_dashboard(self, cx).into_any_element(),
            ActivePage::Charts => render_charts(self, cx).into_any_element(),
            ActivePage::Portfolio => render_portfolio(self, cx).into_any_element(),
            ActivePage::QuantLab => render_quant_lab(self, cx).into_any_element(),
            ActivePage::Strategy => render_strategy(self, cx).into_any_element(),
            ActivePage::Advisor => render_advisor(self, cx).into_any_element(),
            ActivePage::Settings => render_settings(self, cx).into_any_element(),
        };

        let _ = radius_md;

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
                .child(
                    div().w_full().max_w(px(1280.0)).mx_auto().child(
                        Page::new(page_title(self.active_page))
                            .subtitle(page_subtitle(self.active_page))
                            .child(page_content),
                    ),
                )
                .into_any_element()
        };

        let now_utc = chrono::Utc::now();
        let krx_dt = now_utc + chrono::Duration::hours(9);
        let krx_is_weekday = !matches!(krx_dt.weekday(), Weekday::Sat | Weekday::Sun);
        let krx_min = krx_dt.hour() * 60 + krx_dt.minute();
        let krx_open = krx_is_weekday && (9 * 60..=15 * 60 + 30).contains(&krx_min);

        let nyse_dt = now_utc - chrono::Duration::hours(5);
        let nyse_is_weekday = !matches!(nyse_dt.weekday(), Weekday::Sat | Weekday::Sun);
        let us_min = nyse_dt.hour() * 60 + nyse_dt.minute();
        let nyse_open = nyse_is_weekday && (9 * 60 + 30..=16 * 60).contains(&us_min);

        let market_status_text = format!(
            "KRX {} · US {}",
            if krx_open { "열림" } else { "마감" },
            if nyse_open { "열림" } else { "마감" }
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
            .map(|a| format!("USD/KRW {}", a.fx_usd_krw))
            .unwrap_or_else(|| "USD/KRW —".to_string());

        let status_bar = StatusBar::new()
            .left(
                StatusBarItem::new("sb-readonly")
                    .icon(IconName::Shield)
                    .label("조회 전용")
                    .tooltip("매매/이체 기능이 없는 안전한 조회 전용 모드입니다"),
            )
            .left(StatusBarItem::new("sb-markets").label(market_status_text))
            .left(
                StatusBarItem::new("sb-keys")
                    .label(format!("API {configured_keys}/3"))
                    .tooltip("클릭하여 API 연동 상태 확인")
                    .on_click(move |_, _, cx| {
                        e_status_api.update(cx, |app, cx| {
                            app.settings_tab = SettingsTab::ApiKeys;
                            app.active_page = ActivePage::Settings;
                            cx.notify();
                        });
                    }),
            )
            .left(
                StatusBarItem::new("sb-source")
                    .label(match self.data_source {
                        DataSource::Live => "LIVE",
                        DataSource::Mock => "MOCK",
                    })
                    .tooltip("클릭하여 실계좌 / 시뮬레이션 전환")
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
                            app.settings_tab = SettingsTab::Appearance;
                            app.active_page = ActivePage::Settings;
                            cx.notify();
                        });
                    }),
            );

        let cmd_overlay = if self.command_palette_open {
            Some(self.render_command_palette(entity.clone()))
        } else {
            None
        };
        let drawer_overlay = self
            .drawer_symbol
            .as_deref()
            .map(|sym| render_holding_drawer(self, sym, cx));
        let floating_notifs = self.render_floating_notifications(entity.clone(), cx);

        let shell = AppShell::new()
            .title_bar(title_bar)
            .sidebar(sidebar)
            .status_bar(status_bar)
            .child(body_area);

        FocusScope::new(&self.focus_handle)
            .root()
            .size_full()
            .child(
                div()
                    .relative()
                    .size_full()
                    .font_family(theme_font)
                    .text_size(text_base)
                    .bg(colors.bg)
                    .text_color(colors.fg)
                    .on_action(cx.listener(|this, _: &OpenCommandPalette, _, cx| {
                        this.toggle_command_palette(cx);
                    }))
                    .child(shell)
                    .when_some(floating_notifs, |root, stack| root.child(stack))
                    .when_some(drawer_overlay, |root, sheet| root.child(sheet))
                    .when_some(cmd_overlay, |root, palette| root.child(palette)),
            )
    }
}

impl PbaiApp {
    fn render_command_palette(&self, entity: gpui::Entity<PbaiApp>) -> impl IntoElement {
        let e_close = entity.clone();
        let e_run = entity;

        let holding_cmds: Vec<Command> = self
            .analytics
            .as_ref()
            .map(|a| {
                a.holdings
                    .iter()
                    .map(|h| {
                        Command::new(
                            format!("sym:{}", h.symbol),
                            format!("{} ({}) · {}", h.name, h.symbol, h.track.label()),
                        )
                        .icon(IconName::ChartCandlestick)
                    })
                    .collect()
            })
            .unwrap_or_default();

        let nav_cmds = [
            Command::new("nav:dashboard", "개요 · 포트폴리오 현황").icon(IconName::LayoutDashboard),
            Command::new("nav:portfolio", "보유 종목 · 전체 목록").icon(IconName::Wallet),
            Command::new("nav:quant", "퀀트 랩 · 리스크·리밸런싱·백테스트").icon(IconName::TrendingUp),
            Command::new("nav:charts", "차트 터미널 · 실시간 지표").icon(IconName::ChartCandlestick),
            Command::new("nav:strategy", "AI 투자 전략 리포트").icon(IconName::Sparkles),
            Command::new("nav:advisor", "AI 어드바이저 상담").icon(IconName::MessageSquare),
            Command::new("nav:settings", "설정 · 테마 및 IPS 투자정책").icon(IconName::Settings),
        ];

        let action_cmds = [
            Command::new("act:refresh", "최신 계좌 스냅샷 새로고침").icon(IconName::RefreshCw),
            Command::new("act:daily", "오늘의 AI 일간 전략 분석 실행").icon(IconName::Sparkles),
            Command::new("act:theme", "테마 모드 전환 (라이트 / 시스템 / 다크)")
                .icon(IconName::Sun),
        ];

        let mut palette = CommandPalette::new("pbai-cmd-palette", move |_, cx| {
            e_close.update(cx, |app, cx| {
                app.command_palette_open = false;
                cx.notify();
            });
        })
        .recent(self.recent_commands.iter().cloned())
        .on_run(move |value, window, cx| {
            let val = value.to_string();
            e_run.update(cx, |app, cx| {
                app.run_command_palette_item(&val, window, cx);
            });
        });

        if !holding_cmds.is_empty() {
            palette = palette.group("보유 종목", holding_cmds);
        }
        palette
            .group("화면 이동", nav_cmds)
            .group("빠른 실행", action_cmds)
    }

    fn render_floating_notifications(
        &self,
        entity: gpui::Entity<PbaiApp>,
        cx: &App,
    ) -> Option<gpui::AnyElement> {
        if self.active_progress.is_none() && self.toasts.is_empty() {
            return None;
        }
        let colors = &cx.theme().colors;
        let radius_md = cx.theme().radius(Radius::Md);

        let mut stack = div()
            .absolute()
            .top(px(56.0))
            .right(px(16.0))
            .w(px(360.0))
            .flex()
            .flex_col()
            .gap_2();

        if let Some(snap) = &self.active_progress {
            stack = stack.child(
                div()
                    .occlude()
                    .shadow_md()
                    .child(render_progress_banner(snap, entity.clone(), cx)),
            );
        }

        for toast in self.toasts.iter().rev() {
            let toast_id = toast.id;
            let e_dismiss = entity.clone();
            let accent = if toast.is_error {
                colors.danger
            } else {
                colors.info
            };
            let bg = if toast.is_error {
                colors.danger_subtle
            } else {
                colors.surface
            };
            let label = if toast.is_error { "오류" } else { "알림" };
            let badge_tone = if toast.is_error {
                Tone::Danger
            } else {
                Tone::Info
            };

            stack = stack.child(
                div()
                    .id(gpui::SharedString::from(format!("pbai-toast-{toast_id}")))
                    .occlude()
                    .shadow_md()
                    .rounded(radius_md)
                    .border_1()
                    .border_color(if toast.is_error {
                        colors.danger
                    } else {
                        colors.border
                    })
                    .bg(bg)
                    .overflow_hidden()
                    .flex()
                    .flex_row()
                    .items_stretch()
                    .child(div().w(px(3.0)).flex_none().bg(accent))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .px_3()
                            .py_2()
                            .flex()
                            .flex_row()
                            .items_start()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .child(
                                        div()
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .gap_1p5()
                                            .child(Badge::new(label).tone(badge_tone)),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(colors.fg)
                                            .child(toast.message.clone()),
                                    ),
                            )
                            .child(
                                IconButton::new(
                                    gpui::SharedString::from(format!("dismiss-toast-{toast_id}")),
                                    IconName::X,
                                )
                                .variant(ButtonVariant::Ghost)
                                .size(ControlSize::Sm)
                                .tooltip("알림 닫기")
                                .on_click(move |_, _, cx| {
                                    e_dismiss.update(cx, |app, cx| app.dismiss_toast(toast_id, cx));
                                }),
                            ),
                    ),
            );
        }

        Some(stack.into_any_element())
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
        .flex_wrap()
        .justify_between()
        .items_center()
        .gap_1p5()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_1p5()
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.fg)
                        .child(format!("{} — {}", snap.title, snap.active_label)),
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
            cx.bind_keys([KeyBinding::new(
                ely_gpui_component::secondary!("k"),
                OpenCommandPalette,
                None,
            )]);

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

#[cfg(test)]
mod tests {
    #[test]
    fn command_palette_keybinding_parses() {
        assert!(gpui::Keystroke::parse(ely_gpui_component::secondary!("k")).is_ok());
    }
}
