//! The key that shortcuts such as copy and paste hold: ⌘ on a Mac, Ctrl elsewhere.
//! In a browser, the system the browser runs on decides.

use gpui::App;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandKey {
    Command,
    Control,
}

impl CommandKey {
    pub fn of_system(cx: &App) -> Self {
        if cx.platform_info().is_mac() {
            Self::Command
        } else {
            Self::Control
        }
    }

    /// The binding or label for this key.
    pub const fn pick(self, command: &'static str, control: &'static str) -> &'static str {
        match self {
            Self::Command => command,
            Self::Control => control,
        }
    }
}
