//! T3 Code's context handoff row and model switch note, drawn in Rune.

use crate::{
    Studio,
    controls::{CAPTION, Icon, LABEL, TITLE},
    worker::History,
};
use omarchycode::{Endpoint, Message, PromptModel, Transfer, TransferState};
use rune::{Color, El, col, row, text};
use std::path::Path;

#[cfg(test)]
mod tests;

/// The color T3 Code gives a model name by its provider: Claude, Antigravity,
/// Kiro and Muse take their logo's color, the other providers it knows the
/// foreground, and anything else the row's own tone.
fn ink(command: &str, foreground: Color) -> Option<Color> {
    match command {
        "claude" | "anthropic" => Some(Color::srgb(0x00d9_7757)),
        "agy" | "antigravity" => Some(Color::srgb(0x005b_87bf)),
        "kiro" | "kiro-cli" => Some(Color::srgb(0x0090_46ff)),
        "muse" => Some(Color::srgb(0x0000_81fb)),
        "codex" | "openai" | "chatgpt" | "opencode" | "cursor" | "cursor-agent" | "grok"
        | "grok-build" | "openrouter" | "pi" => Some(foreground),
        _ => None,
    }
}

fn messages(n: u32) -> String {
    if n == 1 {
        "1 recent message".into()
    } else {
        format!("{n} recent messages")
    }
}

/// What the context carried, P3 Code's addition to T3's row: T3 does not
/// say how much of the conversation a handoff shares.
pub fn carried(t: &Transfer, to: &str) -> String {
    let amount = t.shared.map(|s| {
        let size = s.bytes.div_ceil(1024).max(1);
        let files = match s.files {
            0 => String::new(),
            1 => " and 1 file".into(),
            n => format!(" and {n} files"),
        };
        format!("{} ({size} KiB){files}", messages(s.messages))
    });
    let amount = amount.as_deref().unwrap_or("recent messages");
    let failed = t.attempts.saturating_sub(1);
    match t.state {
        TransferState::Pending => "Your next send shares up to 32 recent messages (96 KiB) and the files in your draft. The original thread stays as it was.".into(),
        TransferState::Running => format!("Sharing {amount} with {to}."),
        TransferState::Answered if failed == 1 => {
            format!("Shared {amount} with {to} after 1 failed send.")
        }
        TransferState::Answered if failed > 1 => {
            format!("Shared {amount} with {to} after {failed} failed sends.")
        }
        TransferState::Answered => format!("Shared {amount} with {to}."),
        TransferState::Failed => format!("The send that shared {amount} failed. Send again to retry the handoff."),
        TransferState::Stopped => format!("The send ended before {to} replied. Your next send shares the context again."),
    }
}

impl Studio {
    fn command_of<'a>(&'a self, provider: &'a str) -> &'a str {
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

    /// Each side's label. Two accounts on one model read apart by their
    /// names, where T3 Code puts an account badge on the logo.
    fn endpoint_labels(&self, t: &Transfer) -> (Vec<String>, String) {
        let to = self.endpoint_label(&t.to);
        let clash = t
            .from
            .iter()
            .any(|e| e.provider != t.to.provider && self.endpoint_label(e) == to);
        let label = |e: &Endpoint| {
            if clash {
                e.provider.clone()
            } else {
                self.endpoint_label(e)
            }
        };
        (t.from.iter().take(8).map(label).collect(), label(&t.to))
    }

    /// T3's `HandoffEndpoint`: the 14 point logo, then the model in the
    /// provider's color, focusable, with "Provider · Model" as its tip.
    fn handoff_endpoint(&self, key: String, end: &Endpoint, label: String, tone: Color) -> El {
        let c = self.data.colors;
        let tip = format!("{} · {label}", end.provider);
        let color = ink(self.command_of(&end.provider), c.text).unwrap_or(tone);
        let name = format!("{key}-name");
        row()
            .key(key)
            .focusable(true)
            .label(tip.clone())
            .help(tip)
            .focus_ring(2., -2., c.signal)
            .radius(c.soft(4.))
            .center_y()
            .gap(6.)
            .min_w(0.)
            .shrink()
            .child(self.provider_mark(&end.provider, 14.))
            .child(text(label).key(name).font(TITLE).color(color).truncate())
    }

    /// The models the context came from, comma separated, an arrow, then
    /// the model it went to, together at 70% as T3's detail is.
    fn handoff_detail(&self, id: i64, t: &Transfer, tone: Color) -> El {
        let (from, to) = self.endpoint_labels(t);
        let last = from.len().saturating_sub(1);
        let mut detail = row()
            .key(format!("handoff-{id}-detail"))
            .center_y()
            .gap(6.)
            .min_w(0.)
            .shrink()
            .group_opacity(0.7, 0.7);
        for (i, (end, label)) in t.from.iter().zip(from).enumerate() {
            let key = format!("handoff-{id}-from-{i}");
            let mut part = row()
                .center_y()
                .min_w(0.)
                .shrink()
                .child(self.handoff_endpoint(key, end, label, tone));
            if i < last {
                part = part.child(text(",").font(LABEL).color(tone).pl(2.));
            }
            detail = detail.child(part);
        }
        detail
            .child(Icon::ArrowRight.draw(12., tone))
            .child(self.handoff_endpoint(format!("handoff-{id}-to"), &t.to, to, tone))
    }

    /// T3 Code's `HandoffRow` in its `TimelineSystemDivider`: a work log
    /// row, 4 above and below, 2 inside, at least 24 tall, with the swap icon
    /// in a 24 slot, "Context handoff" or "Context handoff pending", then the
    /// models. A failed handoff turns the icon and label red.
    pub fn handoff_row(&self, id: i64, t: &Transfer) -> El {
        let c = self.data.colors;
        let tone = if t.state == TransferState::Failed {
            c.error
        } else {
            c.muted
        };
        let label = if t.state == TransferState::Pending {
            "Context handoff pending"
        } else {
            "Context handoff"
        };
        let (_, to) = self.endpoint_labels(t);
        let told = carried(t, &to);
        let line = row()
            .key(format!("handoff-{id}-line"))
            .w_full()
            .min_h(24.)
            .px(2.)
            .py(2.)
            .center_y()
            .gap(6.)
            .child(
                row()
                    .w(24.)
                    .h(24.)
                    .center()
                    .child(Icon::Swap.draw(16., tone)),
            )
            .child(
                text(label)
                    .key(format!("handoff-{id}-label"))
                    .focusable(true)
                    .label(format!("{label}. {told}"))
                    .help(told)
                    .focus_ring(2., -2., c.signal)
                    .font(LABEL)
                    .color(tone),
            )
            .child(self.handoff_detail(id, t, tone));
        col()
            .key(format!("handoff-{id}"))
            .label(format!("{label}, {} to {to}", t.sender))
            .w_full()
            .max_w(self.column_width())
            .py(4.)
            .child(line)
    }

    /// T3 Code shows a pending handoff only toward a provider that can take
    /// the send. In P3 Code that is one enabled in Settings.
    pub fn shows_handoff(&self, t: &Transfer) -> bool {
        t.state != TransferState::Pending
            || self
                .data
                .overview
                .providers
                .iter()
                .any(|p| p.name == t.to.provider)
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
        [name, effort]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" ")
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
