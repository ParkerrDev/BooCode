//! First-request context under each reply, and the choice between a harness's own
//! launch and P3 Code's lean launch.
use crate::{
    Action, Studio,
    controls::{LABEL, TITLE, button},
    layout::Pane,
};
use omarchycode::{FirstRequest, Message, Reach};
use rune::{El, TextStyle, col, row, text};

const NAMES: [(&str, &str); 2] = [("codex", "Codex"), ("claude", "Claude Code")];
const SMALL: TextStyle = TextStyle::new(12., 450.);
const DEFAULT: &str = "Harness default";
const LEAN: &str = "BooCode lean";

/// "812", "18.4k" or "1.2M" tokens.
pub fn tokens(n: u64) -> String {
    let tenths = |div: u64| {
        let whole = n.checked_div(div).unwrap_or_default();
        let part = n
            .checked_rem(div)
            .and_then(|r| r.checked_mul(10))
            .and_then(|r| r.checked_div(div))
            .unwrap_or_default();
        if whole >= 100 || part == 0 {
            format!("{whole}")
        } else {
            format!("{whole}.{part}")
        }
    };
    match n {
        0..1_000 => n.to_string(),
        1_000..1_000_000 => format!("{}k", tenths(1_000)),
        _ => format!("{}M", tenths(1_000_000)),
    }
}

pub fn mode(lean: bool) -> &'static str {
    if lean { LEAN } else { DEFAULT }
}

impl Studio {
    /// The harness command a thread runs, when P3 Code can slim its launch.
    fn harness_of(&self, thread: i64) -> Option<&'static str> {
        let name = &self
            .data
            .overview
            .threads
            .iter()
            .find(|t| t.id == thread)?
            .provider;
        let command = &self.data.profiles.iter().find(|p| &p.name == name)?.command;
        NAMES.iter().map(|(c, _)| *c).find(|c| c == command)
    }

    fn first_request(&self, pane: &Pane, message: &Message) -> Option<(i64, FirstRequest)> {
        let thread = pane.target.thread?;
        let first = *self.data.histories.get(&thread)?.firsts.get(&message.id)?;
        Some((thread, first))
    }

    /// "18.4k tokens · Harness default", then a switch to the other launch.
    pub fn context_caption(&self, head: El, pane: &Pane, message: &Message) -> El {
        let c = self.data.colors;
        let Some((thread, first)) = self.first_request(pane, message) else {
            return head;
        };
        let summary = format!("{} tokens · {}", tokens(first.tokens), mode(first.lean));
        let mut head = head.child(
            row()
                .key(format!("first-request-{}", message.id))
                .px(6.)
                .h(24.)
                .center_y()
                .help("Context the first model request carried, as the provider reported it")
                .label(format!("First request: {summary}"))
                .child(text(summary).font(SMALL).color(c.muted)),
        );
        if let Some(command) = self.harness_of(thread) {
            let now = self.data.harness.get(command).copied().unwrap_or(false);
            let next = if now { DEFAULT } else { LEAN };
            head = head.child(
                button(
                    format!("harness-switch-{}", message.id),
                    format!("Use {next} for the next reply"),
                    c,
                    Action::Harness(command.into(), !now),
                )
                .h(24.)
                .px(8.)
                .radius(c.soft(8.))
                .child(text(format!("Use {next}")).font(SMALL).color(c.text)),
            );
        }
        head
    }

    /// The two launches side by side, the one in use filled.
    fn harness_choice(&self, command: &str, title: &str, lean: bool) -> El {
        let choice = |option: bool, name: &str, label| {
            let action = Action::Harness(command.into(), option);
            (
                format!("harness-{command}-{name}"),
                label,
                option == lean,
                action,
            )
        };
        self.ways(
            title,
            [
                choice(false, "default", DEFAULT),
                choice(true, "lean", LEAN),
            ],
        )
    }

    /// Agents act on their own, or keep to the project's files.
    fn reach_choice(&self) -> El {
        let now = self.data.reach;
        let choice = |option: Reach, key: &str, label| {
            (key.to_owned(), label, option == now, Action::Reach(option))
        };
        self.ways(
            "Agent access",
            [
                choice(Reach::Project, "reach-project", "Project only"),
                choice(Reach::Computer, "reach-full", "Full access"),
                choice(Reach::Sudo, "reach-sudo", "Sudo access"),
            ],
        )
    }

    /// A few choices side by side, the one in use filled.
    pub fn ways(
        &self,
        title: &str,
        ways: impl IntoIterator<Item = (String, &'static str, bool, Action)>,
    ) -> El {
        let c = self.data.colors;
        let mut bar = row()
            .padding(3.)
            .gap(2.)
            .fill(c.background)
            .radius(c.soft(9.));
        for (key, label, active, action) in ways {
            let mut item = button(key, format!("{title}, {label}"), c, action)
                .h(30.)
                .px(10.);
            if active {
                item = item.fill(c.text.alpha(0.14)).border(1., c.line);
            }
            bar = bar.child(
                item.child(
                    text(label)
                        .color(if active { c.text } else { c.muted })
                        .font(if active { TITLE } else { LABEL }),
                ),
            );
        }
        bar
    }

    fn launch_row(&self, key: &str, title: &str, about: &'static str, bar: El) -> El {
        let c = self.data.colors;
        row()
            .key(key.to_owned())
            .px(15.)
            .py(12.)
            .gap(14.)
            .radius(c.soft(12.))
            .fill(c.rail)
            .center_y()
            .child(
                col()
                    .min_w(0.)
                    .shrink()
                    .grow(1.)
                    .gap(5.)
                    .child(text(title.to_owned()).font(TITLE).color(c.text).wrap())
                    .child(text(about).font(LABEL).color(c.muted).wrap()),
            )
            .child(bar)
    }

    /// Providers settings: how far agents may go, then each slimmable harness with its two launches.
    pub fn harness_settings(&self, mut list: El) -> El {
        let about = match self.data.reach {
            Reach::Computer => {
                "New threads run commands, edit files and use MCP servers without stopping to ask. They ask before each sudo command."
            }
            Reach::Project => {
                "New threads edit the project's files. MCP servers and commands that need a question are refused."
            }
            Reach::Sudo => "New threads run any command, sudo too, without stopping to ask.",
        };
        list = list.child(self.launch_row("reach", "Agent access", about, self.reach_choice()));
        let about = if self.data.password {
            "Saved in your login keyring. BooCode types it for agents, who never see it."
        } else {
            "Asked for once, the first time an agent needs it. You can save it now."
        };
        list = list.child(self.launch_row(
            "sudo-password-row",
            "Sudo password",
            about,
            self.sudo_setting(),
        ));
        list = list.child(self.launch_row(
            "control",
            "Agents manage BooCode",
            crate::control::ABOUT,
            self.control_choice(),
        ));
        for (command, title) in NAMES {
            let lean = self.data.harness.get(command).copied().unwrap_or(false);
            let bar = self.harness_choice(command, title, lean);
            let about = if lean {
                "Keeps your instructions and built-in tools. Leaves out MCP servers, plugins, apps and skills."
            } else {
                "Runs exactly as installed, with every MCP server, plugin and skill it loads."
            };
            let title = format!("{title} launch");
            list = list.child(self.launch_row(&format!("harness-{command}"), &title, about, bar));
        }
        list
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn token_counts_read_like_t3() {
        assert_eq!(super::tokens(812), "812");
        assert_eq!(super::tokens(18_432), "18.4k");
        assert_eq!(super::tokens(120_000), "120k");
        assert_eq!(super::tokens(1_250_000), "1.2M");
    }
}
