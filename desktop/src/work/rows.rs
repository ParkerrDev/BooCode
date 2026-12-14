use crate::{
    Studio,
    controls::{CAPTION, Icon, LABEL},
};
use omarchycode::{Tool, ToolState};
use rune::{El, ScrollSpec, col, row, text};

fn symbol(name: &str) -> Icon {
    match name {
        "Read" | "read" | "View image" => Icon::Prompt,
        "List files" | "ls" | "Glob" | "glob" => Icon::Folder,
        "Search" | "Web search" | "WebSearch" | "WebFetch" | "Grep" | "grep" | "search"
        | "websearch" | "webfetch" => Icon::Search,
        "Create file" | "Edit file" | "Delete file" | "File changes" | "Edit" | "Write"
        | "edit" | "write" | "apply_patch" => Icon::Edit,
        "Subagent" | "subagent" | "Agent" | "Task" | "task" => Icon::People,
        "Shell" | "shell" | "sh" | "Bash" | "bash" => Icon::Terminal,
        _ => Icon::Sliders,
    }
}

fn duration(ms: u32) -> String {
    match ms {
        0 => "<1 ms".to_owned(),
        1..1000 => format!("{ms} ms"),
        1000..60000 => format!("{}.{:01}s", ms / 1000, ms % 1000 / 100),
        _ => super::view::time(u64::from(ms) / 1000),
    }
}

impl Studio {
    pub(super) fn call_row(&self, key: String, tool: &Tool) -> El {
        let c = self.data.colors;
        let (icon, tone, state) = match tool.state {
            ToolState::Running => (Icon::Refresh, c.signal, "Running"),
            ToolState::Completed => (Icon::Check, c.muted, "Completed"),
            ToolState::Failed => (Icon::X, c.error, "Failed"),
            ToolState::Declined => (Icon::X, c.error, "Declined"),
            ToolState::Interrupted => (Icon::Stop, c.error, "Interrupted"),
        };
        let detail = if tool.detail.is_empty() {
            tool.name.clone()
        } else {
            format!("{}  {}", tool.name, tool.detail)
        };
        let elapsed = tool.elapsed_ms.map(duration);
        let accessible = format!(
            "{detail}, {state} {}",
            elapsed.as_deref().unwrap_or_default()
        );
        let mut line = row()
            .key(key)
            .label(accessible.clone())
            .help(accessible)
            .w_full()
            .center_y()
            .gap(8.)
            .h(28.)
            .child(symbol(&tool.name).draw(15., c.muted))
            .child(
                text(detail)
                    .font(LABEL)
                    .color(c.text)
                    .grow(1.)
                    .min_w(0.)
                    .shrink()
                    .truncate(),
            );
        if let Some(elapsed) = elapsed {
            line = line.child(text(elapsed).font(CAPTION).color(c.muted));
        }
        line.child(text(state).font(CAPTION).color(tone))
            .child(icon.draw(14., tone))
    }

    pub(super) fn tool_rows<'a>(
        &self,
        key: &str,
        total: usize,
        tools: impl Iterator<Item = &'a Tool>,
    ) -> El {
        let c = self.data.colors;
        let mut list = col()
            .key(key.to_owned())
            .w_full()
            .min_w(0.)
            .gap(2.)
            .max_h(224.)
            .scroll(ScrollSpec::default())
            .px(10.)
            .py(6.)
            .fill(c.rail)
            .radius(10.)
            .border(1., c.line);
        if total > 64 {
            list = list.child(text("Latest 64 calls").font(CAPTION).color(c.muted));
        }
        for (i, tool) in tools.take(64).enumerate() {
            let index = tool
                .number
                .checked_sub(1)
                .map_or(i, |n| usize::try_from(n).unwrap_or(i));
            list = list.child(self.call_row(format!("{key}-{index}"), tool));
        }
        list
    }
}
