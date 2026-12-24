use crate::{
    Action, Job, Pane, Studio,
    controls::{CAPTION, LABEL, TITLE, button, turning},
    threads::clock,
};
use omarchycode::{Message, ToolState};
use rune::{El, col, el, row, text};

pub(super) fn time(seconds: u64) -> String {
    match seconds {
        0..60 => format!("{seconds}s"),
        60..3600 => format!("{}m {:02}s", seconds / 60, seconds % 60),
        _ => format!("{}h {:02}m", seconds / 3600, seconds / 60 % 60),
    }
}

fn tool_count(n: usize, issues: u32) -> String {
    let count: String = if n == 1 {
        "1 tool call".into()
    } else {
        format!("{n} tool calls")
    };
    match issues {
        0 => count,
        1 => format!("{count} · 1 issue"),
        _ => format!("{count} · {issues} issues"),
    }
}

fn working_status(job: &Job) -> String {
    if job.stopping() {
        "Stopping…".to_owned()
    } else if job.permission.is_some() {
        "Waiting for approval".to_owned()
    } else {
        format!("Working for {}", time(job.live.seconds))
    }
}

impl Studio {
    /// When a message was written here, revealed with its actions.
    pub fn written_at(&self, pane: &Pane, message: i64) -> Option<El> {
        let history = self.data.histories.get(&pane.target.thread?)?;
        let at = *history.times.get(&message)?;
        let stamp = clock::stamp(self.now(), at, self.data.sidebar.offset);
        let c = self.data.colors;
        Some(
            row()
                .key(format!("written-{message}"))
                .px(6.)
                .child(text(stamp).font(CAPTION).color(c.muted)),
        )
    }

    fn header(&self, id: i64, job: &Job, pane: &Pane) -> El {
        let c = self.data.colors;
        let live = &job.live;
        let status = working_status(job);
        let mut header = row()
            .key(format!("working-{id}"))
            .w_full()
            .center_y()
            .gap(7.)
            .child(self.provider_mark(&pane.provider, 17.))
            .child(
                text(pane.provider.clone())
                    .font(TITLE)
                    .color(c.text)
                    .shrink()
                    .min_w(0.)
                    .truncate(),
            )
            .child(el().w(5.).h(5.).radius(3.).fill(c.signal))
            .child(
                text(status)
                    .font(LABEL)
                    .color(c.muted)
                    .min_w(0.)
                    .shrink()
                    .truncate(),
            );
        if live.total > 0 && self.shows_calls(live.issues) {
            header = header.child(self.show_tools(
                (id, None),
                tool_count(live.total, live.issues),
                job.expanded,
                live.issues > 0,
            ));
        }
        header
    }

    /// The tool calls of a turn another process runs in this thread, newest last.
    pub fn outside_work(&self, id: i64, pane: &Pane) -> Option<El> {
        let outside = self.work.outside.as_ref().filter(|o| o.thread == id)?;
        let c = self.data.colors;
        let issues = outside.tools.iter().filter(|t| t.state.problem()).count();
        let issues = u32::try_from(issues).unwrap_or(u32::MAX);
        let header = row()
            .key(format!("outside-working-{id}"))
            .w_full()
            .center_y()
            .gap(7.)
            .child(self.provider_mark(&pane.provider, 17.))
            .child(
                text(pane.provider.clone())
                    .font(TITLE)
                    .color(c.text)
                    .shrink()
                    .min_w(0.)
                    .truncate(),
            )
            .child(el().w(5.).h(5.).radius(3.).fill(c.signal))
            .child(
                text(format!("Working · {}", tool_count(outside.total, issues)))
                    .font(LABEL)
                    .color(c.muted)
                    .min_w(0.)
                    .shrink()
                    .truncate(),
            );
        let mut block = col()
            .key(format!("outside-work-{id}"))
            .max_w(self.column_width())
            .w_full()
            .gap(6.)
            .child(header);
        let skip = outside.tools.len().saturating_sub(9);
        let shown = outside.tools.len().saturating_sub(skip);
        if shown > 0 && self.shows_calls(issues) {
            let key = format!("outside-tools-{id}");
            block = block.child(self.tool_rows(&key, shown, outside.tools.iter().skip(skip)));
        }
        Some(block)
    }

    pub fn working(&self, id: i64, job: &Job, pane: &Pane) -> El {
        let c = self.data.colors;
        let live = &job.live;
        let mut block = col()
            .key(format!("live-work-{id}"))
            .max_w(self.column_width())
            .w_full()
            .gap(6.)
            .child(self.header(id, job, pane));
        if !self.shows_calls(live.issues) {
            // Only the heading stays, so a hidden call is never mistaken for silence.
        } else if job.expanded && live.total > 0 {
            block = block.child(self.tool_rows(
                &format!("live-tools-{id}"),
                live.total,
                live.tools.iter(),
            ));
        } else if let Some(tool) = live
            .tools
            .iter()
            .rev()
            .find(|t| t.state == ToolState::Running)
        {
            block = block.child(self.call_row(&format!("active-tool-{id}"), tool));
        }
        if let Some(note) = live.recent.as_ref().filter(|_| !self.quiet()) {
            block = block.child(
                text(note.clone())
                    .key(format!("progress-{id}"))
                    .font(LABEL)
                    .color(c.muted)
                    .w_full()
                    .truncate()
                    .help(note.clone()),
            );
        }
        block
    }

    fn show_tools(
        &self,
        (thread, message): (i64, Option<i64>),
        title: String,
        open: bool,
        issue: bool,
    ) -> El {
        let key = message.map_or_else(
            || format!("working-tools-{thread}"),
            |m| format!("tools-{m}"),
        );
        let c = self.data.colors;
        let tone = if issue { c.error } else { c.muted };
        let state = if open { "Collapse" } else { "Expand" };
        button(
            key,
            format!("{state} {title}"),
            c,
            Action::Work(thread, message),
        )
        .help(if open {
            "Hide tool calls"
        } else {
            "Show tool calls"
        })
        .h(26.)
        .px(0.)
        .hover(c.text.alpha(0.))
        .gap(4.)
        .min_w(0.)
        .shrink()
        .child(turning(open, 13., tone))
        .child(
            text(title)
                .font(LABEL)
                .min_w(0.)
                .shrink()
                .truncate()
                .color(tone),
        )
    }

    pub fn saved_work(&self, line: El, thread: Option<i64>, m: &Message) -> El {
        let (Some(work), Some(id)) = (&m.work, thread) else {
            return line;
        };
        let c = self.data.colors;
        let total = usize::try_from(work.tools).unwrap_or(usize::MAX);
        let duration = u64::from(work.elapsed_ms) / 1000;
        let calls = total != 0 && self.shows_calls(work.issues);
        if self.quiet() || !calls && duration < 2 {
            return line;
        }
        let label = if duration == 0 {
            "Worked for under a second".into()
        } else {
            format!("Worked for {}", time(duration))
        };
        let details = self.work.expanded.get(&m.id).filter(|_| calls);
        let mut head = row()
            .key(format!("work-{}", m.id))
            .center_y()
            .w_full()
            .gap(6.);
        head = if calls {
            head.child(self.show_tools(
                (id, Some(m.id)),
                format!("{label} · {}", tool_count(total, 0)),
                details.is_some(),
                false,
            ))
        } else {
            head.child(text(label).font(LABEL).color(c.muted))
        };
        if work.issues > 0 {
            let plural = if work.issues == 1 { "" } else { "s" };
            let note = format!("{} issue{plural}", work.issues);
            head = head.child(text(note).font(CAPTION).color(c.error));
        }
        let edits = self
            .data
            .histories
            .get(&id)
            .and_then(|h| h.edits.get(&work.turn))
            .map(|e| self.line_counts(e.added, e.removed));
        head = head.children(edits);
        let line = line.child(head);
        let Some(details) = details else { return line };
        let body = match details {
            Some(Ok(items)) => self.tool_rows(&format!("calls-{}", m.id), total, items.iter()),
            Some(Err(error)) => text(error.clone()).font(LABEL).color(c.error).wrap(),
            None => text("Loading tool calls…").font(LABEL).color(c.muted),
        };
        line.child(body)
    }
}
