//! The app's key chords, in one place. `mod` is ⌘ on macOS and Ctrl elsewhere,
//! the same keys the GPUI app bound with `ely_gpui_component::secondary!`.

/// Opens the command palette (no Rune action yet).
#[allow(dead_code)]
pub const COMMAND_PALETTE: &str = "mod+k";
/// Shows or hides the advisor/evidence panel (GPUI `ToggleSidePanel`).
pub const TOGGLE_ADVISOR_PANEL: &str = "mod+e";
/// Shows or hides the left navigation (GPUI `ToggleSidebar`).
pub const TOGGLE_SIDEBAR: &str = "mod+b";
/// Opens the task history (GPUI `ToggleActivityView`).
pub const TOGGLE_ACTIVITY: &str = "mod+j";

#[allow(dead_code)]
pub const ALL: [&str; 4] = [COMMAND_PALETTE, TOGGLE_ADVISOR_PANEL, TOGGLE_SIDEBAR, TOGGLE_ACTIVITY];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_palette_keybinding_parses() {
        for chord in ALL {
            assert!(rune::Chord::parse(chord).is_ok(), "{chord}");
        }
    }
}
