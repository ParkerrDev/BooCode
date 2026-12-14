//! T3 Code's context handoff row and model switch note, drawn in Rune.

use crate::{
    Studio,
    controls::{CAPTION, Icon, LABEL, TITLE},
    worker::History,
};
use omarchycode::{Endpoint, Message, PromptModel, Transfer, TransferState};
use rune::{Color, El, col, row, text};
use std::path::Path;

/// Claude and Antigravity labels take their logo's color, as in T3 Code.
fn brand(command: &str) -> Option<Color> {
    match command {
        "claude" | "anthropic" => Some(Color::srgb(0x00d9_7757)),
        "agy" | "antigravity" => Some(Color::srgb(0x005b_87bf)),
        _ => None,
    }
}

/// What the row tells about the context, P3 Code's addition to T3's row.
fn carried(t: &Transfer, to: &str) -> String {
    let amount = t.shared.map(|s| {
        let size = s.bytes.div_ceil(1024).max(1);
        let files = match s.files {
            0 => String::new(),
            1 => " and 1 file".into(),
            n => format!(" and {n} files"),
        };
        format!("{} recent messages ({size} KiB){files}", s.messages)
    });
    let amount = amount.as_deref().unwrap_or("recent messages");
    match t.state {
        TransferState::Pending => "Your next send shares up to 32 recent messages (96 KiB) and the files in your draft. The original thread stays as it was.".into(),
        TransferState::Running => format!("Sharing {amount} with {to}."),
        TransferState::Answered => format!("Shared {amount} with {to}."),
        TransferState::Failed => format!("The send that shared {amount} failed. Send again to retry the handoff."),
        TransferState::Stopped => format!("The send ended before {to} replied. Your next send shares the context again."),
    }
}

impl Studio {
    fn command_of(&self, provider: &str) -> &str {
        self.data
            .profiles
            .iter()
            .find(|p| p.name == provider)
            .and_then(|p| Path::new(&p.command).file_name()?.to_str())
            .unwrap_or(provider)
    }

    /// The trigger's model name, or the provider when the model is its default.
    fn endpoint_label(&self, end: &Endpoint) -> String {
        end.model.as_deref().map_or_else(
            || end.provider.clone(),
            |id| {
                let (base, _) = self.selection_parts(&end.provider, id, None);
                self.short_model(&end.provider, base)
            },
        )
    }

    fn handoff_endpoint(&self, key: String, end: &Endpoint, label: String) -> El {
        let c = self.data.colors;
        let tip = if label == end.provider {
            label.clone()
        } else {
            format!("{} · {label}", end.provider)
        };
        let ink = brand(self.command_of(&end.provider)).unwrap_or(c.text);
        row()
            .key(key)
            .focusable(true)
            .label(tip.clone())
            .help(tip)
            .focus_ring(1.5, -1., c.signal)
            .radius(4.)
            .center_y()
            .gap(6.)
            .min_w(0.)
            .shrink()
            .child(self.provider_mark(&end.provider, 14.))
            .child(text(label).font(TITLE).color(ink).truncate())
    }

    /// T3 Code's `HandoffRow`: a work log row with the swap icon in a 24 slot,
    /// "Context handoff" or "Context handoff pending", then the two models at
    /// 70% with an arrow between them. A failed handoff turns the icon and
    /// label red.
    pub fn handoff_row(&self, id: i64, t: &Transfer) -> El {
        let c = self.data.colors;
        let failed = t.state == TransferState::Failed;
        let tone = if failed { c.error } else { c.muted };
        let (mut from, mut to) = (self.endpoint_label(&t.from), self.endpoint_label(&t.to));
        if from == to {
            // Two accounts on the same model read apart by their names.
            from.clone_from(&t.from.provider);
            to.clone_from(&t.to.provider);
        }
        let detail = row()
            .center_y()
            .gap(6.)
            .min_w(0.)
            .shrink()
            .group_opacity(0.7, 0.7)
            .child(self.handoff_endpoint(format!("handoff-{id}-from"), &t.from, from))
            .child(Icon::Forward.draw(12., tone))
            .child(self.handoff_endpoint(format!("handoff-{id}-to"), &t.to, to.clone()));
        let label = if t.state == TransferState::Pending {
            "Context handoff pending"
        } else {
            "Context handoff"
        };
        let line = row()
            .w_full()
            .min_h(24.)
            .py(2.)
            .center_y()
            .gap(6.)
            .child(row().w(24.).h(24.).center().child(Icon::Swap.draw(16., tone)))
            .child(
                text(label)
                    .key(format!("handoff-{id}-label"))
                    .font(LABEL)
                    .color(tone)
                    .help(carried(t, &to)),
            )
            .child(detail);
        col()
            .key(format!("handoff-{id}"))
            .label(format!("{label}, {} to {to}", t.from.provider))
            .w_full()
            .max_w(self.column_width())
            .py(4.)
            .child(line)
    }

    fn selection_label(&self, p: &PromptModel, model: bool, effort: Option<&str>) -> String {
        let name = model.then(|| {
            p.model.as_deref().map_or_else(
                || format!("{} default", p.provider),
                |id| {
                    let (base, _) = self.selection_parts(&p.provider, id, None);
                    self.short_model(&p.provider, base)
                },
            )
        });
        let effort = effort.map(crate::picker::effort_label);
        [name, effort].into_iter().flatten().collect::<Vec<_>>().join(" ")
    }

    fn stated_effort<'a>(&'a self, p: &'a PromptModel) -> Option<&'a str> {
        let id = p.model.as_deref();
        let (_, variant) = id.map_or(("", None), |id| {
            self.selection_parts(&p.provider, id, p.effort.as_deref())
        });
        variant.or_else(|| {
            let id = id?;
            self.selector
                .available
                .get(&p.provider)?
                .iter()
                .find(|c| c.id == id && c.levels.contains(&c.default))
                .map(|c| c.default.as_str())
        })
    }

    /// T3 Code's note under a prompt sent with another model or effort of the
    /// same provider: only what changed, "5.4 → 5.4 Mini" or "High → Low".
    /// A provider change gets the handoff row instead.
    pub fn model_switch_note(&self, history: &History, message: &Message) -> Option<El> {
        let to = history.prompts.get(&message.id)?;
        let (_, from) = history.prompts.range(..message.id).next_back()?;
        if from.provider != to.provider {
            return None;
        }
        let model = from.model != to.model;
        let (before, after) = (self.stated_effort(from), self.stated_effort(to));
        let effort = before.zip(after).filter(|(a, b)| a != b);
        if !model && effort.is_none() {
            return None;
        }
        let label = format!(
            "{} → {}",
            self.selection_label(from, model, effort.map(|e| e.0)),
            self.selection_label(to, model, effort.map(|e| e.1)),
        );
        Some(
            text(label)
                .key(format!("model-switch-{}", message.id))
                .font(CAPTION)
                .color(self.data.colors.muted)
                .truncate(),
        )
    }
}
