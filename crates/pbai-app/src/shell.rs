//! The window frame from ARCHITECTURE.md §1 "화면 구성": a status bar (source · account,
//! last good refresh, task history), the left navigation, the current screen in the middle
//! and the "선택한 근거" panel on the right. Every screen is still a named placeholder.

use rune::tok::{self, radius, space, type_};
use rune::{Chord, Color, Cx, El, KeyEvent, Tx, col, el, row, text};

use crate::shortcuts;

/// Where the account data comes from. The app starts on MOCK and never reads `.env` or calls
/// Toss or Claude on its own. `Live` is only drawn, never entered: nothing constructs it until a
/// real fetch succeeds (the account connection step), so every run shows MOCK today.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DataSource {
    #[default]
    Mock,
    #[allow(dead_code)]
    Live,
}

impl DataSource {
    pub fn badge(self) -> &'static str {
        match self {
            DataSource::Mock => "MOCK",
            DataSource::Live => "LIVE",
        }
    }

    pub fn account(self) -> &'static str {
        match self {
            DataSource::Mock => "모의 계좌",
            DataSource::Live => "마스킹된 계좌",
        }
    }
}

/// The screens the navigation and status bar open. The advisor conversation is the home screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Screen {
    #[default]
    Conversation,
    RecentReviews,
    SavedReports,
    Checklist,
    Memory,
    Settings,
    TaskHistory,
}

impl Screen {
    /// The left navigation, top to bottom. Task history opens from the status bar.
    pub const NAV: [Screen; 6] = [
        Screen::Conversation,
        Screen::RecentReviews,
        Screen::SavedReports,
        Screen::Checklist,
        Screen::Memory,
        Screen::Settings,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Screen::Conversation => "새 대화",
            Screen::RecentReviews => "최근 검토",
            Screen::SavedReports => "저장한 보고서",
            Screen::Checklist => "체크리스트",
            Screen::Memory => "메모리",
            Screen::Settings => "설정",
            Screen::TaskHistory => "작업 내역",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Screen::Conversation => "어드바이저 대화",
            other => other.label(),
        }
    }

    fn key(self) -> &'static str {
        match self {
            Screen::Conversation => "nav-conversation",
            Screen::RecentReviews => "nav-recent",
            Screen::SavedReports => "nav-reports",
            Screen::Checklist => "nav-checklist",
            Screen::Memory => "nav-memory",
            Screen::Settings => "nav-settings",
            Screen::TaskHistory => "nav-tasks",
        }
    }
}

/// Shared shell state: the account scope, where the user is, and which side areas are open.
/// Screen-specific selections and drafts belong to each screen once it exists.
#[derive(Debug)]
pub struct Shell {
    pub source: DataSource,
    pub screen: Screen,
    pub sidebar_open: bool,
    /// Closed until an answer opens evidence, so the conversation gets the room (§1).
    pub evidence_open: bool,
}

impl Default for Shell {
    fn default() -> Self {
        Shell { source: DataSource::Mock, screen: Screen::Conversation, sidebar_open: true, evidence_open: false }
    }
}

impl Shell {
    pub fn toggle_task_history(&mut self) {
        self.screen = if self.screen == Screen::TaskHistory { Screen::Conversation } else { Screen::TaskHistory };
    }
}

/// The shell's key chords from [`shortcuts`]; true when one was handled.
pub fn on_key(s: &mut Shell, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let hit = |chord: &str| Chord::parse(chord).is_ok_and(|c| c.matches_tx(ev, tx));
    if hit(shortcuts::TOGGLE_SIDEBAR) {
        s.sidebar_open = !s.sidebar_open;
    } else if hit(shortcuts::TOGGLE_ADVISOR_PANEL) {
        s.evidence_open = !s.evidence_open;
    } else if hit(shortcuts::TOGGLE_ACTIVITY) {
        s.toggle_task_history();
    } else {
        return false;
    }
    true
}

pub fn view(s: &Shell, cx: &mut Cx<Shell>) -> El {
    let t = tok::theme(cx.system_dark());
    let mut body = row().key("body").grow(1.0).min_h(0.0).w_full();
    if s.sidebar_open {
        body = body.child(sidebar(s, &t));
    }
    body = body.child(main_area(s, &t));
    if s.evidence_open {
        body = body.child(evidence_panel(&t));
    }
    col().key("window").w_full().h_full().fill(t.bg).child(status_bar(s, &t)).child(body)
}

fn status_bar(s: &Shell, t: &tok::Theme) -> El {
    let source_color = match s.source {
        DataSource::Mock => Color::srgb(0xD99E2E),
        DataSource::Live => Color::srgb(0x40B366),
    };
    let badge = row()
        .key("source-badge")
        .role("status")
        .label(format!("데이터 출처 {} · {}", s.source.badge(), s.source.account()))
        .h(22.0)
        .px(space::S2)
        .gap(space::S1)
        .center_y()
        .radius(radius::SM)
        .fill(source_color.alpha(0.18))
        .child(text(s.source.badge()).font(type_::LABEL).color(source_color).a11y_hidden())
        .child(text(format!("· {}", s.source.account())).font(type_::LABEL).color(t.text).a11y_hidden());
    let freshness = text("마지막 정상 조회 없음 · 누락 항목 미확인")
        .key("freshness")
        .font(type_::LABEL)
        .color(t.text_secondary);
    row()
        .key("status-bar")
        .h(40.0)
        .w_full()
        .px(space::S3)
        .center_y()
        .justify_between()
        .fill(t.card)
        .child(badge)
        .child(freshness)
        .child(nav_button(s, t, Screen::TaskHistory, |s: &mut Shell| s.toggle_task_history()))
}

fn sidebar(s: &Shell, t: &tok::Theme) -> El {
    let mut list = col().key("sidebar").w(200.0).h_full().padding(space::S2).gap(space::S1).fill(t.card);
    list = list.child(text("대화 목록").key("sidebar-heading").font(type_::SECTION).color(t.text_secondary).px(space::S2).py(space::S1));
    for screen in Screen::NAV {
        list = list.child(nav_button(s, t, screen, move |s: &mut Shell| s.screen = screen));
    }
    list
}

fn nav_button(s: &Shell, t: &tok::Theme, screen: Screen, action: impl Fn(&mut Shell) + 'static) -> El {
    let active = s.screen == screen;
    el().key(screen.key())
        .role("button")
        .label(screen.label())
        .checked(active)
        .focusable(true)
        .h(28.0)
        .px(space::S2)
        .center_y()
        .radius(radius::MD)
        .fill(if active { t.control_track } else { Color::TRANSPARENT })
        .hover(t.hover)
        .press(t.press)
        .on_press(action)
        .child(text(screen.label()).font(type_::LABEL).color(if active { t.text } else { t.text_secondary }).a11y_hidden())
}

fn main_area(s: &Shell, t: &tok::Theme) -> El {
    col()
        .key("main")
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .padding(space::S6)
        .gap(space::S2)
        .child(text(s.screen.title()).key("screen-title").font(type_::TITLE).color(t.text))
        .child(text("자리 표시 화면입니다.").key("screen-placeholder").font(type_::BODY).color(t.text_secondary))
}

fn evidence_panel(t: &tok::Theme) -> El {
    col()
        .key("evidence")
        .role("region")
        .label("선택한 근거")
        .w(320.0)
        .h_full()
        .padding(space::S3)
        .gap(space::S2)
        .fill(t.card)
        .child(text("선택한 근거").font(type_::TITLE).color(t.text).a11y_hidden())
        .child(text("답변에서 근거를 열면 여기에 표시됩니다.").font(type_::BODY).color(t.text_secondary).a11y_hidden())
}
