use crate::{Action, Studio, theme::Colors};
use rune::{Color, El, ScrollSpec, TextStyle, Tx, col, icon, row, text};

pub const CAPTION: TextStyle = TextStyle::new(12., 400.);
pub const LABEL: TextStyle = TextStyle::new(14., 400.);
pub const TITLE: TextStyle = TextStyle::new(14., 500.);
pub const BODY: TextStyle = TextStyle::new(14., 400.).lh(22.);
pub const CODE: TextStyle = TextStyle::new(13., 400.).mono().lh(20.);

#[path = "../../assets/brand.rs"]
mod logo;
pub use logo::brand;

macro_rules! icons {
    ($($symbol:ident, $name:literal, $path:literal;)+) => {
        #[derive(Clone, Copy)]
        pub enum Icon { $($symbol),+ }

        impl Icon {
            pub fn symbol(self) -> &'static rune::Icon {
                match self {
                    $(Self::$symbol => &rune::Icon {
                        name: $name,
                        view: 24.,
                        body: concat!(r#"<path d=""#, $path, r#"" fill="none" stroke="currentColor" stroke-width="1.65" stroke-linecap="round" stroke-linejoin="round"/>"#)
                    }),+
                }
            }

            pub fn draw(self, size: f32, color: Color) -> El {
                icon(self.symbol(), size).color(color)
            }
        }
    };
}

icons! {
    Speaker, "Read aloud", "M3 9h4l5-5v16l-5-5H3ZM16 8q4 4 0 8M19 5q7 7 0 14";
    Mute, "Voice off", "M3 9h4l5-5v16l-5-5H3ZM16 9l6 6m0-6-6 6";
    Play, "Play", "M6 4l14 8-14 8Z";
    Pause, "Pause", "M6 5h3v14H6zM15 5h3v14h-3z";
    Forward, "Forward", "M4 12h16m-7-7 7 7-7 7";
    ArrowRight, "Arrow right", "M5 12h14m-7-7 7 7-7 7";
    Mic, "Dictate", "M12 3a3 3 0 0 0-3 3v6a3 3 0 0 0 6 0V6a3 3 0 0 0-3-3ZM18 11a6 6 0 0 1-12 0M12 17v4";
    Swap, "Swap", "M16 3l4 4-4 4M20 7H4M8 21l-4-4 4-4M4 17h16";
    Actions, "Actions", "M13 2 4 14h7l-1 8 10-13h-8z";
    Star, "Favorite", "M12 3l3 6 6 1-4.5 4.5 1 6L12 18l-5.5 2.5 1-6L3 10l6-1z";
    Add, "Add", "M12 5v14M5 12h14";
    Back, "Back", "M20 12H4m7-7-7 7 7 7";
    Branch, "Branch", "M5 4v8q0 4 4 4h10m-4-4 4 4-4 4";
    Catalog, "Catalog", "M4 4v16M8 4v16M13 5v15M16 4l5 15";
    Check, "Check", "M4 12l5 5L20 6";
    Chevron, "Chevron", "M9 6l6 6-6 6";
    SaveFile, "Save file", "M12 3v12m-5-5 5 5 5-5M4 16v4h16v-4";
    Clip, "Attach files", "M20 11 11 20a6 6 0 0 1-8-8l9-9a4 4 0 1 1 6 6l-9 9a2 2 0 1 1-3-3l8-8";
    Copy, "Copy", "M9 9h12v12H9zM5 15H3V3h12v2";
    Link, "Link", "M10 14a4 4 0 0 0 6 0l3-3a4 4 0 0 0-6-6l-1 1M14 10a4 4 0 0 0-6 0l-3 3a4 4 0 0 0 6 6l1-1";
    More, "More", "M5 11a1 1 0 1 0 0 2 1 1 0 1 0 0-2ZM12 11a1 1 0 1 0 0 2 1 1 0 1 0 0-2ZM19 11a1 1 0 1 0 0 2 1 1 0 1 0 0-2Z";
    Devices, "Devices", "M11 16H4q-2 0-2-2V6q0-2 2-2h14q2 0 2 2v1M9 16v4m-4 0h6m5-10h5q1 0 1 1v9q0 1-1 1h-5q-1 0-1-1v-9q0-1 1-1Zm2.4 8.5h.2";
    Up, "Previous turn", "M6 15l6-6 6 6";
    Down, "Down", "M6 9l6 6 6-6";
    Edit, "Edit", "M4 15 17 2l5 5L9 20l-6 1zM14 5l5 5";
    Expand, "Expand", "M9 4H4v5M15 4h5v5M9 20H4v-5m11 5h5v-5";
    Flask, "Flask", "M9 3h6m-5 0v6l-6 10q-1 2 2 2h12q3 0 2-2L14 9V3M8 14h8";
    Organize, "Organize threads", "M3 5a1 1 0 0 1 1-1h5l3 3h8a1 1 0 0 1 1 1v11a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1ZM7 11h10M7 15h6";
    Folder, "Folder", "M4 5h5l3 3h8q2 0 2 2v8q0 2-2 2H4q-2 0-2-2V7q0-2 2-2Z";
    History, "File history", "M3 11a9 9 0 1 1 2.2 7M3 5v6h6M12 7v5l3.5 2";
    Git, "Git", "M6 3v12m0 0a3 3 0 1 0 0 6 3 3 0 1 0 0-6Zm12-6a3 3 0 1 0 0-6 3 3 0 1 0 0 6Zm0 0c0 6-4 9-9 9";
    Grid, "Grid", "M3 3h7v7H3zM14 3h7v7h-7zM3 14h7v7H3zM14 14h7v7h-7z";
    Keyboard, "Keyboard", "M4 5h16q2 0 2 2v10q0 2-2 2H4q-2 0-2-2V7q0-2 2-2ZM6 9h.1m4 0h.1m4 0h.1m4 0h.1M6 12h.1m4 0h.1m4 0h.1m4 0h.1M8 15h8";
    Models, "Models", "M4 19v-5m6 5V8m6 11V4m5 15v-9";
    New, "New", "M11 4H5Q3 4 3 6v13q0 2 2 2h13q2 0 2-2v-6M9 12l10-10 3 3-10 10-4 1z";
    Palette, "Palette", "M12 2a10 10 0 0 0 0 20c2 0 3-2 2-3.5-1-2 .5-3.5 2-3.5h1a5 5 0 0 0 5-5C22 5.5 17 2 12 2ZM7 12h.1M10 7h.1M15 7h.1M18 11h.1";
    Panel, "Panel", "M4 4h16q2 0 2 2v12q0 2-2 2H4q-2 0-2-2V6q0-2 2-2ZM15 4v16";
    People, "People", "M8 12a4 4 0 1 0 0-8 4 4 0 1 0 0 8ZM1.5 20v-1c0-3 3-4 6.5-4s6.5 1 6.5 4v1M16 4a4 4 0 0 1 0 8m2 3c2 0 4 2 4 4v1";
    Prompt, "Prompt", "M3 5h18v13H9l-5 3v-3H3ZM7 10h10M7 13h5";
    Pull, "Pull request", "M5 8a2 2 0 1 0 0-4 2 2 0 0 0 0 4Zm0 0v8m0 4a2 2 0 1 0 0-4 2 2 0 0 0 0 4Zm14 0a2 2 0 1 0 0-4 2 2 0 0 0 0 4Zm0-4V9q0-3-3-3h-4m3-3-3 3 3 3";
    Refresh, "Refresh", "M20 10a8 8 0 1 0-1 6m1-12v6h-6";
    TrendUp, "Ahead of pace", "M3 17l6-6 4 4 8-8M15 7h6v6";
    TrendDown, "Under pace", "M3 7l6 6 4-4 8 8M15 17h6v-6";
    Even, "On pace", "M4 10h16M4 14h16";
    Quote, "Quote", "M4 6h6v7q0 5-5 6m-1-13v7h6m4-7h6v7q0 5-5 6m-1-13v7h6";
    Reply, "Reply", "M10 7l-6 5 6 5M4 12h9c5 0 7 3 7 7";
    Reports, "Crash reports", "M3 12h4l3-9 4 18 3-9h4";
    Restore, "Restore", "M4 9h5V4m6 0v5h5M4 15h5v5m6 0v-5h5";
    Search, "Search", "M17 10a7 7 0 1 1-14 0 7 7 0 1 1 14 0Zm-2 5 6 6";
    Send, "Send", "M12 20V4M5 11l7-7 7 7";
    Settings, "Settings", "M9.5 2h5l.5 2.6 2 .9 2.3-1.3 2.5 4.3-2 1.7v3.6l2 1.7-2.5 4.3-2.3-1.3-2 .9-.5 2.6h-5L9 19.4l-2-.9-2.3 1.3-2.5-4.3 2-1.7v-3.6l-2-1.7 2.5-4.3L7 5.5l2-.9zM16 12a4 4 0 1 0-8 0 4 4 0 1 0 8 0Z";
    Sidebar, "Sidebar", "M4 4h16q2 0 2 2v12q0 2-2 2H4q-2 0-2-2V6q0-2 2-2ZM9 4v16";
    Sliders, "Sliders", "M3 6h4m4 0h10M3 12h10m4 0h4M3 18h3m4 0h11M7 6a2 2 0 1 0 4 0 2 2 0 1 0-4 0Zm6 6a2 2 0 1 0 4 0 2 2 0 1 0-4 0Zm-7 6a2 2 0 1 0 4 0 2 2 0 1 0-4 0Z";
    Split, "Split", "M4 4h16q2 0 2 2v12q0 2-2 2H4q-2 0-2-2V6q0-2 2-2ZM12 4v16";
    Stop, "Stop", "M6 6h12v12H6z";
    Terminal, "Terminal", "M4 4h16q2 0 2 2v12q0 2-2 2H4q-2 0-2-2V6q0-2 2-2ZM6 9l3 3-3 3m6 0h5";
    X, "X", "M6 6l12 12M6 18 18 6";
    Bolt, "Fast", "M13 2 4 14h7l-1 8 10-13h-8z";
    Scatter, "Map", "M4 4v16h16M7.5 14a1 1 0 1 0 2 0 1 1 0 1 0-2 0M11.5 9a1 1 0 1 0 2 0 1 1 0 1 0-2 0M15 13a1 1 0 1 0 2 0 1 1 0 1 0-2 0M17.5 7a1 1 0 1 0 2 0 1 1 0 1 0-2 0";
    Trash, "Remove", "M4 7h16M10 4h4M6 7l1 13h10l1-13M10 11v5M14 11v5";
    Grip, "Move", "M8.4 6a.6.6 0 1 0 1.2 0 .6.6 0 1 0-1.2 0M14.4 6a.6.6 0 1 0 1.2 0 .6.6 0 1 0-1.2 0M8.4 12a.6.6 0 1 0 1.2 0 .6.6 0 1 0-1.2 0M14.4 12a.6.6 0 1 0 1.2 0 .6.6 0 1 0-1.2 0M8.4 18a.6.6 0 1 0 1.2 0 .6.6 0 1 0-1.2 0M14.4 18a.6.6 0 1 0 1.2 0 .6.6 0 1 0-1.2 0";
    UndoEdit, "Undo", "M9 14 4 9l5-5M4 9h10a6 6 0 0 1 0 12h-3";
    Info, "Details", "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18ZM12 16v-4M12 8h.01";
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

/// T3 Code's ghost `xs` button: 24 tall, 8 inset around a 12 icon, 8 radius.
pub fn tool(
    key: impl Into<String>,
    label: &'static str,
    icon: Icon,
    c: Colors,
    action: Action,
) -> El {
    tool_frame(key, label, c, action).child(icon.draw(12., c.muted))
}

pub fn tool_frame(key: impl Into<String>, label: &'static str, c: Colors, action: Action) -> El {
    button(key, label, c, action)
        .px(0.)
        .w(28.)
        .h(24.)
        .center()
        .radius(8.)
        .help(label)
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
