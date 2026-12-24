//! Rows of the conversation's work log: one quiet line per tool call, runs of
//! the same kind folded into one, and what was asked and answered below it.
use super::words::{Sort, many};
use crate::{
    Action, Studio,
    controls::{CAPTION, CODE, Icon, LABEL, button, turning},
    threads::Tone,
};
use omarchycode::{Tool, ToolState};
use rune::{El, ScrollSpec, col, el, row, text};

/// Calls of one kind in a row before they share a line.
const RUN: usize = 3;
const LINES: usize = 200;

fn duration(ms: u32) -> String {
    match ms {
        0 => "<1 ms".to_owned(),
        1..1000 => format!("{ms} ms"),
        1000..60000 => format!("{}.{:01}s", ms / 1000, ms % 1000 / 100),
        _ => super::view::time(u64::from(ms) / 1000),
    }
}

/// How far a call went, when it did not simply finish.
fn trouble(tool: &Tool) -> Option<String> {
    let exit = tool
        .detail
        .rsplit(" · ")
        .next()
        .and_then(|last| last.strip_prefix("Exit "))
        .filter(|code| *code != "0");
    match (tool.state, exit) {
        (ToolState::Failed, Some(code)) => Some(format!("exit {code}")),
        (ToolState::Failed, None) => Some("failed".into()),
        (ToolState::Declined, _) => Some("declined".into()),
        (ToolState::Interrupted, _) => Some("interrupted".into()),
        _ => None,
    }
}

fn state(tool: &Tool) -> &'static str {
    match tool.state {
        ToolState::Running => "Running",
        ToolState::Completed => "Completed",
        ToolState::Failed => "Failed",
        ToolState::Declined => "Declined",
        ToolState::Interrupted => "Interrupted",
    }
}

impl Studio {
    /// A 24 px line with an icon. With `fold`, it opens and closes on click.
    pub(crate) fn log_row(
        &self,
        key: String,
        (icon, label): (Icon, &str),
        fold: bool,
        words: El,
    ) -> El {
        let c = self.data.colors;
        let base = if fold {
            let open = self.work.folds.contains(&key);
            button(key.clone(), label.to_owned(), c, Action::WorkRow(key))
                .expanded(open)
                .hover(c.text.alpha(0.))
                .child(icon.draw(15., c.muted))
                .child(words)
                .child(turning(open, 12., c.muted))
        } else {
            row()
                .key(key)
                .label(label.to_owned())
                .center_y()
                .child(icon.draw(15., c.muted))
                .child(words)
        };
        base.help(label.to_owned()).min_w(0.).h(24.).px(0.).gap(8.)
    }

    pub(super) fn call_row(&self, key: &str, tool: &Tool) -> El {
        let c = self.data.colors;
        let sort = Sort::of(&tool.name);
        let (verb, object) = sort.words(tool);
        let elapsed = tool.elapsed_ms.map(duration);
        let trouble = trouble(tool);
        let accessible = format!(
            "{verb} {object}, {} {}",
            state(tool),
            elapsed.as_deref().unwrap_or_default()
        );
        let mut words = row()
            .center_y()
            .gap(6.)
            .min_w(0.)
            .shrink()
            .child(text(verb).font(LABEL).color(c.muted));
        if !object.is_empty() {
            let line = text(object).font(LABEL).color(c.text);
            words = words.child(line.min_w(0.).shrink().truncate());
        }
        if let Some((added, removed)) = tool.body.lines {
            words = words.child(self.line_counts(added, removed));
        }
        if let Some(trouble) = trouble {
            words = words.child(text(trouble).font(CAPTION).color(c.error));
        }
        if tool.state == ToolState::Running {
            words = words.child(el().w(5.).h(5.).radius(3.).fill(c.signal));
        }
        if let Some(elapsed) = elapsed {
            words = words.child(text(elapsed).font(CAPTION).color(c.muted));
        }
        let body = &tool.body;
        let more = !body.output.is_empty() || body.input.len() > 80 || body.input.contains('\n');
        let icon = (sort.icon(), accessible.as_str());
        let head = row().child(self.log_row(key.to_owned(), icon, more, words));
        if !more || !self.work.folds.contains(key) {
            return head;
        }
        col()
            .w_full()
            .min_w(0.)
            .gap(4.)
            .child(head)
            .child(self.call_body(key, sort, tool))
    }

    pub(super) fn line_counts(&self, added: u32, removed: u32) -> El {
        let c = self.data.colors;
        row()
            .gap(4.)
            .child(
                text(format!("+{added}"))
                    .font(CAPTION)
                    .color(Tone::Success.ink(c)),
            )
            .child(text(format!("-{removed}")).font(CAPTION).color(c.error))
    }

    /// The command or arguments, then the output or the changed lines.
    fn call_body(&self, key: &str, sort: Sort, tool: &Tool) -> El {
        let c = self.data.colors;
        let body = &tool.body;
        let mut block = self.detail_box(key);
        if !body.input.is_empty() {
            let input = if sort == Sort::Run {
                format!("$ {}", body.input)
            } else {
                body.input.clone()
            };
            block = block.child(text(input).font(CODE).color(c.text).wrap_anywhere());
        }
        if body.lines.is_none() {
            let output = text(body.output.clone()).font(CODE).color(c.muted);
            return if body.output.is_empty() {
                block
            } else {
                block.child(output.wrap_anywhere())
            };
        }
        for line in body.output.lines().take(LINES) {
            let tone = match line.as_bytes().first() {
                Some(b'+') => Tone::Success.ink(c),
                Some(b'-') => c.error,
                _ => c.muted,
            };
            block = block.child(text(line.to_owned()).font(CODE).color(tone).wrap_anywhere());
        }
        if body.output.lines().nth(LINES).is_some() {
            let note = format!("Only the first {LINES} lines are shown");
            block = block.child(text(note).font(CAPTION).color(c.muted));
        }
        block
    }

    /// The bordered block below an opened line.
    pub(crate) fn detail_box(&self, key: &str) -> El {
        let c = self.data.colors;
        col()
            .key(format!("{key}-body"))
            .w_full()
            .min_w(0.)
            .max_h(320.)
            .scroll(ScrollSpec::default())
            .gap(2.)
            .px(12.)
            .py(8.)
            .fill(c.rail)
            .radius(c.round(8.))
            .border(1., c.line)
    }

    pub(super) fn tool_rows<'a>(
        &self,
        key: &str,
        total: usize,
        tools: impl Iterator<Item = &'a Tool>,
    ) -> El {
        let c = self.data.colors;
        let tools: Vec<&Tool> = tools.take(512).collect();
        let mut list = col().key(key.to_owned()).w_full().min_w(0.).gap(2.);
        if total > 64 {
            list = list.child(text("Latest 64 calls").font(CAPTION).color(c.muted));
        }
        let alike = |a: &&Tool, b: &&Tool| {
            let sort = Sort::of(&a.name);
            sort.groups()
                && sort == Sort::of(&b.name)
                && a.state == ToolState::Completed
                && b.state == ToolState::Completed
        };
        let mut first = 0_usize;
        for run in tools.chunk_by(alike) {
            let row_key = |(i, tool): (usize, &&Tool)| {
                let index = tool
                    .number
                    .checked_sub(1)
                    .and_then(|n| usize::try_from(n).ok());
                format!("{key}-{}", index.unwrap_or(first.saturating_add(i)))
            };
            let rows = run
                .iter()
                .enumerate()
                .map(|(i, tool)| self.call_row(&row_key((i, tool)), tool));
            if run.len() < RUN {
                list = list.children(rows);
            } else if let Some(lead) = run.first() {
                let group = format!("{}-group", row_key((0, lead)));
                let open = self.work.folds.contains(&group);
                list = list.child(self.run_row(group, run));
                if open {
                    list = list.child(col().w_full().min_w(0.).pl(20.).gap(2.).children(rows));
                }
            }
            first = first.saturating_add(run.len());
        }
        list
    }

    fn run_row(&self, key: String, run: &[&Tool]) -> El {
        let c = self.data.colors;
        let sort = run.first().map_or(Sort::Other, |t| Sort::of(&t.name));
        let label = many(sort, run.len());
        let words = row()
            .center_y()
            .gap(6.)
            .child(text(label.clone()).font(LABEL).color(c.muted));
        let sum = run.iter().filter_map(|t| t.body.lines).fold(
            None,
            |sum: Option<(u32, u32)>, (added, removed)| {
                let (a, r) = sum.unwrap_or_default();
                Some((a.saturating_add(added), r.saturating_add(removed)))
            },
        );
        let words = words.children(sum.map(|(a, r)| self.line_counts(a, r)));
        row().child(self.log_row(key, (sort.icon(), &label), true, words))
    }
}
