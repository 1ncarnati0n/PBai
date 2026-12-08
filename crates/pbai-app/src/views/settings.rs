use ely_gpui_component::{
    buttons::{Button, ButtonVariant, SegmentedControl},
    data_display::{Badge, Tone},
    forms::{Input, Select, Switch},
    layout::{Card, CardHeader},
    primitives::IconName,
    settings::{SettingsLayout, SettingsRow, SettingsSection},
    theme::{ActiveTheme, ControlSize},
    typography::tabular,
};
use gpui::{Context, FontWeight, IntoElement, ParentElement, Styled, div, px};

use pbai_core::{AgentPreset, AgentRole, LlmProvider, MarketColorMode, ThemePreference, UiDensity};
use rust_decimal::dec;

use crate::format::fmt_krw;
use crate::state::{DataSource, PbaiApp, SettingsTab};
use crate::views::{effort_choices, market_pl_color, model_choices, parse_effort, sub_panel};

pub fn render_settings(app: &PbaiApp, cx: &mut Context<PbaiApp>) -> impl IntoElement {
    let colors = cx.theme().colors.clone();
    let entity = cx.entity();
    let e_nav = entity.clone();

    let sections = [
        (SettingsTab::Appearance.as_str(), "화면 · 테마", IconName::Sun),
        (SettingsTab::ApiKeys.as_str(), "API · 연결", IconName::Key),
        (
            SettingsTab::IpsPolicy.as_str(),
            "IPS 투자정책",
            IconName::SlidersHorizontal,
        ),
        (
            SettingsTab::Agents.as_str(),
            "AI 에이전트",
            IconName::Sparkles,
        ),
    ];

    let body = match app.settings_tab {
        SettingsTab::Appearance => {
            render_appearance_tab(app, &colors, entity).into_any_element()
        }
        SettingsTab::ApiKeys => render_api_tab(app, &colors, entity).into_any_element(),
        SettingsTab::IpsPolicy => render_ips_tab(app, &colors, entity, cx).into_any_element(),
        SettingsTab::Agents => render_agents_tab(app, &colors, entity).into_any_element(),
    };

    div().w_full().child(
        SettingsLayout::new(
            "pbai-settings",
            sections,
            app.settings_tab.as_str(),
            move |key, _, cx| {
                let next = SettingsTab::from_str_lossy(key.as_ref());
                e_nav.update(cx, |app, cx| {
                    app.settings_tab = next;
                    cx.notify();
                });
            },
        )
        .page(body),
    )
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

    Card::new()
        .header(
            CardHeader::new("화면 · 테마 · 시세 표시")
                .description("화이트·그레이 뉴트럴 라이트/다크/시스템 테마와 한국식·글로벌 시세 컬러를 설정합니다. 변경 즉시 반영되며 SQLite에 자동 저장됩니다.")
                .action(
                    Badge::new(format!(
                        "{} · {} · {}",
                        app.ui_prefs.theme.label_ko(),
                        app.ui_prefs.market_color.short_label_ko(),
                        app.ui_prefs.density.label_ko()
                    ))
                    .tone(Tone::Info),
                ),
        )
        .child(
            SettingsSection::new("테마 · 시세")
                .description("작업 환경과 시장 표기 관행에 맞춰 화면을 구성합니다.")
                .row(
                    SettingsRow::new("컬러 테마")
                        .description("기본 라이트(화이트·그레이), OS 연동 시스템, 다크 모드를 선택합니다.")
                        .control(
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
                )
                .row(
                    SettingsRow::new("시세 · 손익 컬러")
                        .description("상승/하락 색상 기준을 선택합니다.")
                        .control(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_3()
                                .child(
                                    div()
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
                                )
                                .child(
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
                )
                .row(
                    SettingsRow::new("화면 밀도")
                        .description("표와 컨트롤의 높이와 여백을 조절합니다.")
                        .control(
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
                )
                .row(
                    SettingsRow::new("고대비 모드")
                        .description("경계선과 보조 텍스트 대비를 강화합니다.")
                        .control(
                            Switch::new("settings-hc-switch", app.ui_prefs.high_contrast)
                                .on_change(move |_, _, cx| {
                                    e_hc.update(cx, |app, cx| app.toggle_high_contrast(cx));
                                }),
                        ),
                )
                .row(
                    SettingsRow::new("색맹 친화 차트 팔레트")
                        .description("차트 계열에 색각 이상 친화(Okabe-Ito) 색상을 적용합니다.")
                        .control(
                            Switch::new("settings-cb-switch", app.ui_prefs.color_blind_safe)
                                .on_change(move |_, _, cx| {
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
    let e_toggle_src = entity.clone();
    let e_apply_key = entity.clone();
    let e_apply_openai_key = entity;

    let api_actions = div()
        .flex()
        .flex_row()
        .gap_2()
        .child(
            Button::new("settings-reload-env", ".env 리로드")
                .variant(ButtonVariant::Subtle)
                .size(ControlSize::Sm)
                .on_click(move |_, _, cx| {
                    e_reload.update(cx, |app, cx| app.reload_env(cx));
                }),
        )
        .child(
            Button::new("settings-test-toss", "토스 연결 테스트")
                .variant(ButtonVariant::Subtle)
                .size(ControlSize::Sm)
                .on_click(move |_, _, cx| {
                    e_test_toss.update(cx, |app, cx| app.test_toss_connection(cx));
                }),
        );

    Card::new()
        .header(
            CardHeader::new("API 키 · 데이터 연결")
                .description(".env 설정 및 메모리 세션 키 오버라이드(조회 전용)")
                .action(api_actions),
        )
        .child(
            SettingsSection::new("데이터 소스 · 연동 상태").row(
                SettingsRow::new("실계좌 (LIVE) 연결")
                    .description("끄면 내장 시뮬레이션(MOCK) 포트폴리오로 동작합니다.")
                    .control(
                        Switch::new("settings-live-switch", app.data_source == DataSource::Live)
                            .label(match app.data_source {
                                DataSource::Live => "LIVE",
                                DataSource::Mock => "MOCK",
                            })
                            .on_change(move |_, _, cx| {
                                e_toggle_src.update(cx, |app, cx| app.toggle_data_source(cx));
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
                            "OpenAI GPT API (선택·서브에이전트)",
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
                        .child("선택 · OpenAI GPT 서브에이전트 키 (미입력 시 Claude로 자동 동작):"),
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

    Card::new()
        .header(
            CardHeader::new("투자정책서 (IPS) — 2-Track 목표 비중 및 환율 기준")
                .description("AI 전략 분석과 적립금 배분 가이드에 직접 반영됩니다.")
                .action(
                    Button::new("save-ips-btn", "IPS 저장")
                        .primary()
                        .size(ControlSize::Sm)
                        .on_click(move |_, _, cx| {
                            e_save_ips.update(cx, |app, cx| app.save_ips(cx));
                        }),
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
        let subagent_pool = if role.is_subagent() {
            Some(app.subagent_model_pool())
        } else {
            None
        };
        let pool: &[pbai_core::ClaudeModelInfo] = match subagent_pool.as_deref() {
            Some(combined) => combined,
            None => &app.available_models,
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

    Card::new()
        .header(
            CardHeader::new("Claude · GPT 멀티 에이전트 모델 라우팅")
                .description("역할별 기본 모델 및 reasoning effort를 설정합니다.")
                .action(
                    div()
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
    _mono: &gpui::SharedString,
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
                .child(tabular(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.fg)
                        .truncate()
                        .child(value),
                )),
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
