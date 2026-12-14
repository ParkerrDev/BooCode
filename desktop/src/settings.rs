mod appearance;
use crate::{
    Action, Panel, Studio,
    controls::{CAPTION, Icon, LABEL, TITLE, button, named, scroll, small},
    frame::Frame,
    theme::Colors,
};
pub use appearance::Look;
use rune::{El, TextStyle, col, el, row, text, text_input};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Display {
    pub recent: bool,
    pub compact: bool,
    pub inspector: bool,
    pub chat: Chat,
    pub wide: Width,
    pub look: Look,
}

pub use omarchycode::interface::{Chat, Width};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    #[default]
    Providers,
    General,
    Appearance,
    Usage,
    Voice,
    Shortcuts,
    Workspace,
    Devices,
    Diagnostics,
    Accounts,
    Models,
}

impl Page {
    const ALL: [Self; 11] = [
        Self::General,
        Self::Appearance,
        Self::Workspace,
        Self::Voice,
        Self::Devices,
        Self::Providers,
        Self::Accounts,
        Self::Models,
        Self::Usage,
        Self::Shortcuts,
        Self::Diagnostics,
    ];

    fn info(self) -> (&'static str, Icon, &'static str) {
        match self {
            Self::General => (
                "General",
                Icon::Sliders,
                "enter send composer prompt editor text markdown chat",
            ),
            Self::Appearance => (
                "Appearance",
                Icon::Palette,
                "theme system omarchy black dark light font text size layout width contrast weight animation motion panels",
            ),
            Self::Voice => (
                "Voice",
                Icon::Speaker,
                "speech sound listen audio read aloud narration playback piper speed",
            ),
            Self::Devices => (
                "Devices",
                Icon::Devices,
                "sync pair access grants phone remote computer revoke",
            ),
            Self::Providers => (
                "Providers",
                Icon::Terminal,
                "accounts profiles default add enable disable edit model",
            ),
            Self::Usage => (
                "Usage limits",
                Icon::Models,
                "providers reset windows quota credits meter",
            ),
            Self::Workspace => (
                "Workspace",
                Icon::Grid,
                "sidebar projects recent group compact panes layout folders",
            ),
            Self::Shortcuts => (
                "Keyboard",
                Icon::Keyboard,
                "shortcuts keybindings commands hotkeys",
            ),
            Self::Accounts => (
                "Accounts",
                Icon::People,
                "sign in login authentication session sign out codex claude",
            ),
            Self::Models => (
                "Models",
                Icon::Star,
                "favorite hidden catalog custom selector reasoning effort",
            ),
            Self::Diagnostics => (
                "Support & updates",
                Icon::Reports,
                "reports crash bug upstream review versions errors tools",
            ),
        }
    }

    fn matches(self, q: &str) -> bool {
        let (title, _, tags) = self.info();
        title.to_lowercase().contains(q) || tags.contains(q)
    }
}

pub fn switch(c: Colors, on: bool) -> El {
    let track = row()
        .w(34.)
        .h(20.)
        .radius(10.)
        .padding(3.)
        .center_y()
        .fill(if on { c.accent } else { c.text.alpha(0.18) });
    let track = if on { track.justify_end() } else { track };
    track.child(
        el().w(14.)
            .h(14.)
            .radius(7.)
            .fill(if on { c.ink() } else { c.text }),
    )
}

impl Studio {
    pub fn set_section(&mut self, section: Page) {
        self.accounts.reset();
        self.section = section;
        self.devices.confirm = None;
        self.devices.code = None;
        if section == Page::Voice {
            self.discover_voices();
        }
        if section == Page::Devices {
            self.read_devices();
        }
        self.settings_filter.clear();
    }

    pub fn settings_view(&self, width: f32, frame: Frame) -> El {
        let c = self.data.colors;
        let narrow = width < 760.;
        let query = self.settings_filter.text.trim().to_lowercase();
        let current = if self.section.matches(&query) {
            Some(self.section)
        } else {
            Page::ALL.into_iter().find(|p| p.matches(&query))
        };
        let nav = self.settings_nav(current, &query, narrow, frame);
        let mut page = col()
            .grow(1.)
            .min_h(0.)
            .w_full()
            .max_w(830.)
            .px(if narrow { 16. } else { 38. })
            .pt(if frame.custom {
                0.
            } else if narrow {
                18.
            } else {
                32.
            })
            .pb(if narrow { 18. } else { 32. })
            .gap(20.);
        page = page.child(self.settings_title(current, narrow, frame));
        if let Some(tab) = current {
            page = page.child(self.settings_body(tab, narrow));
        } else {
            page = page.child(named(
                "clear-filter",
                "Clear search",
                Icon::X,
                c,
                Action::Section(self.section),
            ));
        }
        let content = col().grow(1.).shrink().min_w(0.).center_y().child(page);
        row()
            .key("settings-page")
            .grow(1.)
            .min_h(0.)
            .w_full()
            .child(nav)
            .child(el().w(1.).fill(c.line.alpha(0.6)))
            .child(content)
    }

    fn settings_title(&self, current: Option<Page>, narrow: bool, frame: Frame) -> El {
        let c = self.data.colors;
        let title = current.map_or("No matching settings", |p| p.info().0);
        let mut top = frame
            .band(row())
            .pr(frame.trailing)
            .center_y()
            .gap(12.)
            .child(
                text(title)
                    .font(TextStyle::new(if narrow { 20. } else { 24. }, 610.))
                    .color(c.text)
                    .min_w(0.)
                    .grow(1.)
                    .shrink()
                    .truncate(),
            );
        if current == Some(Page::Usage) {
            top = top.child(small(
                "refresh-usage",
                "Refresh usage",
                Icon::Refresh,
                c,
                Action::Refresh,
            ));
        }
        if frame.custom {
            top.h(crate::frame::HEIGHT)
        } else {
            top
        }
    }

    fn settings_nav(&self, current: Option<Page>, query: &str, narrow: bool, frame: Frame) -> El {
        let c = self.data.colors;
        let back = self.settings_back(narrow, frame);
        let mut rows = scroll("preferences-categories").gap(3.);
        for page in Page::ALL {
            if !page.matches(query) {
                continue;
            }
            let (label, symbol, _) = page.info();
            let active = Some(page) == current;
            let tone = if active { c.text } else { c.muted };
            let key = format!("{page:?}").to_ascii_lowercase();
            let mut tab = button(format!("category-{key}"), label, c, Action::Section(page))
                .h(37.)
                .gap(10.);
            if active {
                tab = tab.fill(c.text.alpha(0.09));
            }
            rows = rows.child(
                tab.child(symbol.draw(17., tone))
                    .child(text(label).font(LABEL).color(tone).shrink().truncate()),
            );
        }
        col()
            .w(if narrow { 173. } else { 245. })
            .h_full()
            .padding(if narrow { 9. } else { 16. })
            .pt(if frame.custom {
                0.
            } else if narrow {
                9.
            } else {
                16.
            })
            .fill(c.rail)
            .gap(18.)
            .child(back)
            .child(self.filter_bar())
            .child(rows)
            .child(
                text(concat!("P3 Code   ", env!("CARGO_PKG_VERSION")))
                    .font(CAPTION)
                    .color(c.muted)
                    .px(9.),
            )
    }

    fn settings_back(&self, narrow: bool, frame: Frame) -> El {
        let c = self.data.colors;
        let mut back = button("close-panel", "Back to workspace", c, Action::Dismiss)
            .help("Back to workspace (Esc)")
            .child(Icon::Back.draw(18., c.muted));
        if !narrow || frame.leading == 0. {
            back = back.child(
                text("Settings")
                    .font(TextStyle::new(16., 600.))
                    .color(c.text),
            );
        }
        if frame.custom {
            frame
                .band(row())
                .h(crate::frame::HEIGHT)
                .center_y()
                .pl(frame.leading)
                .child(back)
        } else {
            back
        }
    }

    fn filter_bar(&self) -> El {
        let c = self.data.colors;
        let field = text_input(&self.settings_filter, LABEL)
            .key("settings-filter")
            .label("Search settings")
            .placeholder("Search settings", c.muted)
            .single_line()
            .color(c.text)
            .min_w(0.)
            .grow(1.)
            .shrink()
            .on_edit(|s: &mut Self| &mut s.settings_filter)
            .on_input_change(|s: &mut Self, _| {
                let query = s.settings_filter.text.trim().to_lowercase();
                if !query.is_empty() && Page::Voice.matches(&query) && s.speech.needs_list() {
                    s.discover_voices();
                }
            });
        let mut bar = row()
            .gap(7.)
            .center_y()
            .px(9.)
            .h(35.)
            .fill(c.text.alpha(0.05))
            .radius(9.)
            .border(
                1.,
                if self.settings_filter.focused {
                    c.signal
                } else {
                    c.line.alpha(0.55)
                },
            )
            .child(Icon::Search.draw(15., c.muted))
            .child(field);
        if !self.settings_filter.text.is_empty() {
            bar = bar.child(
                small(
                    "clear-filter-field",
                    "Clear search",
                    Icon::X,
                    c,
                    Action::Section(self.section),
                )
                .w(20.),
            );
        }
        bar
    }

    fn settings_body(&self, page: Page, narrow: bool) -> El {
        let c = self.data.colors;
        let list = scroll(format!("settings-{}", page.info().0)).gap(12.);
        match page {
            Page::General => self.general_settings(list),
            Page::Appearance => self.appearance(list, narrow),
            Page::Voice => self.voice_settings(self.dictation_settings(list)),
            Page::Providers => self.harness_settings(self.manage_profiles(list)),
            Page::Accounts => self.accounts_view(list),
            Page::Models => self.model_settings(list),
            Page::Usage => self.usage_settings(list),
            Page::Workspace => self.workspace_settings(list),
            Page::Devices => self.device_settings(list, narrow),
            Page::Shortcuts => self.help(),
            Page::Diagnostics => list
                .child(self.updates())
                .child(self.setting_link(
                    "settings-inbox",
                    "Crash reports",
                    Icon::Reports,
                    Action::Show(Panel::Inbox),
                ))
                .child(self.setting_link(
                    "settings-reviews",
                    "Upstream reviews",
                    Icon::Pull,
                    Action::Show(Panel::Upstream),
                ))
                .child(
                    text(format!(
                        "P3 Code {} · {} · {}",
                        env!("CARGO_PKG_VERSION"),
                        std::env::consts::OS,
                        std::env::consts::ARCH
                    ))
                    .font(LABEL)
                    .color(c.muted)
                    .wrap(),
                ),
        }
    }

    fn general_settings(&self, list: El) -> El {
        let d = self.display;
        list.child(self.setting(
            "command-send",
            if cfg!(target_os = "macos") {
                "Send with Cmd+Enter"
            } else {
                "Send with Ctrl+Enter"
            },
            "Use Enter for a new line. Shift+Enter always inserts a line break.",
            (
                d.chat.command_send,
                Display {
                    chat: Chat {
                        command_send: !d.chat.command_send,
                        ..d.chat
                    },
                    ..d
                },
            ),
        ))
        .child(self.setting(
            "plain-text",
            "Plain text replies",
            "Show the original Markdown source.",
            (
                d.chat.plain,
                Display {
                    chat: Chat {
                        plain: !d.chat.plain,
                        ..d.chat
                    },
                    ..d
                },
            ),
        ))
        .child(self.setting_link(
            "settings-import",
            "Import projects and history",
            Icon::Folder,
            Action::Show(Panel::Import),
        ))
        .child(self.setting_link(
            "manage-providers",
            "Default provider",
            Icon::People,
            Action::Section(Page::Providers),
        ))
        .child(self.setting_link(
            "prompt-library",
            "Prompt catalog",
            Icon::Catalog,
            Action::Show(Panel::Catalog),
        ))
    }

    fn workspace_settings(&self, list: El) -> El {
        let d = self.display;
        list.child(self.setting(
            "recent-first",
            "Recent conversations",
            "Show threads across projects in one list.",
            (
                d.recent,
                Display {
                    recent: !d.recent,
                    ..d
                },
            ),
        ))
        .child(self.setting(
            "compact-rows",
            "Compact sidebar",
            "Keep each conversation on one line.",
            (
                d.compact,
                Display {
                    compact: !d.compact,
                    ..d
                },
            ),
        ))
        .child(self.setting_link(
            "workspace-folder",
            "Project folders",
            Icon::Folder,
            Action::Show(Panel::Folder),
        ))
        .child(self.setting_link(
            "workspace-changes",
            "Changes and worktrees",
            Icon::Git,
            Action::Show(Panel::Changes),
        ))
        .child(self.setting_link(
            "workspace-github",
            "GitHub",
            Icon::Pull,
            Action::Show(Panel::Github),
        ))
    }

    fn setting_link(&self, key: &str, label: &str, icon: Icon, action: Action) -> El {
        let c = self.data.colors;
        button(key, label, c, action)
            .h(48.)
            .px(14.)
            .fill(c.rail)
            .radius(10.)
            .child(icon.draw(18., c.muted))
            .child(
                text(label)
                    .font(LABEL)
                    .color(c.text)
                    .grow(1.)
                    .min_w(0.)
                    .shrink()
                    .truncate(),
            )
            .child(Icon::Chevron.draw(15., c.muted))
    }

    fn setting(&self, key: &str, title: &str, detail: &str, state: (bool, Display)) -> El {
        let (on, next) = state;
        let c = self.data.colors;
        button(
            key,
            format!("{title}, {}", if on { "on" } else { "off" }),
            c,
            Action::Display(next),
        )
        .fill(c.rail)
        .radius(12.)
        .px(15.)
        .h(84.)
        .gap(14.)
        .child(
            col()
                .min_w(0.)
                .shrink()
                .grow(1.)
                .gap(5.)
                .child(text(title).font(TITLE).color(c.text).wrap())
                .child(text(detail).font(LABEL).color(c.muted).wrap()),
        )
        .child(switch(c, on))
    }

    fn appearance(&self, mut list: El, narrow: bool) -> El {
        let d = self.display;
        let c = self.data.colors;
        let mut themes = row().flex_wrap().gap(10.);
        for (value, name, note) in [
            ("black", "Pure black", "Default"),
            ("system", "System", "Follows Omarchy"),
            ("dark", "Dark", ""),
            ("light", "Light", ""),
        ] {
            themes = themes.child(self.preview_theme(value, (name, note), narrow));
        }
        list = list
            .child(text("Theme").font(TITLE).color(c.text))
            .child(themes);
        self.interface_settings(list.child(el().h(4.)), narrow)
            .child(self.setting(
                "large-body",
                "Larger conversation text",
                "Increase the text size of messages and the composer.",
                (
                    d.chat.large,
                    Display {
                        chat: Chat {
                            large: !d.chat.large,
                            ..d.chat
                        },
                        ..d
                    },
                ),
            ))
            .child(self.setting(
                "wide-body",
                "Wide conversations",
                "Use the full pane width for messages and drafts.",
                (
                    d.wide == Width::Full,
                    Display {
                        wide: if d.wide == Width::Full {
                            Width::Reading
                        } else {
                            Width::Full
                        },
                        ..d
                    },
                ),
            ))
    }

    /// A theme card: a preview, the theme's name with a check when chosen, and an optional note
    /// on its own line, so the name and check fit the narrowest card at every scale.
    fn preview_theme(&self, value: &str, (name, note): (&str, &str), narrow: bool) -> El {
        let c = self.data.colors;
        let p = if value == "system" {
            self.system.colors
        } else {
            Colors::current(value)
        };
        let choice = omarchycode::Settings {
            theme: value.into(),
            provider: self
                .data
                .settings
                .provider
                .clone()
                .filter(|name| self.data.overview.providers.iter().any(|p| &p.name == name)),
        };
        let selected = self.data.settings.theme == value;
        let preview = Self::theme_sample(p);
        let mut title = row().center_y().gap(5.).child(
            text(name)
                .key(format!("theme-{value}-name"))
                .font(LABEL)
                .color(c.text)
                .grow(1.)
                .shrink()
                .min_w(0.)
                .truncate(),
        );
        if selected {
            title = title.child(
                el().key(format!("theme-{value}-check"))
                    .child(Icon::Check.draw(16., c.signal)),
            );
        }
        let mut label = col().gap(1.).child(title);
        if !note.is_empty() {
            label = label.child(
                text(note)
                    .key(format!("theme-{value}-note"))
                    .font(CAPTION)
                    .color(c.muted)
                    .truncate(),
            );
        }
        let spoken = if note.is_empty() {
            name.to_owned()
        } else {
            format!("{name}, {note}")
        };
        button(
            format!("theme-{value}"),
            spoken,
            c,
            Action::Preferences(choice),
        )
        .checked(selected)
        .w(if narrow { 130. } else { 148. })
        .h(126.)
        .padding(6.)
        .radius(12.)
        .border(
            if selected { 2. } else { 1. },
            if selected { c.signal } else { c.line },
        )
        .child(
            col()
                .grow(1.)
                .min_w(0.)
                .h_full()
                .gap(7.)
                .child(preview)
                .child(label),
        )
    }

    fn theme_sample(p: Colors) -> El {
        let mut side = col().w(28.).padding(4.).gap(4.).fill(p.rail);
        for i in 0..4 {
            side = side.child(el().h(4.).radius(2.).fill(if i == 1 {
                p.accent
            } else {
                p.muted.alpha(0.45)
            }));
        }
        let canvas = col()
            .grow(1.)
            .min_w(0.)
            .padding(6.)
            .gap(4.)
            .child(
                row()
                    .justify_end()
                    .child(el().w(44.).h(10.).radius(4.).fill(p.surface)),
            )
            .child(el().h(3.).fill(p.text.alpha(0.66)).radius(1.5))
            .child(el().w(35.).h(3.).fill(p.text.alpha(0.66)).radius(1.5))
            .child(el().grow(1.))
            .child(
                row()
                    .h(16.)
                    .center_y()
                    .px(3.)
                    .radius(5.)
                    .fill(p.surface)
                    .child(el().grow(1.))
                    .child(el().w(9.).h(9.).fill(p.accent).radius(5.)),
            );
        row()
            .h(69.)
            .w_full()
            .fill(p.background)
            .radius(7.)
            .padding(3.)
            .child(side)
            .child(canvas)
    }

    fn usage_settings(&self, list: El) -> El {
        self.limits_page(list)
    }

    pub fn message_style(&self) -> TextStyle {
        if self.display.chat.large {
            TextStyle::new(17., self.display.look.weight()).lh(26.)
        } else {
            TextStyle::new(14., self.display.look.weight()).lh(22.)
        }
    }
    pub fn column_width(&self) -> f32 {
        if self.display.wide == Width::Full {
            10000.
        } else {
            810.
        }
    }
}
