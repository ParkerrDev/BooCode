use super::{State, Strip, pixels};
use crate::{
    Studio,
    controls::{Icon, LABEL, TITLE},
    worker::History,
};
use num_traits::ToPrimitive;
use pulldown_cmark::{Event, Parser};
use rune::{Color, Cursor, Curve, Drag, Easing, El, Key, Phase, Tx, col, el, text};
use std::rc::Rc;

fn prose(src: &str) -> String {
    let short: String = src.chars().take(1500).collect();
    let mut plain = String::new();
    for part in Parser::new(&short).take(4096) {
        match part {
            Event::Text(t) | Event::Code(t) => plain.push_str(&t),
            Event::SoftBreak
            | Event::HardBreak
            | Event::Rule
            | Event::End(
                pulldown_cmark::TagEnd::Paragraph
                | pulldown_cmark::TagEnd::Item
                | pulldown_cmark::TagEnd::Heading(_),
            ) => plain.push(' '),
            _ => (),
        }
    }
    plain.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl State {
    fn content<'a>(&'a self, h: &'a History, key: i64) -> Option<(&'a str, Option<&'a str>)> {
        let mut turns = h.messages.iter().skip_while(|m| m.id != key);
        if let Some(prompt) = turns.next() {
            let reply = turns
                .take_while(|m| m.role != "user")
                .filter(|m| m.role == "assistant" && !m.body.trim().is_empty())
                .map(|m| m.body.as_str())
                .last();
            return Some((&prompt.body, reply));
        }
        let (_, data) = self.preview.as_ref().filter(|(target, _)| key == *target)?;
        Some((&data.prompt, data.reply.as_deref()))
    }
}

impl Studio {
    pub(super) fn minimap(&self, id: i64, h: &History, turns: &Rc<[i64]>, strip: Strip) -> El {
        let Some(nav) = self.reading.get(&id).map(|r| &r.map) else {
            return el();
        };
        let active = nav.active().and_then(|k| turns.binary_search(&k).ok());
        let mut box_el = el()
            .key(format!("turn-map-{id}"))
            .absolute(strip.left, strip.top - 5.)
            .w(strip.width)
            .h(strip.height + 10.);
        let mut track = Self::track(id, turns.clone(), strip);
        let index = active.or_else(|| nav.current(turns)).unwrap_or_default();
        let prompt = turns
            .get(index)
            .and_then(|&key| nav.content(h, key))
            .map(|(line, _)| line);
        track = Self::turn_access(track, id, turns, index, prompt);
        if strip.persistent || active.is_some() {
            track = track.child(self.marks(nav, strip, turns, active));
        }
        box_el = box_el.child(track);
        if strip.width >= 14.
            && strip.top >= 34.
            && let Some(current) = nav.current(turns)
        {
            if let Some(prev) = current.checked_sub(1).and_then(|i| turns.get(i)) {
                box_el = box_el.child(self.turn_arrow(id, *prev, -27., true));
            }
            if let Some(next) = turns.get(current.saturating_add(1))
                && (h.before.is_some()
                    || !nav.visible.contains(&h.messages.last().map_or(0, |m| m.id)))
            {
                box_el = box_el.child(self.turn_arrow(id, *next, strip.height + 13., false));
            }
        }
        if let Some(index) = active
            && let Some(&anchor) = turns.get(index)
            && let Some(content) = nav.content(h, anchor)
        {
            let [w, height] = nav.size;
            let y = strip.y(index, turns.len());
            let half = if content.1.is_some() { 54. } else { 22. };
            let top = (strip.top + y - half).clamp(2., (height - 120.).max(2.));
            let width = (w - strip.left - 42.).min(320.);
            let mut preview = self.preview_bubble(content, width);
            if h.before.is_none()
                && h.messages.last().is_some_and(|m| m.id == anchor)
                && let Some(job) = self.jobs.get(&id)
            {
                preview = self.preview_bubble((content.0, Some(job.live_text())), width);
            }
            box_el = box_el.child(preview.absolute(32., top - strip.top + 5.));
        }
        box_el
    }

    fn marks(&self, nav: &State, strip: Strip, turns: &[i64], active: Option<usize>) -> El {
        let c = self.data.colors;
        let mark = |i| {
            (pixels(i) * pixels(strip.marks.saturating_sub(1))
                / pixels(turns.len().saturating_sub(1)).max(1.))
            .round()
            .to_usize()
            .unwrap_or_default()
        };
        let selected = active.map(mark);
        let first = nav
            .visible
            .first()
            .and_then(|a| turns.partition_point(|k| k <= a).checked_sub(1))
            .map(mark);
        let last = nav
            .visible
            .last()
            .and_then(|a| turns.partition_point(|k| k <= a).checked_sub(1))
            .map(mark);
        let mut layer = el().absolute(0., 5.).w(24.).h(strip.height).a11y_hidden();
        for n in 0..strip.marks {
            let distance = selected.map(|i| n.abs_diff(i));
            let width = match distance {
                Some(0) => 24.,
                Some(1) => 16.,
                Some(2) => 10.,
                _ => 8.,
            };
            let visible = first.zip(last).is_some_and(|(a, b)| n >= a && n <= b);
            let color = if visible {
                c.text.alpha(0.64)
            } else if distance == Some(0) {
                c.muted.alpha(0.65)
            } else {
                c.muted.alpha(0.28)
            };
            let mut line = el()
                .key(format!("tick-{n}"))
                .absolute(0., strip.y(n, strip.marks) - 1.)
                .w(width)
                .h(2.)
                .radius(1.)
                .fill(color);
            if self.options.now.panel_ms == 0 {
                line = line.motion(rune::Spring::NONE);
            } else {
                line = line.frame_motion(Curve::tween(0.15, Easing::EASE_OUT));
            }
            layer = layer.child(line);
        }
        layer
    }

    fn preview_bubble(&self, (question, reply): (&str, Option<&str>), width: f32) -> El {
        let c = self.data.colors;
        let question = prose(question);
        let mut bubble = col()
            .key("turn-preview")
            .w(width)
            .gap(4.)
            .padding(12.)
            .radius(c.soft(12.))
            .border(1., c.line)
            .fill(c.rail)
            .shadow(5., 18., Color::BLACK.alpha(0.25))
            .hover_passes_below()
            .wheel_passes_below()
            .child(
                text(if question.is_empty() {
                    "User message".into()
                } else {
                    question
                })
                .color(c.text)
                .font(TITLE.lh(20.))
                .truncate()
                .w_full(),
            );
        if let Some(answer) = reply.map(prose).filter(|s| !s.is_empty()) {
            bubble = bubble.child(
                text(answer)
                    .font(LABEL.lh(20.))
                    .color(c.muted)
                    .w_full()
                    .wrap()
                    .max_lines(3),
            );
        }
        bubble
    }

    pub(super) fn scroll_end(&self, id: i64, w: f32, h: f32) -> El {
        let c = self.data.colors;
        let job = self.jobs.get(&id);
        let note = if job.is_some_and(|j| j.permission.is_some()) {
            Some("Needs approval")
        } else if job.is_some() || self.thread(id).is_some_and(|t| t.status == "running") {
            Some("Working")
        } else {
            None
        };
        let note = note.filter(|_| w >= 270.);
        let width = if note.is_some() { 222. } else { 116. };
        let mut pill = rune::row()
            .key("scroll-end")
            .label("Scroll to end")
            .role("button")
            .absolute(((w - width) * 0.5).round(), h - 38.)
            .w(width)
            .h(30.)
            .center()
            .gap(5.)
            .radius(15.)
            .border(1., c.line)
            .fill(c.surface.mix(c.text, 0.02))
            .hover(c.line)
            .shadow(3., 10., Color::BLACK.alpha(0.23))
            .cursor(Cursor::Pointer)
            .wheel_passes_below()
            .child(Icon::Down.draw(14., c.text))
            .child(
                text("Scroll to end")
                    .font(crate::controls::CAPTION)
                    .color(c.text),
            )
            .on_press(move |s: &mut Self, tx: &mut Tx| {
                if s.reading.get(&id).is_some_and(|r| r.before.is_some()) {
                    s.read_page(id, None);
                } else {
                    s.follow(id, tx);
                }
            });
        if let Some(label) = note {
            pill = pill.child(
                text(format!("· {label}"))
                    .font(crate::controls::CAPTION)
                    .color(c.muted),
            );
        }
        self.animate_panel(pill)
    }

    fn turn_arrow(&self, id: i64, target: i64, y: f32, up: bool) -> El {
        let c = self.data.colors;
        let (key, label, icon) = if up {
            ("previous", "Previous turn", Icon::Up)
        } else {
            ("next", "Next turn", Icon::Down)
        };
        el().key(format!("turn-{key}"))
            .role("button")
            .label(label)
            .help(label)
            .absolute(-7., y)
            .w(22.)
            .h(22.)
            .center()
            .radius(c.soft(6.))
            .hover(c.tint)
            .hover_group()
            .cursor(Cursor::Pointer)
            .wheel_passes_below()
            .child(icon.draw(16., c.text).group_opacity(0., 1.))
            .on_press(move |s: &mut Self, tx: &mut Tx| s.select_turn(id, target, tx))
    }

    fn turn_access(
        track: El,
        id: i64,
        turns: &Rc<[i64]>,
        index: usize,
        prompt: Option<&str>,
    ) -> El {
        let count = turns.len();
        let number = index.saturating_add(1);
        let mut label = format!("Turn {number} of {count}");
        if let Some(line) = prompt.filter(|p| !p.is_empty()) {
            label.push_str(", ");
            label.extend(
                line.chars()
                    .take(120)
                    .map(|c| if c.is_control() { ' ' } else { c }),
            );
        }
        let steps = turns.clone();
        let targets = turns.clone();
        track
            .range_value(f64::from(pixels(number)), 1., f64::from(pixels(count)))
            .range_step(1.)
            .a11y_value(label)
            .on_step(move |s: &mut Self, by, tx| {
                let next = index.saturating_add_signed(isize::try_from(by).unwrap_or_default());
                s.turn_access_jump(id, &steps, next, tx);
            })
            .on_set_value(move |s: &mut Self, value, tx| {
                if value.is_finite()
                    && let Some(n) = value.max(1.).round().to_usize()
                {
                    s.turn_access_jump(id, &targets, n.saturating_sub(1), tx);
                }
            })
    }

    fn turn_access_jump(&mut self, id: i64, turns: &[i64], index: usize, tx: &mut Tx) {
        if let Some(&key) = turns.get(index.min(turns.len().saturating_sub(1))) {
            let nav = &mut self.reading.entry(id).or_default().map;
            nav.hover = None;
            nav.focus = Some(key);
            self.select_turn(id, key, tx);
        }
    }

    fn track(id: i64, turns: Rc<[i64]>, strip: Strip) -> El {
        let drag = turns.clone();
        let keys = turns.clone();
        let focus = turns.clone();
        el().key("turns")
            .label("Conversation turns")
            .role("slider")
            .focusable(true)
            .w(strip.width)
            .h(strip.height + 10.)
            .hit()
            .cursor(Cursor::Pointer)
            .wheel_passes_below()
            .on_hover_change(move |s: &mut Self, on, _| {
                if !on && let Some(r) = s.reading.get_mut(&id) {
                    r.map.hover = None;
                }
            })
            .on_pointer_move_local(move |s: &mut Self, p, tx| {
                if p.pressing {
                    tx.live_only();
                    return;
                }
                let target = turns.get(strip.index(p.y - 5., turns.len())).copied();
                let nav = &mut s.reading.entry(id).or_default().map;
                if nav.hover == target {
                    tx.live_only();
                    return;
                }
                nav.hover = target;
                nav.focus = None;
                s.request_preview(id);
            })
            .on_drag(move |s: &mut Self, d: &mut Drag, tx| {
                let Some(&target) = drag.get(strip.index(d.y - 5., drag.len())) else {
                    return;
                };
                let nav = &mut s.reading.entry(id).or_default().map;
                nav.focus = None;
                nav.hover = (!d.cancelled()).then_some(target);
                if d.phase == Phase::Up && !d.cancelled() {
                    s.select_turn(id, target, tx);
                } else {
                    s.request_preview(id);
                }
            })
            .on_focus_change(move |s: &mut Self, on, _| {
                let nav = &mut s.reading.entry(id).or_default().map;
                nav.focus = if on && nav.hover.is_none() {
                    focus.get(nav.current(&focus).unwrap_or_default()).copied()
                } else {
                    None
                };
                if on {
                    s.request_preview(id);
                }
            })
            .on_key(move |s: &mut Self, e, tx| s.turn_key(id, &keys, &e.key, tx))
    }

    fn turn_key(&mut self, id: i64, turns: &[i64], key: &Key, tx: &mut Tx) -> bool {
        let nav = &mut self.reading.entry(id).or_default().map;
        let current = nav
            .active()
            .and_then(|i| turns.binary_search(&i).ok())
            .or_else(|| nav.current(turns))
            .unwrap_or_default();
        let last = turns.len().saturating_sub(1);
        let next = match key {
            Key::Up => current.saturating_sub(1),
            Key::Down => current.saturating_add(1).min(last),
            Key::Home => 0,
            Key::End => last,
            Key::Escape => {
                nav.focus = None;
                nav.hover = None;
                return true;
            }
            _ if *key == Key::Enter || matches!(key,Key::Text(v) if v==" ") => {
                if let Some(&target) = turns.get(current) {
                    self.select_turn(id, target, tx);
                }
                return true;
            }
            _ => return false,
        };
        nav.hover = None;
        nav.focus = turns.get(next).copied();
        self.request_preview(id);
        true
    }
}
