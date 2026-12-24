mod appearance;
mod behavior;
mod nav;
mod pages;
mod prefs;
pub mod rows;
use crate::{
    Action, Panel, Studio,
    controls::{Icon, LABEL, button, scroll},
    frame::Frame,
    theme::Colors,
};
pub use appearance::Look;
pub use prefs::{Calls, Hours, Input as OptionInput, Leave, Options, Projects, replace};
use rune::{El, TextStyle, col, el, row, text};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Display {
    pub recent: bool,
    pub compact: bool,
    pub inspector: bool,
    /// Shows tokens, speed and compactions in and beside a thread.
    pub expert: crate::expert::Shown,
    /// The Experimental panel is open.
    pub lab: crate::expert::Shown,
    /// What the computer and its agents do right now.
    pub activity: crate::expert::Shown,
    pub chat: Chat,
    pub wide: Width,
    pub look: Look,
}

pub use omarchycode::interface::{Chat, Width};

/// A page of Settings, named and grouped as T3 Code's are.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    #[default]
    Providers,
    General,
    Appearance,
    Chat,
    Usage,
    Voice,
    Shortcuts,
    Workspace,
    Source,
    Devices,
    Access,
    Diagnostics,
    About,
    Accounts,
    Models,
    Skills,
    Passwords,
    TwoFactor,
    Extensions,
    Routines,
}

impl Page {
    /// The navigation's groups. An empty heading only leaves a gap.
    const GROUPS: [(&'static str, &'static [Self]); 6] = [
        (
            "",
            &[
                Self::General,
                Self::Appearance,
                Self::Chat,
                Self::Shortcuts,
                Self::Voice,
            ],
        ),
        (
            "Agents",
            &[
                Self::Providers,
                Self::Accounts,
                Self::Models,
                Self::Skills,
                Self::Passwords,
                Self::TwoFactor,
                Self::Usage,
            ],
        ),
        ("Add-ons", &[Self::Extensions, Self::Routines]),
        ("Code", &[Self::Workspace, Self::Source]),
        ("Connections", &[Self::Devices, Self::Access]),
        ("", &[Self::Diagnostics, Self::About]),
    ];

    fn info(self) -> (&'static str, Icon) {
        match self {
            Self::General => ("General", Icon::Sliders),
            Self::Appearance => ("Appearance", Icon::Palette),
            Self::Chat => ("Chat", Icon::Prompt),
            Self::Voice => ("Voice", Icon::Mic),
            Self::Devices => ("Environments", Icon::Server),
            Self::Access => ("Sharing & access", Icon::Shield),
            Self::Providers => ("Providers", Icon::Terminal),
            Self::Usage => ("Usage", Icon::Usage),
            Self::Workspace => ("Projects", Icon::Folder),
            Self::Source => ("Source control", Icon::Git),
            Self::Shortcuts => ("Keybindings", Icon::Keyboard),
            Self::Accounts => ("Accounts", Icon::People),
            Self::Models => ("Models", Icon::Star),
            Self::Skills => ("Skills & MCP", Icon::Sparkle),
            Self::Passwords => ("Passwords", Icon::Key),
            Self::TwoFactor => ("Two-factor codes", Icon::Code),
            Self::Extensions => ("Extensions", Icon::Puzzle),
            Self::Routines => ("Routines", Icon::Clock),
            Self::Diagnostics => ("Maintenance", Icon::Wrench),
            Self::About => ("About", Icon::Info),
        }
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
    /// Opens the settings at a page, from anywhere.
    pub fn go_to_section(&mut self, section: Page, tx: &mut rune::Tx) {
        if self.panel != Some(Panel::Settings) {
            self.show(Panel::Settings, tx);
        }
        self.set_section(section);
    }

    pub fn set_section(&mut self, section: Page) {
        self.accounts.reset();
        self.section = section;
        self.options.open = None;
        self.keys.recording = None;
        self.devices.confirm = None;
        self.devices.scan.code = None;
        self.read_page_data();
        self.settings_filter.clear();
    }

    pub fn settings_view(&self, width: f32, frame: Frame) -> El {
        let c = self.data.colors;
        let narrow = width < 760.;
        let nav = self.settings_nav(narrow, frame);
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
        page = page
            .child(self.settings_title(self.section, narrow, frame))
            .child(self.settings_body(self.section, narrow));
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

    fn settings_title(&self, current: Page, narrow: bool, frame: Frame) -> El {
        let c = self.data.colors;
        let title = current.info().0;
        // The Usage toggles give way before the page's name does.
        let toggles = current == Page::Usage && !narrow;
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
                    .truncate()
                    .shrink_by(if toggles { 0. } else { 1. }),
            );
        if toggles {
            top = top.child(self.usage_toggles(false));
        }
        if frame.custom {
            top.h(crate::frame::HEIGHT)
        } else {
            top
        }
    }

    fn settings_body(&self, page: Page, narrow: bool) -> El {
        let list = scroll(format!("settings-{}", page.info().0)).gap(12.);
        match page {
            Page::General => self.general_page(list),
            Page::Appearance => self.appearance_page(list, narrow),
            Page::Chat => self.chat_page(list),
            Page::Voice => self.voice_settings(self.dictation_settings(list)),
            Page::Providers => self.harness_settings(self.manage_profiles(list)),
            Page::Accounts => self.accounts_view(list),
            Page::Models => self.model_settings(list),
            Page::Skills => self.abilities_page(list),
            Page::Passwords => self.passwords_page(list),
            Page::TwoFactor => self.twofa_page(list),
            Page::Extensions => self.extensions_page(list),
            Page::Routines => self.routines_page(list),
            Page::Usage => self.usage_settings(list, narrow),
            Page::Workspace => self.projects_page(list),
            Page::Source => self.source_page(),
            Page::Devices => self.device_settings(list, narrow),
            Page::Access => self.access_settings(list, narrow),
            Page::Shortcuts => self.keybindings_page(list),
            Page::Diagnostics => self.maintenance_page(list),
            Page::About => self.about_page(list),
        }
    }

    fn preview_theme(&self, value: &str, label: &str, narrow: bool) -> El {
        let c = self.data.colors;
        let p = if matches!(value, "system" | "vetro") {
            self.system_colors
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
        let mut name = row()
            .center_y()
            .gap(5.)
            .child(text(label).font(LABEL).color(c.text).grow(1.));
        if selected {
            name = name.child(Icon::Check.draw(16., c.signal));
        }
        button(
            format!("theme-{value}"),
            label,
            c,
            Action::Preferences(choice),
        )
        .w(if narrow { 130. } else { 136. })
        .h(111.)
        .padding(6.)
        .radius(c.soft(12.))
        .border(
            if selected { 2. } else { 1. },
            if selected { c.signal } else { c.line },
        )
        .child(col().grow(1.).gap(7.).child(preview).child(name))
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

    /// T3's Usage page: limits, or cost and tokens over a range. Narrow
    /// windows carry the header's toggles at the top of the page instead.
    fn usage_settings(&self, mut list: El, narrow: bool) -> El {
        if narrow {
            list = list.child(self.usage_toggles(true));
        }
        if self.accounts.statistics.metric == crate::statistics::Metric::Limits {
            self.limits_page(list)
        } else {
            self.statistics_page(list, narrow)
        }
    }

    /// How large and heavy messages are. The composer has its own size.
    pub fn message_style(&self) -> TextStyle {
        let weight = self.display.look.weight();
        if self.display.chat.large {
            TextStyle::new(17., weight).lh(26.)
        } else {
            TextStyle::new(14., weight).lh(22.)
        }
    }

    pub fn column_width(&self) -> f32 {
        match self.display.wide {
            Width::Full => 10000.,
            Width::Reading if self.options.now.wide => 1152.,
            Width::Reading => 736.,
        }
    }
}

#[cfg(test)]
mod tests;
