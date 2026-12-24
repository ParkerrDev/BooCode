//! Appearance as T3 Code lays it out: colors and themes, interface, typography.
use super::{
    Chat, Display, Studio, Width,
    prefs::{
        self, CODE_TEXT, CONTRAST, CORNERS, GLASS, PANELS, Prefs, ROW_CORNERS, Range, TEXT, ZOOM,
    },
    rows::{Choice, Line, card, choices, heading, section, toggle},
};
use crate::Action;
use rune::{El, Family, TextStyle, col, row};
use serde::{Deserialize, Serialize};

/// A setting that is one number on a rail.
struct Dial {
    key: &'static str,
    title: &'static str,
    detail: &'static str,
    unit: &'static str,
    range: Range,
    read: fn(&Prefs) -> u16,
    write: fn(&mut Prefs, u16),
}

const DIALS: [Dial; 5] = [
    Dial {
        key: "zoom",
        title: "Zoom",
        detail: "Make everything in the window smaller or larger.",
        unit: "%",
        range: ZOOM,
        read: |p| p.zoom,
        write: |p, v| p.zoom = v,
    },
    Dial {
        key: "contrast",
        title: "Contrast",
        detail: "Adjust the contrast of colors and borders across the interface.",
        unit: "%",
        range: CONTRAST,
        read: |p| p.contrast,
        write: |p, v| p.contrast = v,
    },
    Dial {
        key: "glass",
        title: "Glass opacity",
        detail: "Higher values make menus, dialogs, and the composer more solid.",
        unit: "%",
        range: GLASS,
        read: |p| p.glass,
        write: |p, v| p.glass = v,
    },
    Dial {
        key: "corners",
        title: "Corner radius",
        detail: "Set how round buttons, cards and menus are. 0% is square.",
        unit: "%",
        range: CORNERS,
        read: |p| p.corners,
        write: |p, v| p.corners = v,
    },
    Dial {
        key: "row-corner",
        title: "Thread corner radius",
        detail: "Set how round a thread's row is in the sidebar.",
        unit: " px",
        range: ROW_CORNERS,
        read: |p| p.row_corner,
        write: |p, v| p.row_corner = v,
    },
];

/// How this window shows conversations. `contrast` and `motion` are read from
/// older sessions only: `preferences.json` keeps those two now.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default)]
pub struct Look {
    #[serde(skip_serializing_if = "Level::normal")]
    contrast: Level,
    weight: Level,
    #[serde(skip_serializing_if = "Level::normal")]
    motion: Level,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
enum Level {
    #[default]
    Normal,
    Medium,
    High,
}

impl Level {
    #[expect(
        clippy::trivially_copy_pass_by_ref,
        reason = "serde passes the field by reference"
    )]
    fn normal(&self) -> bool {
        *self == Self::Normal
    }
}

impl Look {
    pub fn weight(self) -> f32 {
        match self.weight {
            Level::Normal => 400.,
            Level::Medium => 450.,
            Level::High => 500.,
        }
    }

    /// The preferences an earlier version kept in the window's session.
    pub(super) fn previous(self) -> Prefs {
        Prefs {
            contrast: match self.contrast {
                Level::Normal => 100,
                Level::Medium => 125,
                Level::High => 150,
            },
            panel_ms: match self.motion {
                Level::Normal => prefs::PANEL_MS,
                Level::Medium => 300,
                Level::High => 0,
            },
            ..Prefs::default()
        }
    }
}

/// The synced width, and whether this device widens a readable column.
const WIDTHS: [((Width, bool), &str); 3] = [
    ((Width::Reading, false), "Comfortable"),
    ((Width::Reading, true), "Wide"),
    ((Width::Full, false), "Full"),
];
const ROWS: [(bool, &str); 2] = [(false, "Detailed"), (true, "Compact")];
const EFFORT: [(bool, &str); 2] = [(false, "Word"), (true, "Bars")];
const WEIGHTS: [(Level, &str); 3] = [
    (Level::Normal, "Regular"),
    (Level::Medium, "Book"),
    (Level::High, "Medium"),
];

/// A family by name, if it is installed here.
fn family(name: Option<&String>) -> Option<Family> {
    let name = name?;
    rune::text::installed_families()
        .iter()
        .find(|f| f.name() == name)
        .map(|f| Family::Named(f.name()))
}

impl super::Options {
    pub(super) fn read_fonts(&mut self) {
        if self.fonts.is_empty() {
            self.fonts = rune::text::installed_families()
                .iter()
                .take(2000)
                .map(|f| f.name().to_owned())
                .collect();
        }
    }
}

impl Studio {
    pub fn apply_look(&mut self, look: Look) {
        self.display.look = look;
        self.options.open = None;
    }

    /// The composer's text: its own size and family, unscaled by the interface.
    pub fn prompt_style(&self) -> TextStyle {
        let p = self.options.shown();
        let size = f32::from(p.prompt_size) / p.enlarged();
        if p.prompt_size == 14 && p.prompt_font.is_none() && self.display.chat.large {
            return self.message_style();
        }
        let style = TextStyle::new(size, self.display.look.weight()).lh((size * 22. / 14.).round());
        match family(p.prompt_font.as_ref()) {
            Some(family) => style.family(family),
            None => style,
        }
    }

    /// Code blocks, diffs and file previews.
    pub fn code_style(&self) -> TextStyle {
        let p = self.options.shown();
        let size = f32::from(p.code_size) / p.enlarged();
        TextStyle::new(size, 400.)
            .mono()
            .lh((size * 20. / 13.).round())
    }

    pub(super) fn appearance_page(&self, list: El, narrow: bool) -> El {
        let c = self.data.colors;
        let mut themes = row().flex_wrap().gap(10.);
        let glass = omarchycode::vetro() || self.data.settings.theme == "vetro";
        for (value, label) in [
            ("black", "Black"),
            ("system", "Omarchy"),
            ("vetro", "Vetro"),
            ("dark", "Dark"),
            ("light", "Light"),
        ] {
            if value != "vetro" || glass {
                themes = themes.child(self.preview_theme(value, label, narrow));
            }
        }
        list.child(
            col()
                .w_full()
                .gap(10.)
                .pb(20.)
                .child(row().px(16.).child(heading(c, "Colors & themes")))
                .child(card(c, [col().padding(16.).child(themes)])),
        )
        .child(section(
            c,
            "Interface",
            self.interface_rows().into_iter().chain(self.density_rows()),
        ))
        .child(section(c, "Typography", self.typography_rows()))
    }

    fn interface_rows(&self) -> Vec<El> {
        let c = self.data.colors;
        let now = self.options.shown();
        let stock = Prefs::default();
        let mut rows: Vec<El> = DIALS
            .iter()
            .map(|dial| {
                let value = (dial.read)(now);
                Line::new(dial.key, dial.title, dial.detail)
                    .reset(value != (dial.read)(&stock), || {
                        prefs::set(now, |p| (dial.write)(p, (dial.read)(&stock)))
                    })
                    .show(
                        c,
                        self.slider(
                            (dial.key, dial.title),
                            (value, dial.unit),
                            dial.range,
                            dial.write,
                        ),
                    )
            })
            .collect();
        rows.push(
            Line::new(
                "width",
                "Chat width",
                "Set how wide messages and the composer can grow on large screens.",
            )
            .reset(self.width_name() != "Comfortable", || {
                Action::ChatWidth(Width::Reading, false)
            })
            .show(
                c,
                self.dropdown("chat-width", "Chat width", self.width_name()),
            ),
        );
        rows
    }

    fn density_rows(&self) -> Vec<El> {
        let c = self.data.colors;
        let p = self.options.shown();
        let d = self.display;
        vec![
            Line::new(
                "rows",
                "Sidebar thread rows",
                "Show a thread's model below its title, or keep each thread on one line.",
            )
            .reset(d.compact, || {
                Action::Display(Display {
                    compact: false,
                    ..d
                })
            })
            .show(
                c,
                self.dropdown(
                    "thread-rows",
                    "Sidebar thread rows",
                    if d.compact { "Compact" } else { "Detailed" },
                ),
            ),
            Line::new(
                "effort",
                "Effort display",
                "Show reasoning effort in the composer as its name, such as High, or as bars.",
            )
            .reset(p.effort_bars, || prefs::set(p, |p| p.effort_bars = false))
            .show(
                c,
                self.dropdown(
                    "effort-display",
                    "Effort display",
                    if p.effort_bars { "Bars" } else { "Word" },
                ),
            ),
            Line::new(
                "panels",
                "Panel animations",
                "Set how fast panels open and close. 0 ms turns the animation off.",
            )
            .reset(p.panel_ms != prefs::PANEL_MS, || {
                prefs::set(p, |p| p.panel_ms = prefs::PANEL_MS)
            })
            .show(
                c,
                self.slider(
                    ("panels", "Panel animations"),
                    (p.panel_ms, " ms"),
                    PANELS,
                    |p, v| p.panel_ms = v,
                ),
            ),
        ]
    }

    fn typography_rows(&self) -> Vec<El> {
        let c = self.data.colors;
        let p = self.options.shown();
        let mut rows = Vec::new();
        rows.extend(self.font_rows(
            (
                "interface-font",
                "Interface font",
                "Everything outside code blocks and the prompt.",
            ),
            (p.interface_font.as_ref(), p.interface_size, 16),
            |p, font| p.interface_font = font,
            |p, size| p.interface_size = size,
        ));
        rows.push(self.conversation_row());
        rows.extend(self.font_rows(
            (
                "prompt-font",
                "Prompt font",
                "Only the box you write prompts in. Mono works well here.",
            ),
            (p.prompt_font.as_ref(), p.prompt_size, 14),
            |p, font| p.prompt_font = font,
            |p, size| p.prompt_size = size,
        ));
        rows.extend(self.font_rows(
            (
                "code-font",
                "Code font",
                "Code blocks, diffs, and file previews.",
            ),
            (p.code_font.as_ref(), p.code_size, 13),
            |p, font| p.code_font = font,
            |p, size| p.code_size = size,
        ));
        rows.push(
            Line::new(
                "wrap",
                "Word wrap",
                "Wrap long lines in code blocks and diffs.",
            )
            .reset(!p.wrap, || prefs::set(p, |p| p.wrap = true))
            .show(
                c,
                toggle(
                    "word-wrap",
                    "Word wrap",
                    p.wrap,
                    c,
                    prefs::set(p, |p| p.wrap = !p.wrap),
                ),
            ),
        );
        rows
    }

    fn font_rows(
        &self,
        (key, title, detail): (&'static str, &'static str, &'static str),
        (font, size, stock): (Option<&String>, u16, u16),
        family: fn(&mut Prefs, Option<String>),
        resize: fn(&mut Prefs, u16),
    ) -> [El; 2] {
        let c = self.data.colors;
        let p = self.options.shown();
        let range = if key == "code-font" { CODE_TEXT } else { TEXT };
        let name = font.map_or("Theme default", String::as_str);
        let sizes = format!("{title} size");
        [
            Line::new(key, title, detail)
                .reset(font.is_some(), || prefs::set(p, |p| family(p, None)))
                .show(c, self.dropdown(key, title, name)),
            Line::new(&format!("{key}-size"), &sizes, "")
                .reset(size != stock, || prefs::set(p, |p| resize(p, stock)))
                .show(
                    c,
                    self.slider(
                        (&format!("{key}-size"), &sizes),
                        (size, " px"),
                        range,
                        resize,
                    ),
                ),
        ]
    }

    fn conversation_row(&self) -> El {
        let c = self.data.colors;
        let d = self.display;
        let name = WEIGHTS
            .iter()
            .find(|(level, _)| *level == d.look.weight)
            .map_or("Regular", |(_, name)| name);
        let large = |large| {
            Action::Display(Display {
                chat: Chat { large, ..d.chat },
                ..d
            })
        };
        col()
            .child(
                Line::new(
                    "large",
                    "Larger conversation text",
                    "Read messages at 17 px instead of 14 px.",
                )
                .reset(d.chat.large, || large(false))
                .show(
                    c,
                    toggle(
                        "large-body",
                        "Larger conversation text",
                        d.chat.large,
                        c,
                        large(!d.chat.large),
                    ),
                ),
            )
            .child(rune::el().h(1.).w_full().fill(c.line.alpha(0.5)))
            .child(
                Line::new(
                    "weight",
                    "Conversation weight",
                    "How heavy messages and prompts are drawn.",
                )
                .reset(d.look.weight != Level::Normal, || {
                    Action::Look(Look {
                        weight: Level::Normal,
                        ..d.look
                    })
                })
                .show(c, self.dropdown("weight", "Conversation weight", name)),
            )
    }

    fn chat_width(&self) -> (Width, bool) {
        let wide = self.display.wide;
        (wide, wide == Width::Reading && self.options.now.wide)
    }

    fn width_name(&self) -> &'static str {
        match self.chat_width() {
            (Width::Full, _) => "Full",
            (Width::Reading, true) => "Wide",
            (Width::Reading, false) => "Comfortable",
        }
    }

    /// The menu of a font select: the theme's own, then what is installed.
    fn font_choices(
        &self,
        now: Option<&String>,
        set: fn(&mut Prefs, Option<String>),
    ) -> Vec<Choice> {
        let p = self.options.shown();
        let stock = Choice::new(
            "font-default",
            "Theme default",
            now.is_none(),
            prefs::set(p, |p| set(p, None)),
        );
        std::iter::once(stock)
            .chain(self.options.fonts.iter().map(|name| {
                Choice::new(
                    format!("font-{name}"),
                    name.clone(),
                    now == Some(name),
                    prefs::set(p, |p| set(p, Some(name.clone()))),
                )
            }))
            .collect()
    }

    pub(super) fn appearance_choices(&self, key: &str) -> Vec<Choice> {
        let p = self.options.shown();
        let d = self.display;
        match key {
            "chat-width" => choices(key, &WIDTHS, self.chat_width(), |(width, wide)| {
                Action::ChatWidth(width, wide)
            }),
            "thread-rows" => choices(key, &ROWS, d.compact, |compact| {
                Action::Display(Display { compact, ..d })
            }),
            "effort-display" => choices(key, &EFFORT, p.effort_bars, |v| {
                prefs::set(p, |p| p.effort_bars = v)
            }),
            "weight" => choices(key, &WEIGHTS, d.look.weight, |weight| {
                Action::Look(Look { weight, ..d.look })
            }),
            "interface-font" => {
                self.font_choices(p.interface_font.as_ref(), |p, f| p.interface_font = f)
            }
            "prompt-font" => self.font_choices(p.prompt_font.as_ref(), |p, f| p.prompt_font = f),
            "code-font" => self.font_choices(p.code_font.as_ref(), |p, f| p.code_font = f),
            _ => Vec::new(),
        }
    }

    /// Chat width spans the synced setting (full or not) and this device's "wide".
    pub fn set_chat_width(&mut self, width: Width, wide: bool, tx: &mut rune::Tx) {
        let mut next = self.options.now.clone();
        next.wide = wide;
        self.option_input(prefs::Input::Set(Box::new(next)), tx);
        if self.display.wide != width {
            self.display.wide = width;
            self.change_interface();
        }
    }
}
