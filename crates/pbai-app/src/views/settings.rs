use ely_gpui_component::{
    buttons::{Button, ButtonVariant, SegmentedControl},
    data_display::{Badge, Tone},
    forms::{Choice, Input, Select},
    navigation::Tabs,
    primitives::IconName,
    theme::{ActiveTheme, ControlSize},
};
use gpui::{Context, FontWeight, IntoElement, ParentElement, Styled, div, px};

use pbai_core::{AgentPreset, AgentRole, LlmProvider, MarketColorMode, ThemePreference, UiDensity};
use rust_decimal::dec;

use crate::format::fmt_krw;
use crate::state::{PbaiApp, SettingsTab};
use crate::views::{card, effort_choices, market_pl_color, model_choices, parse_effort, sub_panel};

pub fn render_settings(app: &PbaiApp, cx: &mut Context<PbaiApp>) -> impl IntoElement {
    let colors = cx.theme().colors.clone();
    let entity = cx.entity();
    let e_tab = entity.clone();

    let tabs = Tabs::new(
        "settings-subtabs",
        [
            Choice::new(SettingsTab::Appearance.as_str(), "화면 · 테마")
                .icon(IconName::Sun),
            Choice::new(SettingsTab::ApiKeys.as_str(), "API · 연결")
                .icon(IconName::Key),
            Choice::new(SettingsTab::IpsPolicy.as_str(), "IPS 투자정책")
                .icon(IconName::SlidersHorizontal),
            Choice::new(SettingsTab::Agents.as_str(), "AI 에이전트")
                .icon(IconName::Sparkles),
        ],
        app.settings_tab.as_str(),
    )
    .on_change(move |val, _, cx| {
        let next = SettingsTab::from_str_lossy(val.as_ref());
        e_tab.update(cx, |app, cx| {
            app.settings_tab = next;
            cx.notify();
        });
    });

    let body = match app.settings_tab {
        SettingsTab::Appearance => {
            render_appearance_tab(app, &colors, entity).into_any_element()
        }
        SettingsTab::ApiKeys => render_api_tab(app, &colors, entity).into_any_element(),
        SettingsTab::IpsPolicy => render_ips_tab(app, &colors, entity, cx).into_any_element(),
        SettingsTab::Agents => render_agents_tab(app, &colors, entity).into_any_element(),
    };

    div()
        .w_full()
        .max_w(px(980.0))
        .flex()
        .flex_col()
        .gap_4()
        .child(tabs)
        .child(body)
}

fn render_appearance_tab(
    app: &PbaiApp,
    colors: &ely_gpui_component::theme::Palette,
    entity: gpui::Entity<PbaiApp>,
) -> impl IntoElement {
    let e_theme_seg = entity.clone();
    let e_market_seg = entity.clone();
    let e_density_seg = entity.clone();
    let e_hc = entity.clone();
    let e_cb = entity;

    let up_preview_color = market_pl_color(dec!(3.42), app.ui_prefs.market_color, colors);
    let down_preview_color = market_pl_color(dec!(-1.85), app.ui_prefs.market_color, colors);

    card(colors)
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .justify_between()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .text_base()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(colors.fg)
                                .child("화면 · 테마 · 시세 표시 설정"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(colors.fg_muted)
                                .child("기본은 라이트 모드 + 한국식 시세 컬러이며, 변경 즉시 반영되고 SQLite에 자동 저장됩니다."),
                        ),
                )
                .child(
                    div().flex_none().child(
                        Badge::new(format!(
                            "{} · {} · {}",
                            app.ui_prefs.theme.label_ko(),
                            app.ui_prefs.market_color.short_label_ko(),
                            app.ui_prefs.density.label_ko()
                        ))
                        .tone(Tone::Info),
                    ),
                ),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .gap_3()
                .child(
                    sub_panel(colors)
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(colors.fg_muted)
                                .child("컬러 테마 (기본: 라이트 · OS 연동 지원)"),
                        )
                        .child(
                            div().min_w_0().child(
                                SegmentedControl::new(
                                    "settings-theme-mode",
                                    app.ui_prefs.theme.as_str(),
                                )
                                .size(ControlSize::Sm)
                                .segment(
                                    ThemePreference::Light.as_str(),
                                    "라이트",
                                    Some(IconName::Sun),
                                )
                                .segment(
                                    ThemePreference::System.as_str(),
                                    "시스템",
                                    Some(IconName::Monitor),
                                )
                                .segment(
                                    ThemePreference::Dark.as_str(),
                                    "다크",
                                    Some(IconName::Moon),
                                )
                                .on_change(move |val, window, cx| {
                                    let pref = ThemePreference::from_str_lossy(val.as_ref());
                                    e_theme_seg.update(cx, |app, cx| {
                                        app.set_theme_preference(pref, window, cx);
                                    });
                                }),
                            ),
                        ),
                )
                .child(
                    sub_panel(colors)
                        .flex_1()
                        .min_w_0()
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
                                        .child("시세 · 손익 컬러"),
                                )
                                .child(
                                    div()
                                        .flex_none()
                                        .flex()
                                        .flex_row()
                                        .gap_2()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(
                                            div()
                                                .text_color(up_preview_color)
                                                .child("▲ +3.42%"),
                                        )
                                        .child(
                                            div()
                                                .text_color(down_preview_color)
                                                .child("▼ -1.85%"),
                                        ),
                                ),
                        )
                        .child(
                            div().min_w_0().child(
                                SegmentedControl::new(
                                    "settings-market-color",
                                    app.ui_prefs.market_color.as_str(),
                                )
                                .size(ControlSize::Sm)
                                .segment(
                                    MarketColorMode::Korea.as_str(),
                                    "한국식 (빨강↑·파랑↓)",
                                    None,
                                )
                                .segment(
                                    MarketColorMode::Global.as_str(),
                                    "글로벌 (초록↑·빨강↓)",
                                    None,
                                )
                                .on_change(move |val, _, cx| {
                                    let mode = MarketColorMode::from_str_lossy(val.as_ref());
                                    e_market_seg.update(cx, |app, cx| {
                                        app.set_market_color_mode(mode, cx);
                                    });
                                }),
                            ),
                        ),
                ),
        )
        .child(
            sub_panel(colors)
                .flex_row()
                .flex_wrap()
                .justify_between()
                .items_center()
                .gap_3()
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_3()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(colors.fg_muted)
                                .child("화면 밀도"),
                        )
                        .child(
                            div().min_w_0().child(
                                SegmentedControl::new(
                                    "settings-ui-density",
                                    app.ui_prefs.density.as_str(),
                                )
                                .size(ControlSize::Sm)
                                .segment(UiDensity::Compact.as_str(), "컴팩트", None)
                                .segment(UiDensity::Standard.as_str(), "표준", None)
                                .segment(UiDensity::Comfortable.as_str(), "여유", None)
                                .on_change(move |val, _, cx| {
                                    let density = UiDensity::from_str_lossy(val.as_ref());
                                    e_density_seg.update(cx, |app, cx| {
                                        app.set_ui_density(density, cx);
                                    });
                                }),
                            ),
                        ),
                )
                .child(
                    div()
                        .flex_none()
                        .flex()
                        .flex_row()
                        .gap_2()
                        .child(
                            Button::new(
                                "toggle-high-contrast",
                                if app.ui_prefs.high_contrast {
                                    "고대비: 켜짐"
                                } else {
                                    "고대비: 꺼짐"
                                },
                            )
                            .variant(if app.ui_prefs.high_contrast {
                                ButtonVariant::Primary
                            } else {
                                ButtonVariant::Secondary
                            })
                            .size(ControlSize::Sm)
                            .on_click(move |_, _, cx| {
                                e_hc.update(cx, |app, cx| app.toggle_high_contrast(cx));
                            }),
                        )
                        .child(
                            Button::new(
                                "toggle-color-blind",
                                if app.ui_prefs.color_blind_safe {
                                    "색맹 친화 차트: 켜짐"
                                } else {
                                    "색맹 친화 차트: 꺼짐"
                                },
                            )
                            .variant(if app.ui_prefs.color_blind_safe {
                                ButtonVariant::Primary
                            } else {
                                ButtonVariant::Secondary
                            })
                            .size(ControlSize::Sm)
                            .on_click(move |_, _, cx| {
                                e_cb.update(cx, |app, cx| app.toggle_color_blind_safe(cx));
                            }),
                        ),
                ),
        )
}

fn render_api_tab(
    app: &PbaiApp,
    colors: &ely_gpui_component::theme::Palette,
    entity: gpui::Entity<PbaiApp>,
) -> impl IntoElement {
    let e_reload = entity.clone();
    let e_test_toss = entity.clone();
    let e_apply_key = entity.clone();
    let e_apply_openai_key = entity;

    card(colors)
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .justify_between()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .text_base()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.fg)
                        .child("API 키 & 환경설정 (.env 기반 + 세션 오버라이드)"),
                )
                .child(
                    div()
                        .flex_none()
                        .flex()
                        .flex_row()
                        .gap_2()
                        .child(
                            Button::new("settings-reload-env", ".env 리로드")
                                .variant(ButtonVariant::Secondary)
                                .size(ControlSize::Sm)
                                .on_click(move |_, _, cx| {
                                    e_reload.update(cx, |app, cx| app.reload_env(cx));
                                }),
                        )
                        .child(
                            Button::new("settings-test-toss", "토스 연결 테스트")
                                .variant(ButtonVariant::Secondary)
                                .size(ControlSize::Sm)
                                .on_click(move |_, _, cx| {
                                    e_test_toss
                                        .update(cx, |app, cx| app.test_toss_connection(cx));
                                }),
                        ),
                ),
        )
        // 2x2 Grid prevents 1280px overflow on long labels / db_path
        .child(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap_3()
                        .child(status_pill(
                            "토스증권 Open API (Read-Only)",
                            app.config.toss.is_configured(),
                            colors,
                        ))
                        .child(status_pill(
                            "Claude API 키",
                            app.config.claude.is_configured(),
                            colors,
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap_3()
                        .child(status_pill(
                            "OpenAI GPT (서브에이전트 전용)",
                            app.config.openai.is_configured(),
                            colors,
                        ))
                        .child(
                            sub_panel(colors)
                                .flex_1()
                                .min_w_0()
                                .flex_row()
                                .justify_between()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .flex_none()
                                        .text_xs()
                                        .text_color(colors.fg_muted)
                                        .child("SQLite DB"),
                                )
                                .child(
                                    div()
                                        .min_w_0()
                                        .truncate()
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(colors.fg)
                                        .child(app.config.storage.db_path.display().to_string()),
                                ),
                        ),
                ),
        )
        .child(
            sub_panel(colors)
                .gap_2()
                .child(
                    div()
                        .text_xs()
                        .text_color(colors.fg_muted)
                        .child("세션 Claude API 키 입력/교체 (메모리에만 임시 보관):"),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap_2()
                        .items_center()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(Input::new(&app.claude_key_input).size(ControlSize::Sm).clearable()),
                        )
                        .child(
                            div().flex_none().child(
                                Button::new("apply-claude-key", "세션 키 적용")
                                    .primary()
                                    .size(ControlSize::Sm)
                                    .on_click(move |_, _, cx| {
                                        e_apply_key.update(cx, |app, cx| {
                                            app.apply_session_claude_key(cx);
                                        });
                                    }),
                            ),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(colors.fg_muted)
                        .child("서브에이전트 전용 OpenAI GPT 키 (Claude·Gemini 제외, 사전 리스크 점검·분류용):"),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap_2()
                        .items_center()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(Input::new(&app.openai_key_input).size(ControlSize::Sm).clearable()),
                        )
                        .child(
                            div().flex_none().child(
                                Button::new("apply-openai-key", "GPT 키 적용")
                                    .variant(ButtonVariant::Secondary)
                                    .size(ControlSize::Sm)
                                    .on_click(move |_, _, cx| {
                                        e_apply_openai_key.update(cx, |app, cx| {
                                            app.apply_session_openai_key(cx);
                                        });
                                    }),
                            ),
                        ),
                ),
        )
}

fn render_ips_tab(
    app: &PbaiApp,
    colors: &ely_gpui_component::theme::Palette,
    entity: gpui::Entity<PbaiApp>,
    cx: &Context<PbaiApp>,
) -> impl IntoElement {
    let mono = cx.theme().mono_family.clone();
    let e_a_minus = entity.clone();
    let e_a_plus = entity.clone();
    let e_contrib_minus = entity.clone();
    let e_contrib_plus = entity.clone();
    let e_fx_low_minus = entity.clone();
    let e_fx_low_plus = entity.clone();
    let e_fx_high_minus = entity.clone();
    let e_fx_high_plus = entity.clone();
    let e_save_ips = entity;

    card(colors)
        .child(
            div()
                .flex()
                .flex_row()
                .justify_between()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .text_base()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.fg)
                        .child("투자정책서 (IPS) — 2-Track 목표 비중 및 환율 기준"),
                )
                .child(
                    div().flex_none().child(
                        Button::new("save-ips-btn", "IPS 저장")
                            .primary()
                            .size(ControlSize::Sm)
                            .on_click(move |_, _, cx| {
                                e_save_ips.update(cx, |app, cx| app.save_ips(cx));
                            }),
                    ),
                ),
        )
        // 2x2 Grid layout for steppers
        .child(
            div()
                .flex()
                .flex_row()
                .gap_3()
                .child(stepper_row(
                    "Track A / Track B 목표 비중",
                    format!(
                        "Track A {}% / Track B {}%",
                        app.ips.target_track_a_pct, app.ips.target_track_b_pct
                    ),
                    "a-minus",
                    "-5%p",
                    move |_, _, cx| {
                        e_a_minus.update(cx, |app, cx| app.adjust_track_target(-5, cx));
                    },
                    "a-plus",
                    "+5%p",
                    move |_, _, cx| {
                        e_a_plus.update(cx, |app, cx| app.adjust_track_target(5, cx));
                    },
                    &mono,
                    colors,
                ))
                .child(stepper_row(
                    "월 정기 적립금",
                    fmt_krw(app.ips.monthly_contribution_krw),
                    "contrib-minus",
                    "-10만",
                    move |_, _, cx| {
                        e_contrib_minus
                            .update(cx, |app, cx| app.adjust_monthly_contribution(-100_000, cx));
                    },
                    "contrib-plus",
                    "+10만",
                    move |_, _, cx| {
                        e_contrib_plus
                            .update(cx, |app, cx| app.adjust_monthly_contribution(100_000, cx));
                    },
                    &mono,
                    colors,
                )),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .gap_3()
                .child(stepper_row(
                    "저환율 기준선 (달러 매집 우대)",
                    format!("{}원 이하", app.ips.fx_low_threshold_krw),
                    "fx-low-minus",
                    "-10원",
                    move |_, _, cx| {
                        e_fx_low_minus.update(cx, |app, cx| app.adjust_fx_threshold(false, -10, cx));
                    },
                    "fx-low-plus",
                    "+10원",
                    move |_, _, cx| {
                        e_fx_low_plus.update(cx, |app, cx| app.adjust_fx_threshold(false, 10, cx));
                    },
                    &mono,
                    colors,
                ))
                .child(stepper_row(
                    "고환율 기준선 (Track A 원화 우대)",
                    format!("{}원 이상", app.ips.fx_high_threshold_krw),
                    "fx-high-minus",
                    "-10원",
                    move |_, _, cx| {
                        e_fx_high_minus.update(cx, |app, cx| app.adjust_fx_threshold(true, -10, cx));
                    },
                    "fx-high-plus",
                    "+10원",
                    move |_, _, cx| {
                        e_fx_high_plus.update(cx, |app, cx| app.adjust_fx_threshold(true, 10, cx));
                    },
                    &mono,
                    colors,
                )),
        )
        .child(
            div()
                .text_xs()
                .text_color(colors.fg_muted)
                .child(format!(
                    "단일 종목 최대 비중 한도: {}% · 총 현금 최소 비중: {}%",
                    app.ips.max_single_holding_pct, app.ips.min_total_cash_pct,
                )),
        )
}

fn render_agents_tab(
    app: &PbaiApp,
    colors: &ely_gpui_component::theme::Palette,
    entity: gpui::Entity<PbaiApp>,
) -> impl IntoElement {
    let e_fetch_models = entity.clone();
    let e_fetch_gpt = entity.clone();
    let e_save_agents = entity.clone();

    let mut agent_rows = div().flex().flex_col().gap_2();
    for (idx, role) in AgentRole::ALL.iter().copied().enumerate() {
        let profile = app.agent_policy.profile_for(role);
        let e_model = entity.clone();
        let e_effort = entity.clone();
        let pool = if role.is_subagent() {
            &app.available_gpt_models
        } else {
            &app.available_models
        };
        let provider_tone = match profile.provider {
            LlmProvider::AnthropicClaude => Tone::Neutral,
            LlmProvider::OpenAiGpt => Tone::Accent,
        };
        agent_rows = agent_rows.child(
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
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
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
                                        .child(role.label_ko()),
                                )
                                .child(Badge::new(profile.provider.label_ko()).tone(provider_tone)),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(colors.fg_muted)
                                .truncate()
                                .child(role.description_ko()),
                        ),
                )
                .child(
                    div()
                        .flex_none()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(
                            div().w(px(240.0)).child(
                                Select::new(
                                    ("settings-model-select", idx),
                                    model_choices(pool, &profile.model_id),
                                )
                                .selected(profile.model_id.clone())
                                .size(ControlSize::Sm)
                                .on_change(move |val, _, cx| {
                                    let next = val.to_string();
                                    e_model.update(cx, |app, cx| {
                                        app.set_agent_model(role, next.clone(), cx);
                                    });
                                }),
                            ),
                        )
                        .child(
                            div().w(px(136.0)).child(
                                Select::new(
                                    ("settings-effort-select", idx),
                                    effort_choices(),
                                )
                                .selected(profile.effort.as_str())
                                .size(ControlSize::Sm)
                                .on_change(move |val, _, cx| {
                                    let next = parse_effort(val.as_ref());
                                    e_effort.update(cx, |app, cx| {
                                        app.set_agent_effort(role, next, cx);
                                    });
                                }),
                            ),
                        ),
                ),
        );
    }

    let mut preset_buttons = div().flex().flex_row().flex_wrap().gap_2();
    for (idx, preset) in [
        AgentPreset::Max,
        AgentPreset::Balanced,
        AgentPreset::Saver,
    ]
    .iter()
    .copied()
    .enumerate()
    {
        let active = app.agent_policy.active_preset == Some(preset);
        let e_p = entity.clone();
        preset_buttons = preset_buttons.child(
            Button::new(("agent-preset", idx), preset.label_ko())
                .variant(if active {
                    ButtonVariant::Primary
                } else {
                    ButtonVariant::Secondary
                })
                .size(ControlSize::Sm)
                .on_click(move |_, _, cx| {
                    e_p.update(cx, |app, cx| app.apply_agent_preset(preset, cx));
                }),
        );
    }

    card(colors)
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .justify_between()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .text_base()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.fg)
                        .child("Claude · GPT 멀티 에이전트 모델 라우팅"),
                )
                .child(
                    div()
                        .flex_none()
                        .flex()
                        .flex_row()
                        .gap_2()
                        .child(
                            Button::new("fetch-claude-models", "Claude 조회")
                                .variant(ButtonVariant::Secondary)
                                .size(ControlSize::Sm)
                                .loading(app.is_loading_models)
                                .disabled(app.is_loading_models)
                                .on_click(move |_, _, cx| {
                                    e_fetch_models.update(cx, |app, cx| {
                                        app.fetch_claude_models(cx);
                                    });
                                }),
                        )
                        .child(
                            Button::new("fetch-gpt-models", "GPT 조회")
                                .variant(ButtonVariant::Secondary)
                                .size(ControlSize::Sm)
                                .loading(app.is_loading_gpt_models)
                                .disabled(app.is_loading_gpt_models)
                                .on_click(move |_, _, cx| {
                                    e_fetch_gpt.update(cx, |app, cx| {
                                        app.fetch_gpt_models(cx);
                                    });
                                }),
                        )
                        .child(
                            Button::new("save-agents-btn", "구성 저장")
                                .primary()
                                .size(ControlSize::Sm)
                                .on_click(move |_, _, cx| {
                                    e_save_agents.update(cx, |app, cx| {
                                        app.save_agent_policy(cx);
                                    });
                                }),
                        ),
                ),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .justify_between()
                .items_center()
                .gap_2()
                .child(preset_buttons)
                .child(
                    Badge::new(format!(
                        "Claude {}종 · GPT {}종",
                        app.available_models.len(),
                        app.available_gpt_models.len()
                    ))
                    .tone(Tone::Neutral),
                ),
        )
        .child(agent_rows)
}

fn status_pill(
    title: &'static str,
    ok: bool,
    colors: &ely_gpui_component::theme::Palette,
) -> impl IntoElement {
    sub_panel(colors)
        .flex_1()
        .min_w_0()
        .flex_row()
        .justify_between()
        .items_center()
        .gap_2()
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_xs()
                .text_color(colors.fg_muted)
                .child(title),
        )
        .child(
            div().flex_none().child(
                Badge::new(if ok { "설정됨" } else { "미설정" })
                    .tone(if ok { Tone::Success } else { Tone::Warning })
                    .dot(),
            ),
        )
}

#[allow(clippy::too_many_arguments)]
fn stepper_row(
    label: &'static str,
    value: String,
    id_minus: &'static str,
    minus_label: &'static str,
    on_minus: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
    id_plus: &'static str,
    plus_label: &'static str,
    on_plus: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
    mono: &gpui::SharedString,
    colors: &ely_gpui_component::theme::Palette,
) -> impl IntoElement {
    sub_panel(colors)
        .flex_1()
        .min_w_0()
        .flex_row()
        .justify_between()
        .items_center()
        .gap_2()
        .child(
            div()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_xs()
                        .text_color(colors.fg_muted)
                        .truncate()
                        .child(label),
                )
                .child(
                    div()
                        .font_family(mono.clone())
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.fg)
                        .truncate()
                        .child(value),
                ),
        )
        .child(
            div()
                .flex_none()
                .flex()
                .flex_row()
                .gap_1p5()
                .child(
                    Button::new(id_minus, minus_label)
                        .variant(ButtonVariant::Secondary)
                        .size(ControlSize::Sm)
                        .on_click(on_minus),
                )
                .child(
                    Button::new(id_plus, plus_label)
                        .variant(ButtonVariant::Secondary)
                        .size(ControlSize::Sm)
                        .on_click(on_plus),
                ),
        )
}
