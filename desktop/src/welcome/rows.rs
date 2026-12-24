//! The rows of the first page. Each says how much there is, opens to show
//! what, and has a switch for all of it.
use super::{
    Input, Part, act,
    pick::{self, Item},
};
use crate::{
    Studio,
    controls::{CAPTION, Icon, LABEL, TITLE, button, spinning, turning},
    settings::switch,
};
use omarchycode::{
    setup::{Found, Step, Toolbox},
    tools::Tool,
};
use rune::{El, col, el, row, text};

/// Names one open group lists.
const SHOWN: usize = 400;

pub fn counted(n: usize, one: &str) -> String {
    let end = if n == 1 { "" } else { "s" };
    format!("{n} {one}{end}")
}

impl Part {
    const ALL: [Self; 4] = [Self::Threads, Self::Accounts, Self::Servers, Self::Skills];

    fn key(self) -> &'static str {
        match self {
            Self::Threads => "threads",
            Self::Accounts => "accounts",
            Self::Servers => "servers",
            Self::Skills => "skills",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Threads => "Threads",
            Self::Accounts => "Accounts",
            Self::Servers => "MCP servers",
            Self::Skills => "Skills",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Self::Threads => Icon::Chat,
            Self::Accounts => Icon::People,
            Self::Servers => Icon::Server,
            Self::Skills => Icon::Skill,
        }
    }
}

/// One line below a row that is open.
struct Entry<'a> {
    key: String,
    mark: El,
    name: &'a str,
    detail: String,
    item: Item,
}

impl Studio {
    pub(super) fn welcome_rows(&self, found: &Found) -> El {
        let c = self.data.colors;
        let mut list = col()
            .key("welcome-rows")
            .w_full()
            .radius(c.soft(14.))
            .fill(c.rail)
            .border(1., c.line);
        let mut first = true;
        for part in Part::ALL {
            if self.no_part(part) {
                continue;
            }
            if !first {
                list = list.child(el().w_full().h(1.).fill(c.line));
            }
            first = false;
            list = list.child(self.part_row(part));
            if self.welcome.part == Some(part) {
                list = list.child(self.part_body(part, found));
            }
        }
        list
    }

    /// A kind of thing nobody has is not on the page.
    fn no_part(&self, part: Part) -> bool {
        let ui = &self.welcome;
        match part {
            Part::Servers | Part::Skills => {
                ui.tools.is_some() && self.boxes(part).next().is_none() && !ui.has_items(part)
            }
            _ => !ui.has_items(part),
        }
    }

    /// The agents that have something of this kind.
    fn boxes(&self, part: Part) -> impl Iterator<Item = &Toolbox> {
        let all = self.welcome.tools.iter().flatten();
        all.filter(move |b| !pick::names(part, b).is_empty())
    }

    fn part_row(&self, part: Part) -> El {
        let c = self.data.colors;
        let ui = &self.welcome;
        let open = ui.part == Some(part);
        let words = col()
            .gap(2.)
            .grow(1.)
            .min_w(0.)
            .shrink()
            .child(text(part.title()).font(TITLE).color(c.text).truncate())
            .child(
                text(self.part_words(part))
                    .font(CAPTION)
                    .color(c.muted)
                    .truncate(),
            );
        let key = format!("welcome-{}", part.key());
        let row = row().w_full().center_y().pr(14.).child(
            button(key, part.title(), c, act(Input::Part(part)))
                .expanded(open)
                .disabled(ui.step.is_some())
                .h(56.)
                .px(14.)
                .gap(12.)
                .grow(1.)
                .min_w(0.)
                .shrink()
                .radius(c.soft(14.))
                .child(turning(open, 14., c.text))
                .child(part.icon().draw(18., c.text))
                .child(words)
                .children((part == Part::Accounts).then(|| self.account_logos())),
        );
        row.children(self.part_state(part))
    }

    /// How far it is, or a switch for all of it.
    fn part_state(&self, part: Part) -> Option<El> {
        let c = self.data.colors;
        let ui = &self.welcome;
        if let Some(now) = ui.step {
            let (from, to) = match part {
                Part::Accounts => (Step::Accounts, Step::Accounts),
                Part::Servers | Part::Skills => (Step::Tools, Step::Tools),
                Part::Threads => (Step::Threads, Step::Chats),
            };
            return ui.any(part, None).then(|| {
                if now > to {
                    Icon::Check.draw(16., c.signal)
                } else if now >= from {
                    spinning(16., c.text)
                } else {
                    el()
                }
            });
        }
        if part == Part::Accounts {
            return None;
        }
        if ui.tools.is_none() && matches!(part, Part::Servers | Part::Skills) {
            return Some(spinning(16., c.muted));
        }
        let key = format!("welcome-{}-all", part.key());
        let all = Input::All(part, None);
        ui.has_items(part)
            .then(|| self.toggle(key, part.title(), ui.any(part, None), all))
    }

    /// "49 of 52", and only the number when all of it comes.
    fn part_words(&self, part: Part) -> String {
        let ui = &self.welcome;
        if part == Part::Threads {
            let (all, on) = self.thread_counts();
            return match ui.step {
                Some(Step::Threads) if ui.seen > 0 => format!("{} of {on}", ui.seen),
                _ => share(on, all),
            };
        }
        if part == Part::Accounts {
            let items = ui.items(part, None);
            return share(items.iter().filter(|i| ui.on(i)).count(), items.len());
        }
        if ui.tools.is_none() {
            return "Looking…".into();
        }
        let items = ui.items(part, None);
        let fixed: usize = self
            .boxes(part)
            .filter(|b| !b.optional)
            .map(|b| pick::names(part, b).len())
            .sum();
        let on = items.iter().filter(|i| ui.on(i)).count();
        share(on.saturating_add(fixed), items.len().saturating_add(fixed))
    }

    /// Every thread there is, and those that come over.
    fn thread_counts(&self) -> (usize, usize) {
        let ui = &self.welcome;
        let found = ui.found.iter();
        let agents = found.clone().filter_map(|f| f.t3.as_ref());
        let all: Vec<(usize, bool)> = agents
            .flat_map(|t3| &t3.agents)
            .map(|a| (a.threads, ui.on(&Item::Agent(a.name.clone()))))
            .chain(
                found
                    .flat_map(|f| &f.chats)
                    .map(|(source, n)| (*n, ui.on(&Item::Chats(*source)))),
            )
            .collect();
        let sum = |only: bool| {
            let counted = all.iter().filter(|(_, on)| *on || !only);
            counted.map(|(n, _)| n).sum()
        };
        (sum(false), sum(true))
    }

    /// One mark for each kind of account that comes along.
    fn account_logos(&self) -> El {
        let ui = &self.welcome;
        let accounts = ui.found.iter().flat_map(|f| &f.accounts);
        let names: Vec<String> = accounts
            .filter(|a| ui.on(&Item::Account(a.id.clone())))
            .map(|a| a.command.clone())
            .collect();
        self.stack(&names, 22.)
    }

    fn toggle(&self, key: String, name: &str, on: bool, input: Input) -> El {
        let c = self.data.colors;
        button(key, format!("Bring {name}"), c, act(input))
            .checked(on)
            .px(4.)
            .h(32.)
            .shrink_by(0.)
            .child(switch(c, on))
    }

    fn part_body(&self, part: Part, found: &Found) -> El {
        let body = col().w_full().pb(8.);
        match part {
            Part::Threads => body.children(self.thread_entries(found)),
            Part::Accounts => {
                let entries = found.accounts.iter().map(|a| Entry {
                    key: a.id.clone(),
                    mark: self.provider_mark(&a.command, 16.),
                    name: &a.name,
                    detail: if a.t3 { "T3 Code" } else { "This computer" }.into(),
                    item: Item::Account(a.id.clone()),
                });
                body.children(entries.map(|e| self.entry(e, 36.)))
            }
            Part::Servers | Part::Skills => self.tool_groups(body, part, found),
        }
    }

    fn thread_entries(&self, found: &Found) -> Vec<El> {
        let t3 = found.t3.iter().flat_map(|t3| &t3.agents).map(|a| Entry {
            key: format!("t3-{}", a.name),
            mark: self.provider_mark(a.command.as_ref().unwrap_or(&a.name), 16.),
            name: &a.name,
            detail: a.threads.to_string(),
            item: Item::Agent(a.name.clone()),
        });
        let t3: Vec<_> = t3.map(|e| self.entry(e, 36.)).collect();
        let own = found.chats.iter().map(|(source, n)| Entry {
            key: format!("own-{}", source.label()),
            mark: self.provider_mark(command(*source), 16.),
            name: source.label(),
            detail: n.to_string(),
            item: Item::Chats(*source),
        });
        let own: Vec<_> = own.map(|e| self.entry(e, 36.)).collect();
        let mut rows = Vec::new();
        for (name, entries) in [("From T3 Code", t3), ("From the terminal", own)] {
            if !entries.is_empty() {
                rows.push(self.group_name(name));
                rows.extend(entries);
            }
        }
        rows
    }

    fn group_name(&self, name: &'static str) -> El {
        row()
            .h(26.)
            .pl(40.)
            .center_y()
            .child(text(name).font(CAPTION).color(self.data.colors.muted))
    }

    fn entry(&self, entry: Entry<'_>, height: f32) -> El {
        let c = self.data.colors;
        let on = self.welcome.on(&entry.item);
        let key = format!("welcome-one-{}", entry.key);
        let input = Input::One(entry.item);
        row()
            .w_full()
            .h(height)
            .pl(40.)
            .pr(14.)
            .gap(10.)
            .center_y()
            .child(entry.mark)
            .child(
                text(entry.name.to_owned())
                    .font(LABEL)
                    .color(if on { c.text } else { c.muted })
                    .truncate()
                    .min_w(0.)
                    .shrink(),
            )
            .child(text(entry.detail).font(CAPTION).color(c.muted))
            .child(el().grow(1.))
            .child(self.toggle(key, entry.name, on, input))
    }

    /// One group per agent, which opens to its own list.
    fn tool_groups(&self, mut body: El, part: Part, found: &Found) -> El {
        let t3 = found.t3.as_ref().map(|t3| t3.servers.as_slice());
        if let Some(names) = t3.filter(|n| part == Part::Servers && !n.is_empty()) {
            let mark = self.provider_mark("T3 Code", 16.);
            body =
                body.child(self.group_row(part, (pick::T3, "T3 Code"), mark, (names.len(), true)));
            if self.welcome.group.as_deref() == Some(pick::T3) {
                body = body.children(
                    names
                        .iter()
                        .take(SHOWN)
                        .map(|name| self.tool_entry(pick::T3, name, Item::Server(name.clone()))),
                );
            }
        }
        for tools in self.boxes(part) {
            let names = pick::names(part, tools);
            let mark = self.provider_mark(&tools.agent, 16.);
            let who = (tools.agent.as_str(), tools.name.as_str());
            body = body.child(self.group_row(part, who, mark, (names.len(), tools.optional)));
            if self.welcome.group.as_ref() == Some(&tools.agent) && tools.optional {
                body = body.children(names.iter().take(SHOWN).map(|name| {
                    let item = Item::Tool(Tool {
                        agent: tools.agent.clone(),
                        kind: pick::kind(part),
                        name: name.clone(),
                    });
                    self.tool_entry(&tools.agent, name, item)
                }));
            }
        }
        body
    }

    fn tool_entry(&self, group: &str, name: &str, item: Item) -> El {
        let entry = Entry {
            key: format!("{group}-{name}"),
            mark: el().w(16.),
            name,
            detail: String::new(),
            item,
        };
        self.entry(entry, 32.).pl(66.)
    }

    fn group_row(
        &self,
        part: Part,
        (key, name): (&str, &str),
        mark: El,
        (count, optional): (usize, bool),
    ) -> El {
        let c = self.data.colors;
        let ui = &self.welcome;
        let open = ui.group.as_deref() == Some(key);
        let id = format!("welcome-{}-{key}", part.key());
        let label = |line: El| {
            line.h(38.)
                .gap(10.)
                .grow(1.)
                .min_w(0.)
                .shrink()
                .center_y()
                .child(mark)
                .child(text(name.to_owned()).font(LABEL).color(c.text).truncate())
                .child(text(count.to_string()).font(CAPTION).color(c.muted))
        };
        let line = row()
            .w_full()
            .pl(28.)
            .pr(if optional { 14. } else { 18. })
            .center_y();
        if !optional {
            let always = text("Always on").font(CAPTION).color(c.muted);
            return line.child(label(row().px(36.))).child(always);
        }
        let mark = turning(open, 13., c.text);
        let open = button(id.clone(), name, c, act(Input::Group(key.into())))
            .expanded(open)
            .px(12.)
            .child(mark);
        let on = ui.any(part, Some(key));
        let all = Input::All(part, Some(key.into()));
        line.child(label(open))
            .child(self.toggle(format!("{id}-all"), name, on, all))
    }
}

impl super::State {
    fn has_items(&self, part: Part) -> bool {
        !self.items(part, None).is_empty()
    }
}

fn share(on: usize, all: usize) -> String {
    if on == all {
        all.to_string()
    } else {
        format!("{on} of {all}")
    }
}

fn command(source: omarchycode::Source) -> &'static str {
    use omarchycode::Source;
    match source {
        Source::T3 => "T3 Code",
        Source::Codex => "codex",
        Source::Claude => "claude",
        Source::OpenCode => "opencode",
    }
}
