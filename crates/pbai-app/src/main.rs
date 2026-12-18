//! PBai desktop app on Rune. The GPUI version lives at commit 19bc5e1.
//! `pbai-app --snap shell.png [--scene evidence]` renders headless.

#![forbid(unsafe_code)]

// Pure logic kept from the GPUI app; the Rune screens wire these up in later steps.
#[allow(dead_code, unused_imports)]
mod agent_ux;
#[allow(dead_code)]
mod chart;
#[allow(dead_code)]
mod format;
#[allow(dead_code)]
mod runtime;
mod shell;
mod shortcuts;

use rune::AppSpec;

use shell::{DataSource, Screen, Shell};

/// Named states for `--snap ... --scene <name>`.
const SCENES: &[(&str, fn(&mut Shell))] = &[
    ("evidence", |s| s.evidence_open = true),
    ("checklist", |s| s.screen = Screen::Checklist),
    ("tasks", |s| s.screen = Screen::TaskHistory),
    ("collapsed", |s| s.sidebar_open = false),
    // Badge only: no account is connected and nothing is fetched.
    ("live-badge", |s| s.source = DataSource::Live),
];

fn main() {
    rune::run(AppSpec::<Shell> {
        scenes: SCENES,
        on_key: Some(shell::on_key),
        ..AppSpec::new("PBai", (1280.0, 800.0), Shell::default, shell::view)
    });
}
