//! Small pictures, as in the desktop app. A terminal that has no font for
//! them gets plain characters. Each takes one column.
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Search,
    New,
    /// The list at the left and the panel at the right.
    Rail,
    Aside,
    Computer,
    Branch,
    Attach,
    Prompts,
    Full,
    Guarded,
    Command,
    Read,
    Edit,
    Agent,
    Usage,
    Changes,
    Tasks,
    Queue,
    Folder,
    Open,
    Closed,
    Settings,
    Help,
}

impl Icon {
    fn both(self) -> (&'static str, &'static str) {
        match self {
            Self::Search => ("\u{f002}", "/"),
            Self::New => ("\u{f044}", "+"),
            Self::Rail => ("\u{ebf3}", "«"),
            Self::Aside => ("\u{ebf4}", "»"),
            Self::Computer => ("\u{f109}", "@"),
            Self::Branch => ("\u{f418}", "~"),
            Self::Attach => ("\u{f0c6}", "+"),
            Self::Prompts => ("\u{eb9c}", "/"),
            Self::Full => ("\u{f512}", "!"),
            Self::Guarded => ("\u{f49c}", "#"),
            Self::Command => ("\u{f120}", "$"),
            Self::Read => ("\u{f0f6}", "·"),
            Self::Edit => ("\u{f040}", "±"),
            Self::Agent => ("\u{f0e8}", "◇"),
            Self::Usage => ("\u{f080}", "%"),
            Self::Changes => ("\u{f440}", "±"),
            Self::Tasks => ("\u{f0ae}", "✓"),
            Self::Queue => ("\u{f017}", "·"),
            Self::Folder => ("\u{f07b}", "·"),
            Self::Open => ("\u{f107}", "▾"),
            Self::Closed => ("\u{f105}", "▸"),
            Self::Settings => ("\u{f013}", "*"),
            Self::Help => ("\u{f059}", "?"),
        }
    }

    pub fn words(self) -> &'static str {
        let (drawn, plain) = self.both();
        if drawn_here() { drawn } else { plain }
    }

    /// Columns up to the words after it. Some are wider than their column.
    pub fn room(self) -> u16 {
        let wide = matches!(self, Self::Computer | Self::Agent | Self::Folder);
        if wide && drawn_here() { 3 } else { 2 }
    }

    /// It and these words after it.
    pub fn with(self, words: &str) -> String {
        let gap = usize::from(self.room().saturating_sub(1));
        format!("{}{:gap$}{words}", self.words(), "")
    }
}

/// Kitty, Ghostty and `WezTerm` bring these pictures along, and Omarchy sets a
/// font that has them. `BOOCODE_ICONS` decides where that is wrong.
fn known(wish: Option<&str>, term: &str, program: &str, omarchy: bool) -> bool {
    match wish {
        Some(wish) => !matches!(wish, "0" | "off" | "no"),
        None => {
            omarchy
                || matches!(term, "xterm-kitty" | "xterm-ghostty")
                || matches!(program, "ghostty" | "WezTerm")
        }
    }
}

fn drawn_here() -> bool {
    static HERE: OnceLock<bool> = OnceLock::new();
    *HERE.get_or_init(|| {
        if cfg!(test) {
            return true;
        }
        let read = |name| std::env::var(name).ok();
        let term = read("TERM").unwrap_or_default();
        let program = read("TERM_PROGRAM").unwrap_or_default();
        let omarchy = omarchycode::theme_path().is_some_and(|p| p.is_file());
        // The console of the machine itself has only its own letters.
        let omarchy = omarchy && term != "linux";
        known(read("BOOCODE_ICONS").as_deref(), &term, &program, omarchy)
    })
}

/// The mark of an agent and its color. None is the color of the text.
pub fn brand(command: &str) -> (String, Option<u32>) {
    let name = command.rsplit('/').next().unwrap_or(command);
    let name = name.to_ascii_lowercase();
    let is = |part: &str| name.contains(part);
    let (mark, color) = if is("claude") {
        ("✻", Some(0x00d9_7757))
    } else if is("codex") || is("chatgpt") || is("gpt") {
        ("⌬", None)
    } else if is("opencode") {
        ("▣", None)
    } else if is("gemini") || is("antigravity") {
        ("✦", Some(0x0042_85f4))
    } else {
        let first = name.chars().find(char::is_ascii_alphanumeric);
        let first = first.map(|c| char::to_ascii_uppercase(&c).to_string());
        return (first.unwrap_or_default(), Some(0x00b0_8a8a));
    };
    (mark.to_owned(), color)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw::columns;

    #[test]
    fn every_picture_and_mark_takes_one_column() {
        let all = [
            Icon::Search,
            Icon::New,
            Icon::Rail,
            Icon::Aside,
            Icon::Computer,
            Icon::Branch,
            Icon::Attach,
            Icon::Prompts,
            Icon::Full,
            Icon::Guarded,
            Icon::Command,
            Icon::Read,
            Icon::Edit,
            Icon::Agent,
            Icon::Usage,
            Icon::Changes,
            Icon::Tasks,
            Icon::Queue,
            Icon::Folder,
            Icon::Open,
            Icon::Closed,
            Icon::Settings,
            Icon::Help,
        ];
        for icon in all {
            let (drawn, plain) = icon.both();
            assert_eq!((columns(drawn), columns(plain)), (1, 1), "{icon:?}");
        }
        for name in ["/usr/bin/claude", "codex", "opencode", "gemini", "grok"] {
            assert_eq!(columns(&brand(name).0), 1, "{name}");
        }
    }

    #[test]
    fn pictures_are_drawn_where_a_font_has_them() {
        assert!(known(None, "xterm-kitty", "", false));
        assert!(known(None, "xterm-256color", "", true));
        assert!(!known(None, "xterm-256color", "Apple_Terminal", false));
        assert!(!known(Some("0"), "xterm-kitty", "", true));
        assert!(known(Some("1"), "xterm", "", false));
    }
}
