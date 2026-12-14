use crate::{
    Action, Job, Pane, Studio,
    controls::{CAPTION, Icon, LABEL, TITLE, button},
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
        if live.total > 0 {
            header = header.child(self.show_tools(
                (id, None),
                tool_count(live.total, live.issues),
                job.expanded,
                live.issues > 0,
            ));
        }
        header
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
        if job.expanded && live.total > 0 {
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
            block = block.child(self.call_row(format!("active-tool-{id}"), tool));
        }
        if let Some(note) = &live.recent {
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
        let icon = if open { Icon::Down } else { Icon::Chevron };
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
        .px(5.)
        .gap(4.)
        .min_w(0.)
        .shrink()
        .child(icon.draw(13., tone))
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
        if total == 0 && duration < 2 {
            return line;
        }
        let label = if duration == 0 {
            "Less than a second".into()
        } else {
            format!("Worked for {}", time(duration))
        };
        let details = self.work.expanded.get(&m.id);
        let mut head = row()
            .key(format!("work-{}", m.id))
            .center_y()
            .w_full()
            .gap(5.);
        if total != 0 {
            head = head.child(self.show_tools(
                (id, Some(m.id)),
                tool_count(total, work.issues),
                details.is_some(),
                work.issues > 0,
            ));
        }
        head = head.child(
            text(label)
                .font(CAPTION)
                .color(c.muted)
                .min_w(0.)
                .shrink()
                .truncate(),
        );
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
