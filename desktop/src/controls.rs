use crate::{Action, Studio, theme::Colors};
use rune::{Color, El, ScrollSpec, TextStyle, Tx, col, icon, row, text};

pub const CAPTION: TextStyle = TextStyle::new(12., 500.);
pub const LABEL: TextStyle = TextStyle::new(14., 500.);
pub const TITLE: TextStyle = TextStyle::new(15., 600.);
pub const BODY: TextStyle = TextStyle::new(15., 400.).lh(23.);
pub const CODE: TextStyle = TextStyle::new(13., 400.).mono().lh(20.);

#[path = "../../assets/brand.rs"]
mod logo;
pub use logo::brand;

#[derive(Clone, Copy)]
pub enum Icon {
    Reports,
    Terminal,
    Add,
    Catalog,
    Folder,
    Prompt,
    New,
    Sidebar,
    Search,
    Branch,
    Pull,
    Split,
    Copy,
    Edit,
    X,
    Refresh,
    Send,
    Settings,
    Down,
    Stop,
    Back,
    Models,
    Expand,
    Restore,
}

macro_rules! path {
    ($name:literal,$path:literal) => {
        &rune::Icon{name:$name,view:24.,body:concat!(r#"<path d=""#,$path,r#"" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>"#)}
    };
}

impl Icon {
    pub fn draw(self, size: f32, color: Color) -> El {
        let symbol = match self {
            Self::Reports => path!("Crash reports", "M3 12h4l3-9 4 18 3-9h4"),
            Self::Search => path!("Search", "M17 10a7 7 0 1 1-14 0 7 7 0 1 1 14 0Zm-2 5 6 6"),
            Self::Terminal => path!(
                "Terminal",
                "M4 4h16q2 0 2 2v12q0 2-2 2H4q-2 0-2-2V6q0-2 2-2ZM6 9l3 3-3 3m6 0h5"
            ),
            Self::Add => path!("Add", "M12 5v14M5 12h14"),
            Self::Catalog => path!("Catalog", "M4 4v16M8 4v16M13 5v15M16 4l5 15"),
            Self::Folder => path!(
                "Folder",
                "M4 5h5l3 3h8q2 0 2 2v8q0 2-2 2H4q-2 0-2-2V7q0-2 2-2Z"
            ),
            Self::Prompt => path!("Prompt", "M3 5h18v13H9l-5 3v-3H3ZM7 10h10M7 13h5"),
            Self::New => path!(
                "New",
                "M11 4H5Q3 4 3 6v13q0 2 2 2h13q2 0 2-2v-6M9 12l10-10 3 3-10 10-4 1z"
            ),
            Self::Sidebar => path!(
                "Sidebar",
                "M4 4h16q2 0 2 2v12q0 2-2 2H4q-2 0-2-2V6q0-2 2-2ZM9 4v16"
            ),
            Self::Pull => path!(
                "Pull request",
                "M5 8a2 2 0 1 0 0-4 2 2 0 0 0 0 4Zm0 0v8m0 4a2 2 0 1 0 0-4 2 2 0 0 0 0 4Zm14 0a2 2 0 1 0 0-4 2 2 0 0 0 0 4Zm0-4V9q0-3-3-3h-4m3-3-3 3 3 3"
            ),
            Self::Branch => path!("Branch", "M5 4v8q0 4 4 4h10m-4-4 4 4-4 4"),
            Self::Split => path!(
                "Split",
                "M4 4h16q2 0 2 2v12q0 2-2 2H4q-2 0-2-2V6q0-2 2-2ZM12 4v16"
            ),
            Self::Copy => path!("Copy", "M9 9h12v12H9zM5 15H3V3h12v2"),
            Self::Edit => path!("Edit", "M4 15 17 2l5 5L9 20l-6 1zM14 5l5 5"),
            Self::X => path!("X", "M6 6l12 12M6 18 18 6"),
            Self::Refresh => path!("Refresh", "M20 10a8 8 0 1 0-1 6m1-12v6h-6"),
            Self::Send => path!("Send", "M12 20V4M5 11l7-7 7 7"),
            Self::Settings => path!(
                "Settings",
                "M9.5 2h5l.5 2.6 2 .9 2.3-1.3 2.5 4.3-2 1.7v3.6l2 1.7-2.5 4.3-2.3-1.3-2 .9-.5 2.6h-5L9 19.4l-2-.9-2.3 1.3-2.5-4.3 2-1.7v-3.6l-2-1.7 2.5-4.3L7 5.5l2-.9zM16 12a4 4 0 1 0-8 0 4 4 0 1 0 8 0Z"
            ),
            Self::Down => path!("Down", "M6 9l6 6 6-6"),
            Self::Stop => path!("Stop", "M6 6h12v12H6z"),
            Self::Back => path!("Back", "M20 12H4m7-7-7 7 7 7"),
            Self::Models => path!("Models", "M4 19v-5m6 5V8m6 11V4m5 15v-9"),
            Self::Expand => path!("Expand", "M9 4H4v5M15 4h5v5M9 20H4v-5m11 5h5v-5"),
            Self::Restore => path!("Restore", "M4 9h5V4m6 0v5h5M4 15h5v5m6 0v-5h5"),
        };
        icon(symbol, size).color(color)
    }
}

pub fn button(key: impl Into<String>, label: impl Into<String>, c: Colors, action: Action) -> El {
    row()
        .key(key.into())
        .role("button")
        .label(label.into())
        .focusable(true)
        .h(34.)
        .center_y()
        .radius(7.)
        .gap(8.)
        .px(9.)
        .hover(c.text.alpha(0.07))
        .press(c.text.alpha(0.14))
        .on_press(move |s: &mut Studio, tx: &mut Tx| s.act(action.clone(), tx))
}

pub fn small(
    key: impl Into<String>,
    label: &'static str,
    icon: Icon,
    c: Colors,
    action: Action,
) -> El {
    button(key, label, c, action)
        .px(0.)
        .w(32.)
        .h(32.)
        .center()
        .help(label)
        .child(icon.draw(17., c.muted))
}

pub fn named(
    key: impl Into<String>,
    label: &'static str,
    icon: Icon,
    c: Colors,
    action: Action,
) -> El {
    button(key, label, c, action)
        .child(icon.draw(17., c.muted))
        .child(text(label).font(LABEL).color(c.text))
}

pub fn primary(key: impl Into<String>, title: &'static str, c: Colors, action: Action) -> El {
    button(key, title, c, action)
        .h(36.)
        .center()
        .px(15.)
        .fill(c.accent)
        .hover(c.accent.mix(c.text, 0.09))
        .press(c.accent.mix(c.background, 0.18))
        .child(text(title).font(LABEL).color(c.ink()))
}

pub fn scroll(key: impl Into<String>) -> El {
    col()
        .key(key.into())
        .w_full()
        .grow(1.)
        .min_h(0.)
        .shrink()
        .scroll(ScrollSpec::default())
}
