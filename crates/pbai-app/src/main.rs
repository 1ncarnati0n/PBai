//! PBai desktop app on Rune. The GPUI version lives at commit 19bc5e1.
//! `pbai-app -- --snap shell.png` renders headless.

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
#[allow(dead_code)]
mod shortcuts;

use rune::tok::{self, type_};
use rune::{AppSpec, Cx, El, col, text};

#[derive(Default)]
struct State;

fn view(_: &State, _: &mut Cx<State>) -> El {
    let t = tok::theme(true);
    col()
        .w_full()
        .h_full()
        .center()
        .fill(t.bg)
        .child(text("PBai").font(type_::TITLE).color(t.text))
        .child(text("어드바이저 셸 준비 중").font(type_::BODY).color(t.text_secondary))
}

fn main() {
    rune::run(AppSpec::<State>::new("PBai", (1280.0, 800.0), State::default, view));
}
