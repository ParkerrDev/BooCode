//! First-request context under each reply, and the choice between a harness's own
//! launch and P3 Code's lean launch.
use crate::{
    Action, Studio,
    controls::{LABEL, TITLE, button},
    layout::Pane,
};
use omarchycode::{FirstRequest, Message};
use rune::{El, TextStyle, col, row, text};

const NAMES: [(&str, &str); 2] = [("codex", "Codex"), ("claude", "Claude Code")];
const SMALL: TextStyle = TextStyle::new(12., 450.);
const DEFAULT: &str = "Harness default";
const LEAN: &str = "P3 Code lean";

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

fn mode(lean: bool) -> &'static str {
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
                .radius(8.)
                .child(text(format!("Use {next}")).font(SMALL).color(c.text)),
            );
        }
        head
    }

    /// Providers settings: each slimmable harness with its two launches.
    pub fn harness_settings(&self, mut list: El) -> El {
        let c = self.data.colors;
        for (command, title) in NAMES {
            let lean = self.data.harness.get(command).copied().unwrap_or(false);
            let mut bar = row().padding(3.).gap(2.).fill(c.background).radius(9.);
            for (option, label) in [(false, DEFAULT), (true, LEAN)] {
                let active = option == lean;
                let mut item = button(
                    format!(
                        "harness-{command}-{}",
                        if option { "lean" } else { "default" }
                    ),
                    format!("{title}, {label}"),
                    c,
                    Action::Harness(command.into(), option),
                )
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
            let about = if lean {
                "Keeps your instructions and built-in tools. Leaves out MCP servers, plugins, apps and skills."
            } else {
                "Runs exactly as installed, with every MCP server, plugin and skill it loads."
            };
            list = list.child(
                row()
                    .key(format!("harness-{command}"))
                    .px(15.)
                    .py(12.)
                    .gap(14.)
                    .radius(12.)
                    .fill(c.rail)
                    .center_y()
                    .child(
                        col()
                            .min_w(0.)
                            .shrink()
                            .grow(1.)
                            .gap(5.)
                            .child(
                                text(format!("{title} launch"))
                                    .font(TITLE)
                                    .color(c.text)
                                    .wrap(),
                            )
                            .child(text(about).font(LABEL).color(c.muted).wrap()),
                    )
                    .child(bar),
            );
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
