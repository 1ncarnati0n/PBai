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

use shell::{Screen, Shell};

/// Named states for `--snap ... --scene <name>`.
const SCENES: &[(&str, fn(&mut Shell))] = &[
    ("evidence", |s| s.evidence_open = true),
    ("checklist", |s| s.screen = Screen::Checklist),
    ("tasks", |s| s.screen = Screen::TaskHistory),
    ("collapsed", |s| s.sidebar_open = false),
];

/// `--scene` only makes sense with `--snap`; in window mode it would just be a way to fake state.
fn scene_without_snap(args: &[String]) -> bool {
    args.iter().any(|a| a == "--scene" || a.starts_with("--scene=")) && !args.iter().any(|a| a == "--snap" || a.starts_with("--snap="))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if scene_without_snap(&args) {
        eprintln!("error: --scene can only be used together with --snap <file.png>");
        std::process::exit(2);
    }
    rune::run(AppSpec::<Shell> {
        scenes: SCENES,
        on_key: Some(shell::on_key),
        ..AppSpec::new("PBai", (1280.0, 800.0), Shell::default, shell::view)
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn scene_requires_snap() {
        assert!(scene_without_snap(&args(&["--scene", "evidence"])));
        assert!(scene_without_snap(&args(&["--scene=evidence"])));
        assert!(!scene_without_snap(&args(&["--snap", "a.png", "--scene", "evidence"])));
        assert!(!scene_without_snap(&args(&[])));
    }

    #[test]
    fn default_and_every_scene_show_mock_badge() {
        assert_eq!(Shell::default().source.badge(), "MOCK");
        for (name, apply) in SCENES {
            let mut s = Shell::default();
            apply(&mut s);
            assert_eq!(s.source.badge(), "MOCK", "scene {name}");
        }
    }
}
