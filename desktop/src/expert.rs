//! Expert mode: what a thread's model requests cost in tokens and time, in a
//! panel beside the thread and in one line under each reply. Every number is
//! the provider's own, or a time measured here. Estimates carry a "≈".
use crate::{
    Action, Studio,
    controls::{CAPTION, Icon, LABEL, TITLE, scroll, small},
    frame::Frame,
    harness::tokens,
    settings::Display,
    threads::clock,
};
use omarchycode::{
    meter::{Compaction, Metrics, ModelRequest, ReplyMeter, speed},
    statistics::Tokens,
};
use rune::{Color, El, TextStyle, col, el, row, text};
use serde::{Deserialize, Serialize};

const FIGURE: TextStyle = TextStyle::new(22., 600.);
/// Requests the panel lists. The totals always cover every one.
const LISTED: usize = 200;
const UNKNOWN: &str = "Not reported";

/// Whether expert mode is on. It starts off.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(transparent)]
pub struct Shown(pub bool);

/// "840 ms", "4.2s" or "1m 12s".
pub fn length(ms: i64) -> String {
    let ms = u64::try_from(ms).unwrap_or_default();
    let tenths = ms.checked_div(100).unwrap_or_default();
    let part = |n: u64, unit: u64| {
        (
            n.checked_div(unit).unwrap_or_default(),
            n.checked_rem(unit).unwrap_or_default(),
        )
    };
    match ms {
        0..1_000 => format!("{ms} ms"),
        1_000..60_000 => {
            let (whole, tenth) = part(tenths, 10);
            format!("{whole}.{tenth}s")
        }
        _ => {
            let (minutes, seconds) = part(tenths.checked_div(10).unwrap_or_default(), 60);
            format!("{minutes}m {seconds}s")
        }
    }
}

/// Measured speed, or a rough one over the whole request when the provider
/// did not say when the model began to write.
fn pace(written: u64, writing: Option<i64>, elapsed: Option<i64>) -> Option<String> {
    if let Some(rate) = writing.and_then(|ms| speed(written, ms)) {
        return Some(format!("{rate} tok/s"));
    }
    let rate = elapsed.and_then(|ms| speed(written, ms))?;
    Some(format!("≈ {rate} tok/s"))
}

fn dollars(micros: i64) -> String {
    let micros = u64::try_from(micros).unwrap_or_default();
    let cents = micros.checked_div(10_000).unwrap_or_default();
    if cents == 0 {
        return "under $0.01".into();
    }
    format!(
        "${}.{:02}",
        cents.checked_div(100).unwrap_or_default(),
        cents.checked_rem(100).unwrap_or_default()
    )
}

fn tokens_signed(n: i64) -> String {
    tokens(u64::try_from(n).unwrap_or_default())
}

/// "268k to 34k", or whichever side is known.
pub fn shrink(c: &Compaction) -> Option<String> {
    match (c.facts.before, c.facts.after) {
        (Some(a), Some(b)) => Some(format!(
            "{} to {} tokens",
            tokens_signed(a),
            tokens_signed(b)
        )),
        (Some(a), None) => Some(format!("from {} tokens", tokens_signed(a))),
        (None, Some(b)) => Some(format!("to {} tokens", tokens_signed(b))),
        (None, None) => None,
    }
}

pub fn cause(c: &Compaction) -> &'static str {
    match c.facts.cause.as_deref() {
        Some("auto") => "Automatic",
        Some("manual") => "Asked for",
        _ => "Cause not reported",
    }
}

/// What the whole thread used, over the replies that reported it.
struct Totals {
    tokens: Option<Tokens>,
    cost: Option<i64>,
    /// Replies without a cost, when others have one.
    unpriced: usize,
}

fn totals(metrics: &Metrics) -> Totals {
    let mut sum = Totals {
        tokens: None,
        cost: None,
        unpriced: 0,
    };
    for reply in metrics.replies.values() {
        if let Some(used) = &reply.tokens {
            sum.tokens.get_or_insert_default().add(used);
        }
        match reply.cost_micros {
            Some(cost) => sum.cost = Some(sum.cost.unwrap_or_default().saturating_add(cost)),
            None => sum.unpriced = sum.unpriced.saturating_add(1),
        }
    }
    sum
}

impl Studio {
    /// What stands right of the conversation: workspace details or the numbers.
    pub fn side_panel(&self, frame: Frame, available: f32, chat: bool) -> Option<El> {
        if !chat || available < 655. + self.splits.inspector() {
            return None;
        }
        let panel = if let Some(own) = self.extension_side(frame) {
            own.key("extension-side")
        } else if self.activity_open() {
            self.activity_panel(frame).key("activity-side")
        } else if self.display.inspector {
            self.inspector_view(frame).key("inspector-panel")
        } else if self.lab_open() {
            self.lab_panel(frame).key("lab-side")
        } else if self.expert_open() {
            self.expert_panel(frame).key("expert-side")
        } else {
            return None;
        };
        Some(self.paced(panel, rune::Transition::move_edge(rune::Edge::Trailing)))
    }

    /// Expert mode takes the workspace panel's place while it is on.
    pub fn expert_action(&self, on: bool) -> Action {
        Action::Display(Display {
            expert: Shown(on),
            lab: Shown(self.display.lab.0 && !on),
            activity: Shown(self.display.activity.0 && !on),
            inspector: self.display.inspector && !on,
            ..self.display
        })
    }

    pub fn expert_toggle(&self) -> El {
        let c = self.data.colors;
        let on = self.display.expert.0 && !self.lab_open();
        let label = if on {
            "Turn off expert mode"
        } else {
            "Turn on expert mode"
        };
        small("expert", label, Icon::Gauge, c, self.expert_action(!on))
            .checked(on)
            .fill(if on { c.tint } else { Color::TRANSPARENT })
    }

    /// Room for the panel beside the thread. Workspace details take its place while open.
    fn expert_open(&self) -> bool {
        self.display.expert.0 && !self.display.inspector && self.active.target.thread.is_some()
    }

    fn metrics(&self, thread: i64) -> Option<&Metrics> {
        self.data.histories.get(&thread).map(|h| &h.metrics)
    }

    fn expert_panel(&self, frame: Frame) -> El {
        let c = self.data.colors;
        let title = frame
            .band(row())
            .center_y()
            .gap(8.)
            .px(6.)
            .pr(frame.trailing + 6.)
            .h(crate::frame::HEIGHT)
            .child(Icon::Gauge.draw(16., c.muted))
            .child(text("Expert").font(TITLE).color(c.text).grow(1.));
        let empty = Metrics::default();
        let thread = self.active.target.thread.unwrap_or_default();
        let metrics = self.metrics(thread).unwrap_or(&empty);
        let body = col()
            .w_full()
            .gap(10.)
            .pb(16.)
            .child(self.carried(thread, metrics))
            .child(self.window_use(metrics))
            .child(self.used(metrics))
            .child(self.compacted(metrics))
            .child(self.requests(metrics));
        row().h_full().child(self.edge(true)).child(
            col()
                .key("expert-panel")
                .w(self.splits.inspector() - 5.)
                .h_full()
                .px(8.)
                .child(title)
                .child(scroll("expert-info").child(body)),
        )
    }

    fn section(&self, title: &str) -> El {
        let c = self.data.colors;
        col()
            .w_full()
            .padding(12.)
            .gap(7.)
            .radius(c.round(12.))
            .fill(c.rail)
            .border(1., c.line.alpha(0.65))
            .child(text(title.to_owned()).font(CAPTION).color(c.muted))
    }

    fn fact(&self, label: &str, value: impl Into<String>) -> El {
        let c = self.data.colors;
        let value = value.into();
        let ink = if value == UNKNOWN { c.muted } else { c.text };
        row()
            .w_full()
            .gap(8.)
            .child(text(label.to_owned()).font(CAPTION).color(c.muted).grow(1.))
            .child(text(value).font(CAPTION).color(ink))
    }

    fn remark(&self, words: impl Into<String>) -> El {
        text(words.into())
            .font(CAPTION)
            .color(self.data.colors.muted)
            .wrap()
    }

    /// The first request of the thread's first measured reply.
    fn carried(&self, thread: i64, metrics: &Metrics) -> El {
        let section = self.section("First request");
        let firsts = self.data.histories.get(&thread).map(|h| &h.firsts);
        let Some((reply, first)) = firsts.and_then(|f| f.first_key_value()) else {
            return section.child(self.remark("Its size is not reported yet."));
        };
        let carried = metrics.replies.get(reply).map_or_default(|r| r.carried);
        let listed = |n: Option<u32>| n.map_or(UNKNOWN.to_owned(), |n| format!("{n} listed"));
        section
            .child(
                text(format!("{} tokens", tokens(first.tokens)))
                    .key("expert-first")
                    .font(FIGURE)
                    .color(self.data.colors.text),
            )
            .child(self.fact("Launch", crate::harness::mode(first.lean)))
            .child(self.fact("Tools", listed(carried.tools)))
            .child(self.fact("MCP servers", listed(carried.servers)))
            .child(self.fact("Skills", listed(carried.skills)))
            .child(self.remark(
                "The provider reports one total. Tokens for the system prompt, tools, MCP and skills apart are not reported.",
            ))
    }

    fn window_use(&self, metrics: &Metrics) -> El {
        let c = self.data.colors;
        let section = self.section("Context now");
        let last = metrics.replies.values().rev().find(|r| r.context.is_some());
        let Some(held) = last.and_then(|r| r.context) else {
            return section.child(self.remark("Known after the next reply."));
        };
        let window = metrics.replies.values().rev().find_map(|r| r.window);
        let figure = text(format!("{} tokens", tokens(held)))
            .key("expert-context")
            .font(FIGURE)
            .color(c.text);
        let section = section.child(figure);
        let Some(window) = window.filter(|w| *w > 0) else {
            return section.child(self.fact("Window size", UNKNOWN));
        };
        let percent = held
            .saturating_mul(100)
            .checked_div(window)
            .unwrap_or_default()
            .min(100);
        let share = f32::from(u8::try_from(percent).unwrap_or(100)) / 100.;
        section
            .child(
                row()
                    .w_full()
                    .h(5.)
                    .radius(2.5)
                    .fill(c.text.alpha(0.1))
                    .label(format!("{percent}% of the context window"))
                    .child(el().h(5.).radius(2.5).fill(c.accent).grow(share))
                    .child(el().grow(1. - share)),
            )
            .child(self.fact("Window size", tokens(window)))
            .child(self.fact("In use", format!("{percent}%")))
    }

    fn used(&self, metrics: &Metrics) -> El {
        let sum = totals(metrics);
        let section = self.section("This thread");
        let count = metrics.requests.len();
        let requests = if count == 0 {
            UNKNOWN.to_owned()
        } else {
            count.to_string()
        };
        let section = section.child(self.fact("Model requests", requests));
        let Some(t) = sum.tokens else {
            return section
                .child(self.fact("Tokens", UNKNOWN))
                .child(self.fact("Cost", UNKNOWN));
        };
        let reasoning = if t.reasoning > 0 {
            tokens(t.reasoning)
        } else {
            UNKNOWN.to_owned()
        };
        let section = section
            .child(self.fact("Tokens in, new", tokens(t.uncached)))
            .child(self.fact("Tokens in, from cache", tokens(t.cached)))
            .child(self.fact("Tokens written to cache", tokens(t.cache_write)))
            .child(self.fact("Tokens out", tokens(t.output)))
            .child(self.fact("Reasoning, within out", reasoning))
            .child(self.fact("Cost", sum.cost.map_or(UNKNOWN.to_owned(), dollars)));
        if sum.cost.is_some() && sum.unpriced > 0 {
            section.child(self.remark(format!(
                "The cost leaves out {} that reported none.",
                if sum.unpriced == 1 {
                    "1 reply".to_owned()
                } else {
                    format!("{} replies", sum.unpriced)
                }
            )))
        } else {
            section
        }
    }

    fn compacted(&self, metrics: &Metrics) -> El {
        let c = self.data.colors;
        let mut section = self.section("Compactions");
        if metrics.compactions.is_empty() {
            return section.child(self.remark("None recorded."));
        }
        section = section.child(
            text(metrics.compactions.len().to_string())
                .font(FIGURE)
                .color(c.text),
        );
        let now = self.now();
        for (i, item) in metrics.compactions.iter().rev().take(LISTED).enumerate() {
            let when = clock::stamp(now, item.at, self.data.sidebar.offset);
            let took = item.facts.elapsed_ms.map_or(UNKNOWN.into(), length);
            section = section.child(
                col()
                    .key(format!("expert-compaction-{i}"))
                    .w_full()
                    .gap(3.)
                    .child(self.fact(cause(item), when))
                    .child(self.fact("Took", took))
                    .child(self.fact("Context", shrink(item).unwrap_or(UNKNOWN.into()))),
            );
        }
        section
    }

    fn requests(&self, metrics: &Metrics) -> El {
        let mut section = self.section("Requests, newest first");
        if metrics.requests.is_empty() {
            return section.child(
                self.remark(
                    "Requests are recorded from now on, for providers that report each one.",
                ),
            );
        }
        let total = metrics.requests.len();
        for (at, request) in metrics.requests.iter().enumerate().rev().take(LISTED) {
            section = section.child(self.request_row(at.saturating_add(1), request));
        }
        if total > LISTED {
            section = section.child(self.remark(format!("The last {LISTED} of {total}.")));
        }
        section
    }

    fn request_row(&self, number: usize, r: &ModelRequest) -> El {
        let c = self.data.colors;
        let model = r
            .model
            .clone()
            .unwrap_or_else(|| "Model not reported".into());
        let read = if r.tokens.cached > 0 {
            format!(
                "{} in, {} cached, {} out",
                tokens(r.input()),
                tokens(r.tokens.cached),
                tokens(r.tokens.output)
            )
        } else {
            format!("{} in, {} out", tokens(r.input()), tokens(r.tokens.output))
        };
        let first = r.first_ms.map_or("first token not reported".into(), |ms| {
            format!("first token {}", length(ms))
        });
        let mut times = vec![
            r.elapsed_ms.map_or("Time not reported".into(), length),
            first,
        ];
        times.extend(pace(r.tokens.output, r.writing_ms, r.elapsed_ms));
        let line = |words: String| text(words).font(CAPTION).color(c.muted).wrap_anywhere();
        col()
            .key(format!("expert-request-{number}"))
            .w_full()
            .pt(6.)
            .gap(2.)
            .child(
                row()
                    .w_full()
                    .gap(6.)
                    .child(text(format!("{number}")).font(CAPTION).color(c.muted))
                    .child(
                        text(model)
                            .font(CAPTION)
                            .color(c.text)
                            .truncate()
                            .min_w(0.)
                            .shrink()
                            .grow(1.),
                    )
                    .child(
                        text(clock::stamp(self.now(), r.at, self.data.sidebar.offset))
                            .font(CAPTION)
                            .color(c.muted),
                    ),
            )
            .child(line(read))
            .child(line(times.join(" · ")))
    }

    /// "48 tok/s · 12.4s · 1.2k tokens out" under a reply.
    pub fn reply_readout(&self, thread: Option<i64>, message: i64) -> Option<El> {
        if !self.display.expert.0 {
            return None;
        }
        let meter = self.metrics(thread?)?.replies.get(&message)?;
        let c = self.data.colors;
        Some(
            row()
                .key(format!("readout-{message}"))
                .center_y()
                .gap(6.)
                .child(Icon::Gauge.draw(12., c.muted))
                .child(text(readout(meter)).font(CAPTION).color(c.muted).wrap()),
        )
    }

    /// The row where a provider shortened the conversation. Expert mode adds its numbers.
    pub fn compaction_rows(&self, thread: i64, message: i64) -> Vec<El> {
        let c = self.data.colors;
        let Some(metrics) = self.metrics(thread) else {
            return Vec::new();
        };
        metrics
            .compactions
            .iter()
            .filter(|item| item.reply == Some(message))
            .take(16)
            .enumerate()
            .map(|(i, item)| {
                let mut words = vec!["Context compacted".to_owned()];
                words.extend(shrink(item));
                if self.display.expert.0 {
                    words.push(cause(item).to_ascii_lowercase());
                    words.extend(item.facts.elapsed_ms.map(length));
                }
                row()
                    .key(format!("compaction-{message}-{i}"))
                    .w_full()
                    .max_w(self.column_width())
                    .h(24.)
                    .center_y()
                    .gap(8.)
                    .child(Icon::Compact.draw(14., c.muted))
                    .child(
                        text(words.join(" · "))
                            .font(LABEL)
                            .color(c.muted)
                            .truncate(),
                    )
            })
            .collect()
    }
}

fn readout(meter: &ReplyMeter) -> String {
    let written = meter.written.unwrap_or_default();
    let rate = meter
        .writing_ms
        .and_then(|ms| speed(written, ms))
        .map_or("Speed not reported".into(), |rate| format!("{rate} tok/s"));
    let out = meter.tokens.map_or("tokens not reported".into(), |t| {
        format!(
            "{} in, {} out",
            tokens(t.processed().saturating_sub(t.output)),
            tokens(t.output)
        )
    });
    let mut words = vec![rate, length(meter.elapsed_ms), out];
    if meter.requests > 1 {
        words.push(format!("{} requests", meter.requests));
    }
    words.extend(meter.cost_micros.map(dollars));
    words.join(" · ")
}

#[cfg(test)]
mod tests {
    use super::{dollars, length, pace, readout};
    use omarchycode::{meter::ReplyMeter, statistics::Tokens};

    #[test]
    fn numbers_say_when_they_are_estimates_or_missing() {
        assert_eq!(length(840), "840 ms");
        assert_eq!(length(4_260), "4.2s");
        assert_eq!(length(72_000), "1m 12s");
        assert_eq!(dollars(4_000), "under $0.01");
        assert_eq!(dollars(1_234_567), "$1.23");
        assert_eq!(
            pace(100, Some(2_000), Some(9_000)).as_deref(),
            Some("50 tok/s")
        );
        assert_eq!(pace(100, None, Some(10_000)).as_deref(), Some("≈ 10 tok/s"));
        assert_eq!(pace(100, None, None), None);
        let reply = ReplyMeter {
            elapsed_ms: 12_400,
            ..ReplyMeter::default()
        };
        assert_eq!(
            readout(&reply),
            "Speed not reported · 12.4s · tokens not reported"
        );
        let reply = ReplyMeter {
            writing_ms: Some(10_000),
            written: Some(480),
            requests: 2,
            tokens: Some(Tokens {
                uncached: 900,
                output: 480,
                ..Tokens::default()
            }),
            ..reply
        };
        assert_eq!(
            readout(&reply),
            "48 tok/s · 12.4s · 900 in, 480 out · 2 requests"
        );
    }
}
