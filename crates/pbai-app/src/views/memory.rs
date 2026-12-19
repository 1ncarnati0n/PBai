use ely_gpui_component::{
    buttons::{Button, ButtonVariant, IconButton, SegmentedControl},
    data_display::{Badge, Tone},
    documents::MarkdownRenderer,
    forms::{Input, Switch},
    layout::{Card, CardHeader},
    primitives::IconName,
    theme::{ActiveTheme, ControlSize, TextSize},
};
use gpui::{
    Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::*, px,
};
use pbai_core::{InvestmentMemory, MemoryCategory};

use crate::state::{MemoryViewMode, PbaiApp};
use crate::views::sub_panel;

pub fn render_memory(app: &PbaiApp, cx: &mut Context<PbaiApp>) -> impl IntoElement {
    let theme = cx.theme();
    let colors = theme.colors.clone();
    let text_xs = theme.text_size(TextSize::Xs);
    let entity = cx.entity();

    let selected: Option<&InvestmentMemory> = app
        .selected_memory_id
        .and_then(|id| app.memories.iter().find(|m| m.id == id))
        .or_else(|| app.memories.first());

    let e_create = entity.clone();
    let e_cat = entity.clone();

    // Left Column: Memory Notes List + Create Form
    let mut list_card = Card::new().header(
        CardHeader::new(format!("투자 메모리 ({}건)", app.memories.len()))
            .description("활성화된 노트는 AI 어드바이저와 전략 파이프라인에 자동 참조됩니다."),
    );

    for (idx, mem) in app.memories.iter().enumerate() {
        let is_selected = selected.is_some_and(|s| s.id == mem.id);
        let mem_id = mem.id;
        let e_sel = entity.clone();
        let updated_str = mem
            .updated_at
            .with_timezone(&chrono::Local)
            .format("%m/%d %H:%M")
            .to_string();

        let mut row = sub_panel(&colors)
            .id(("mem-list-item", idx))
            .cursor_pointer()
            .gap_1()
            .on_click(move |_, _, cx| {
                e_sel.update(cx, |app, cx| app.select_memory(mem_id, cx));
            })
            .child(
                div()
                    .flex()
                    .flex_row()
                    .justify_between()
                    .items_center()
                    .gap_1p5()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(text_xs)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(colors.fg)
                            .child(mem.title.clone()),
                    )
                    .child(
                        Badge::new(if mem.enabled { "AI ON" } else { "OFF" }).tone(
                            if mem.enabled {
                                Tone::Success
                            } else {
                                Tone::Neutral
                            },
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
                    .gap_1()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1()
                            .child(Badge::new(mem.category.label_ko()).tone(Tone::Info))
                            .when_some(mem.symbol.clone(), |r, sym| {
                                r.child(Badge::new(sym).tone(Tone::Accent))
                            }),
                    )
                    .child(
                        div()
                            .text_size(text_xs)
                            .text_color(colors.fg_subtle)
                            .child(updated_str),
                    ),
            );

        if is_selected {
            row = row.border_color(colors.border_strong).bg(colors.active);
        }

        list_card = list_card.child(row);
    }

    let create_card = Card::new()
        .header(CardHeader::new("새 투자 메모 만들기"))
        .child(
            SegmentedControl::new("mem-new-cat-seg", app.memory_new_category.as_str())
                .size(ControlSize::Sm)
                .segment(MemoryCategory::Principles.as_str(), "원칙", None)
                .segment(MemoryCategory::Thesis.as_str(), "논리", None)
                .segment(MemoryCategory::Journal.as_str(), "복기", None)
                .segment(MemoryCategory::Custom.as_str(), "메모", None)
                .on_change(move |val, _, cx| {
                    let cat = MemoryCategory::from_str_lossy(val.as_ref());
                    e_cat.update(cx, |app, cx| app.set_memory_new_category(cat, cx));
                }),
        )
        .child(Input::new(&app.memory_new_title_input).size(ControlSize::Sm))
        .child(Input::new(&app.memory_new_symbol_input).size(ControlSize::Sm))
        .child(
            Button::new("mem-create-btn", "메모 생성")
                .icon(IconName::Sparkles)
                .primary()
                .size(ControlSize::Sm)
                .full_width()
                .on_click(move |_, _, cx| {
                    e_create.update(cx, |app, cx| app.create_memory_note(cx));
                }),
        );

    let left_col = div()
        .w(px(290.0))
        .flex_none()
        .flex()
        .flex_col()
        .gap_3()
        .child(list_card)
        .child(create_card);

    // Right Column: Selected Markdown Memory Preview / Editor
    let right_col = if let Some(mem) = selected {
        let mem_id = mem.id;
        let is_core_seed = matches!(mem.slug.as_str(), "principles" | "thesis" | "journal");
        let e_toggle = entity.clone();
        let e_reload = entity.clone();
        let e_delete = entity.clone();
        let e_mode = entity.clone();
        let e_append = entity.clone();

        let disk_path = app.memory_dir().join(format!("{}.md", mem.slug));
        let disk_label = disk_path.display().to_string();

        let mut header_actions = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1p5()
                    .child(
                        div()
                            .text_size(text_xs)
                            .text_color(colors.fg_muted)
                            .child("AI 참조"),
                    )
                    .child(
                        Switch::new("mem-enabled-switch", mem.enabled).on_change(
                            move |_, _, cx| {
                                e_toggle.update(cx, |app, cx| app.toggle_memory_enabled(mem_id, cx));
                            },
                        ),
                    ),
            )
            .child(
                Button::new("mem-reload-disk", "디스크 .md 불러오기")
                    .icon(IconName::RefreshCw)
                    .variant(ButtonVariant::Outline)
                    .size(ControlSize::Sm)
                    .on_click(move |_, _, cx| {
                        e_reload.update(cx, |app, cx| app.reload_memories_from_disk(cx));
                    }),
            );

        if !is_core_seed {
            header_actions = header_actions.child(
                Button::new("mem-delete-note", "삭제")
                    .icon(IconName::Trash2)
                    .variant(ButtonVariant::Ghost)
                    .size(ControlSize::Sm)
                    .on_click(move |_, _, cx| {
                        e_delete.update(cx, |app, cx| app.delete_memory_note(mem_id, cx));
                    }),
            );
        }

        let content_area = match app.memory_view_mode {
            MemoryViewMode::Preview => {
                let md_id = SharedString::from(format!(
                    "mem-md-{}-{}",
                    mem.id,
                    mem.updated_at.timestamp_millis()
                ));
                sub_panel(&colors)
                    .p_4()
                    .child(MarkdownRenderer::new(md_id, mem.content_md.clone()))
                    .into_any_element()
            }
            MemoryViewMode::Edit => {
                let mut lines_col = div().flex().flex_col().gap_1p5();
                let all_lines: Vec<(usize, String)> = mem
                    .content_md
                    .lines()
                    .enumerate()
                    .map(|(i, s)| (i, s.to_string()))
                    .filter(|(_, s)| !s.trim().is_empty())
                    .collect();

                if all_lines.is_empty() {
                    lines_col = lines_col.child(
                        div()
                            .text_size(text_xs)
                            .text_color(colors.fg_muted)
                            .child("내용이 비어 있습니다. 아래 입력창에서 새 항목을 추가하세요."),
                    );
                } else {
                    for (line_idx, line_text) in all_lines {
                        let e_rem = entity.clone();
                        lines_col = lines_col.child(
                            sub_panel(&colors)
                                .flex_row()
                                .justify_between()
                                .items_center()
                                .gap_2()
                                .py_1p5()
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_size(text_xs)
                                        .text_color(colors.fg)
                                        .child(line_text),
                                )
                                .child(
                                    IconButton::new(("mem-del-line", line_idx), IconName::X)
                                        .variant(ButtonVariant::Ghost)
                                        .size(ControlSize::Sm)
                                        .tooltip("항목 삭제")
                                        .on_click(move |_, _, cx| {
                                            e_rem.update(cx, |app, cx| {
                                                app.remove_line_from_selected_memory(line_idx, cx);
                                            });
                                        }),
                                ),
                        );
                    }
                }
                lines_col.into_any_element()
            }
        };

        let append_bar = div()
            .w_full()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .pt_1()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(Input::new(&app.memory_append_input).size(ControlSize::Md).clearable()),
            )
            .child(
                Button::new("mem-append-btn", "항목 추가")
                    .primary()
                    .size(ControlSize::Md)
                    .on_click(move |_, _, cx| {
                        e_append.update(cx, |app, cx| {
                            let line = app.memory_append_input.read(cx).text().trim().to_string();
                            if !line.is_empty() {
                                app.memory_append_input
                                    .update(cx, |s, cx| s.set_text("", cx));
                                app.append_line_to_selected_memory(line, cx);
                            }
                        });
                    }),
            );

        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                Card::new()
                    .header(
                        CardHeader::new(mem.title.clone())
                            .description(format!("로컬 Markdown 파일: {disk_label}"))
                            .action(header_actions),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .justify_between()
                            .items_center()
                            .gap_2()
                            .child(
                                SegmentedControl::new(
                                    "mem-view-mode-seg",
                                    app.memory_view_mode.as_str(),
                                )
                                .size(ControlSize::Sm)
                                .segment(MemoryViewMode::Preview.as_str(), "미리보기", None)
                                .segment(MemoryViewMode::Edit.as_str(), "항목 편집", None)
                                .on_change(move |val, _, cx| {
                                    let mode = MemoryViewMode::from_str_lossy(val.as_ref());
                                    e_mode.update(cx, |app, cx| {
                                        app.set_memory_view_mode(mode, cx);
                                    });
                                }),
                            )
                            .child(
                                div()
                                    .text_size(text_xs)
                                    .text_color(colors.fg_subtle)
                                    .child("외부 에디터로 .md 수정 후 [디스크 .md 불러오기] 가능"),
                            ),
                    )
                    .child(content_area)
                    .child(append_bar),
            )
            .into_any_element()
    } else {
        div()
            .flex_1()
            .min_w_0()
            .child(
                Card::new().header(
                    CardHeader::new("투자 메모리가 없습니다")
                        .description("좌측에서 새 투자 메모리를 만들어보세요."),
                ),
            )
            .into_any_element()
    };

    div()
        .w_full()
        .flex()
        .flex_row()
        .items_start()
        .gap_4()
        .child(left_col)
        .child(right_col)
}
