//! T3 Code's settings navigation: grouped pages, and a search that lists the
//! settings themselves.
use super::{Page, Studio};
use crate::{
    Action,
    controls::{CAPTION, Icon, LABEL, button, scroll, small},
    frame::Frame,
};
use rune::{El, Key, TextStyle, col, el, row, text, text_input};

/// Each setting's page, title and the words that also find it.
const INDEX: [(Page, &str, &str); 85] = [
    (
        Page::Diagnostics,
        "Factory reset",
        "start over fresh first new wipe clean undo welcome",
    ),
    (
        Page::Passwords,
        "Import passwords",
        "1password bitwarden csv export move migrate vault",
    ),
    (Page::Passwords, "Export passwords", "backup csv file keep"),
    (
        Page::Passwords,
        "How agents use passwords",
        "ask approve clipboard generate configure manager",
    ),
    (
        Page::TwoFactor,
        "Two-factor codes",
        "2fa totp otp twofa authenticator vault lock unlock",
    ),
    (
        Page::TwoFactor,
        "Agents use texted and emailed codes",
        "sms mail verification sign up",
    ),
    (
        Page::TwoFactor,
        "Open the vault when I log in",
        "remember keyring master password",
    ),
    (
        Page::TwoFactor,
        "Used by agents",
        "activity log codes history",
    ),
    (
        Page::Extensions,
        "Extensions",
        "add-ons plugins marketplace scripts events look override blink lights",
    ),
    (Page::Extensions, "Marketplace", "store plugins skills mcp"),
    (
        Page::Routines,
        "Routines",
        "automation schedule cron clock timer daily",
    ),
    (
        Page::Chat,
        "Agents know about each other",
        "aware chat threads others busy",
    ),
    (
        Page::Diagnostics,
        "Agents go last",
        "priority heavy build slow gentle nice memory",
    ),
    (
        Page::Diagnostics,
        "Storage",
        "disk space clean clear build files scratch agents leftovers",
    ),
    (
        Page::Chat,
        "Refine prompt",
        "improve rewrite style tokens shorter",
    ),
    (
        Page::Providers,
        "Agents manage BooCode",
        "mcp server control organize threads tools",
    ),
    (
        Page::Passwords,
        "Passwords",
        "keep secrets keys tokens vault manager add temporary",
    ),
    (
        Page::Passwords,
        "Keep passwords from models",
        "leak exposed gate check redact protection",
    ),
    (Page::Passwords, "Exposed", "leaked password alert breach"),
    (Page::Skills, "MCP servers", "tools plugins connectors"),
    (
        Page::Skills,
        "Skills",
        "slash commands instructions plugins",
    ),
    (
        Page::Skills,
        "Learned in this project",
        "self improvement instructions brain",
    ),
    (
        Page::Providers,
        "Agent access",
        "permission full approve sandbox yolo mcp",
    ),
    (
        Page::General,
        "Thread notifications",
        "alert desktop finished approval",
    ),
    (
        Page::General,
        "Only when a thread needs you",
        "alert approval failed",
    ),
    (
        Page::General,
        "Project grouping",
        "sidebar recent threads group",
    ),
    (Page::General, "Project order", "sidebar sort"),
    (Page::General, "Quit shortcut", "confirm close exit"),
    (Page::General, "Time format", "clock 12 24 hour"),
    (
        Page::Appearance,
        "Colors & themes",
        "black omarchy vetro dark light color",
    ),
    (
        Page::Appearance,
        "Zoom",
        "size scale smaller larger compact",
    ),
    (Page::Appearance, "Contrast", "border muted color"),
    (
        Page::Appearance,
        "Glass opacity",
        "translucency transparent blur menu",
    ),
    (
        Page::Appearance,
        "Corner radius",
        "border round rounded square corners rounding",
    ),
    (
        Page::Appearance,
        "Thread corner radius",
        "border round rounded sidebar row corners",
    ),
    (Page::Appearance, "Chat width", "wide full column layout"),
    (Page::Appearance, "Sidebar thread rows", "compact density"),
    (Page::Appearance, "Effort display", "reasoning bars word"),
    (Page::Appearance, "Panel animations", "motion speed reduce"),
    (Page::Appearance, "Interface font", "size typography"),
    (
        Page::Appearance,
        "Larger conversation text",
        "size typography",
    ),
    (Page::Appearance, "Conversation weight", "bold light font"),
    (
        Page::Appearance,
        "Prompt font",
        "size composer mono typography",
    ),
    (Page::Appearance, "Code font", "size mono typography diff"),
    (Page::Appearance, "Word wrap", "long lines code"),
    (Page::Chat, "Send shortcut", "enter ctrl new line composer"),
    (
        Page::General,
        "New model notifications",
        "frontier alert release",
    ),
    (
        Page::Chat,
        "Expert mode",
        "tokens speed context compaction panel",
    ),
    (Page::Chat, "Plain text replies", "markdown source"),
    (
        Page::Chat,
        "Open threads at your last message",
        "scroll position",
    ),
    (Page::Chat, "Tool calls in chat", "commands edits hide zen"),
    (
        Page::Shortcuts,
        "Keybindings",
        "shortcuts commands hotkeys keyboard",
    ),
    (
        Page::Voice,
        "Dictation",
        "microphone transcribe voxtype speech",
    ),
    (
        Page::Voice,
        "Read aloud",
        "speech listen narration piper speed",
    ),
    (
        Page::Providers,
        "Providers",
        "cli profiles add enable disable edit",
    ),
    (Page::Providers, "Default provider", "new threads"),
    (Page::Providers, "Harness", "lean system prompt"),
    (
        Page::Accounts,
        "Accounts",
        "sign in login out codex claude authentication",
    ),
    (Page::Models, "Models", "favorite hidden catalog custom"),
    (Page::Usage, "Limits", "quota reset windows credits"),
    (Page::Usage, "Cost and tokens", "statistics spend"),
    (Page::Workspace, "Project folders", "roots directory"),
    (Page::Workspace, "Changes and worktrees", "git diff"),
    (Page::Workspace, "Hide whitespace changes", "diff spaces"),
    (
        Page::Workspace,
        "Projects",
        "edit remove delete empty without threads",
    ),
    (
        Page::Workspace,
        "Import projects and history",
        "t3 codex claude",
    ),
    (Page::Workspace, "Prompt catalog", "saved prompts"),
    (Page::Source, "GitHub", "sign in login profile gh account"),
    (
        Page::Source,
        "Pull requests and issues",
        "review checks merge",
    ),
    (Page::Devices, "GitHub links in this thread", "share sync"),
    (Page::Devices, "This device", "name computer"),
    (Page::Devices, "Environments", "computers sync pair remote"),
    (Page::Devices, "Add environment", "pair pairing code join"),
    (Page::Devices, "Sync automatically", "background"),
    (
        Page::Access,
        "Connect a phone",
        "iphone qr pair scan code mobile firewall port",
    ),
    (Page::Access, "Sync a computer", "qr invite gateway code"),
    (
        Page::Access,
        "Address in pairing codes",
        "lan host fallback",
    ),
    (
        Page::Access,
        "Authorized clients",
        "devices revoke permissions last seen",
    ),
    (
        Page::Diagnostics,
        "Automatic update checks",
        "version release",
    ),
    (
        Page::Diagnostics,
        "Keep awake while agents work",
        "sleep suspend idle",
    ),
    (Page::Diagnostics, "Crash reports", "bug support inbox"),
    (Page::Diagnostics, "Workspace folder", "storage data files"),
    (Page::About, "Version", "update install release changelog"),
    (Page::About, "What's changed", "release notes"),
    (Page::About, "Welcome page", "setup start"),
];

impl Page {
    fn key(self) -> String {
        format!("category-{self:?}").to_ascii_lowercase()
    }
}

/// The settings a search finds, best matches by title first.
fn search(query: &str) -> Vec<(Page, &'static str)> {
    let rank = |(page, title, words): &(Page, &'static str, &str)| {
        let title = title.to_lowercase();
        if title.starts_with(query) {
            0
        } else if title.contains(query) {
            1
        } else if page.info().0.to_lowercase().contains(query) {
            2
        } else if words.contains(query) {
            3
        } else {
            9
        }
    };
    let mut found: Vec<_> = INDEX
        .iter()
        .map(|item| (rank(item), item.0, item.1))
        .filter(|(rank, _, _)| *rank < 9)
        .collect();
    found.sort_by_key(|(rank, _, _)| *rank);
    found
        .into_iter()
        .map(|(_, page, title)| (page, title))
        .collect()
}

impl Studio {
    pub(super) fn settings_nav(&self, narrow: bool, frame: Frame) -> El {
        let c = self.data.colors;
        let query = self.settings_filter.text.trim().to_lowercase();
        let rows = scroll("preferences-categories");
        let rows = if query.is_empty() {
            self.nav_groups(rows)
        } else {
            self.nav_results(rows, &query)
        };
        col()
            .w(if narrow { 173. } else { 245. })
            .h_full()
            .padding(if narrow { 9. } else { 12. })
            .pt(if frame.custom {
                0.
            } else if narrow {
                9.
            } else {
                12.
            })
            .fill(c.rail)
            .gap(12.)
            .child(self.settings_back(narrow, frame))
            .child(self.filter_bar())
            .child(rows)
    }

    fn nav_groups(&self, mut rows: El) -> El {
        let c = self.data.colors;
        for (i, (heading, pages)) in Page::GROUPS.into_iter().enumerate() {
            if i > 0 {
                rows = rows.child(el().h(12.));
            }
            if !heading.is_empty() {
                rows = rows.child(
                    row()
                        .h(26.)
                        .center_y()
                        .px(9.)
                        .child(text(heading).font(CAPTION).color(c.muted)),
                );
            }
            for page in pages {
                rows = rows.child(self.nav_item(*page)).child(el().h(1.));
            }
        }
        rows
    }

    fn nav_item(&self, page: Page) -> El {
        let c = self.data.colors;
        let (label, symbol) = page.info();
        let active = page == self.section;
        let tone = if active { c.text } else { c.muted };
        let mut tab = button(page.key(), label, c, Action::Section(page))
            .h(32.)
            .gap(9.);
        if active {
            tab = tab.fill(c.text.alpha(0.09));
        }
        tab.child(symbol.draw(16., tone))
            .child(text(label).font(LABEL).color(tone).shrink().truncate())
    }

    fn nav_results(&self, mut rows: El, query: &str) -> El {
        let c = self.data.colors;
        let found = search(query);
        if found.is_empty() {
            return rows.child(
                row()
                    .px(9.)
                    .py(8.)
                    .child(text("No settings found").font(LABEL).color(c.muted)),
            );
        }
        for (i, (page, title)) in found.into_iter().enumerate().take(40) {
            let (label, symbol) = page.info();
            rows = rows.child(
                button(format!("found-{i}"), title, c, Action::Section(page))
                    .h(44.)
                    .gap(9.)
                    .child(symbol.draw(16., c.muted))
                    .child(
                        col()
                            .shrink()
                            .min_w(0.)
                            .gap(1.)
                            .child(text(title).font(LABEL).color(c.text).truncate())
                            .child(text(label).font(CAPTION).color(c.muted).truncate()),
                    ),
            );
        }
        rows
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
            .placeholder("Search", c.muted)
            .single_line()
            .color(c.text)
            .min_w(0.)
            .grow(1.)
            .shrink()
            .on_edit(|s: &mut Self| &mut s.settings_filter)
            .on_input_key(|s: &mut Self, ev, _| {
                if ev.key != Key::Enter {
                    return false;
                }
                let query = s.settings_filter.text.trim().to_lowercase();
                if let Some((page, _)) = search(&query).first() {
                    s.set_section(*page);
                }
                true
            });
        let mut bar = row()
            .gap(7.)
            .center_y()
            .px(9.)
            .h(32.)
            .radius(c.soft(8.))
            .fill(c.text.alpha(0.05))
            .border(
                1.,
                if self.settings_filter.focused {
                    c.signal
                } else {
                    c.line.alpha(0.55)
                },
            )
            .child(Icon::Search.draw(14., c.muted))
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
                .w(20.)
                .h(20.),
            );
        }
        bar
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_search_finds_settings_by_title_page_and_meaning() {
        assert_eq!(
            search("contrast").first().copied(),
            Some((Page::Appearance, "Contrast"))
        );
        assert!(
            search("pair")
                .iter()
                .any(|(page, _)| *page == Page::Devices)
        );
        assert_eq!(search("zzz"), []);
        for (page, _, _) in INDEX {
            assert!(Page::GROUPS.iter().any(|(_, pages)| pages.contains(&page)));
        }
    }
}
