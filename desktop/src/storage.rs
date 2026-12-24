//! What agents left on the disk: how much room it takes, what is safe to
//! clear, and what only the person can tell.
use crate::{
    Action, Studio,
    controls::{CAPTION, Icon, LABEL, TITLE, button, primary, scroll, small, spinning},
    settings::rows::{Choice, Line, card, outline},
    threads::clock::age,
};
use omarchycode::{
    leftovers::{Found, Item, Kind, Room, Verdict},
    switches::Switch,
};
use rune::{El, TextStyle, Tx, col, el, row, text};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};

const FIGURE: TextStyle = TextStyle::new(26., 600.);
/// Rows a group shows before it is opened.
const FEW: usize = 6;
const MOST: usize = 400;
/// A look older than this is done again when the page opens.
const OLD: i64 = 6 * 3_600;

/// Places to clear, by path and kind.
type Chosen = Vec<(PathBuf, Kind)>;

#[derive(Clone)]
pub enum Input {
    Look,
    Stop,
    /// Asks before clearing, or takes the question back.
    Ask(Option<Chosen>),
    Clear(Chosen),
    Open(PathBuf),
    Unfold(Verdict),
    Set(Switch, i64),
}

#[derive(Default)]
struct Look {
    stop: AtomicBool,
    seen: AtomicU64,
}

#[derive(Default)]
pub struct State {
    found: Option<(i64, Found)>,
    room: Option<Room>,
    look: Option<Arc<Look>>,
    ask: Option<Chosen>,
    clearing: bool,
    open: std::collections::BTreeSet<Verdict>,
}

impl State {
    pub fn sample(found: Found, room: Room) -> Self {
        Self {
            found: Some((crate::threads::clock::unix(), found)),
            room: Some(room),
            ..Self::default()
        }
    }
}

/// "612 GB", "8.4 GB" or "12 MB".
pub fn size(bytes: u64) -> String {
    for (unit, name) in [
        (1_000_000_000_000, "TB"),
        (1_000_000_000, "GB"),
        (1_000_000, "MB"),
    ] {
        let tenths = u128::from(bytes)
            .saturating_mul(10)
            .checked_div(unit)
            .unwrap_or_default();
        if tenths >= 100 {
            return format!("{} {name}", tenths / 10);
        }
        if tenths >= 10 {
            return format!("{}.{} {name}", tenths / 10, tenths % 10);
        }
    }
    "under 1 MB".into()
}

/// A share from 0 to 1.
pub fn share(part: u64, whole: u64) -> f32 {
    let mille = u128::from(part)
        .saturating_mul(1_000)
        .checked_div(u128::from(whole))
        .unwrap_or_default();
    f32::from(u16::try_from(mille.min(1_000)).unwrap_or(1_000)) / 1_000.
}

fn chosen(item: &Item) -> (PathBuf, Kind) {
    (item.path.clone(), item.kind)
}

fn named(verdict: Verdict) -> &'static str {
    match verdict {
        Verdict::Safe => "Safe to clear",
        Verdict::Look => "Look first",
        Verdict::Busy => "In use",
    }
}

impl Studio {
    pub fn storage_input(&mut self, input: Input, tx: &mut Tx) {
        match input {
            Input::Look => self.look_for_leftovers(tx),
            Input::Stop => {
                if let Some(look) = &self.storage.look {
                    look.stop.store(true, Ordering::Relaxed);
                }
            }
            Input::Ask(chosen) => self.storage.ask = chosen,
            Input::Clear(chosen) => self.clear_leftovers(chosen),
            Input::Open(path) => {
                if let Err(e) = tx.open_path(&path) {
                    self.note = Some(format!("Could not open the folder. {e}"));
                }
            }
            Input::Unfold(verdict) => {
                if !self.storage.open.remove(&verdict) {
                    self.storage.open.insert(verdict);
                }
            }
            Input::Set(switch, value) => self.keep(move |s| s.set_switch(switch, value)),
        }
    }

    /// What the last look found, and a new look when that is old.
    pub fn open_storage(&mut self) {
        self.storage.ask = None;
        self.ask(
            |store| Ok((store.leftovers()?, store.room()?)),
            |s, answer, tx| {
                let Some((found, room)) = s.got(answer) else {
                    return;
                };
                let now = s.now();
                let old = found
                    .as_ref()
                    .is_none_or(|(at, _)| now.saturating_sub(*at) > OLD);
                s.storage.found = found;
                s.storage.room = Some(room);
                if old {
                    s.look_for_leftovers(tx);
                }
            },
        );
    }

    fn look_for_leftovers(&mut self, tx: &mut Tx) {
        if self.storage.look.is_some() || self.storage.clearing {
            return;
        }
        let look = Arc::new(Look::default());
        self.storage.look = Some(Arc::clone(&look));
        self.ask(
            move |store| {
                let found = store.look_for_leftovers(&look.stop, &look.seen);
                Ok((found, store.room()?))
            },
            |s, answer, _| {
                s.storage.look = None;
                match s.got(answer) {
                    Some((Ok(found), room)) => {
                        s.storage.found = Some((s.now(), found));
                        s.storage.room = Some(room);
                    }
                    Some((Err(omarchycode::Error::Stopped), _)) | None => (),
                    Some((Err(error), _)) => s.note = Some(error.to_string()),
                }
            },
        );
        tx.wake_after(crate::controls::SPIN);
    }

    fn clear_leftovers(&mut self, chosen: Chosen) {
        if self.storage.clearing {
            return;
        }
        self.storage.ask = None;
        self.storage.clearing = true;
        self.ask(
            move |store| {
                let done = store.clear_leftovers(&chosen);
                Ok((done, store.leftovers()?, store.room()?))
            },
            |s, answer, _| {
                s.storage.clearing = false;
                let Some((done, found, room)) = s.got(answer) else {
                    return;
                };
                s.storage.found = found;
                s.storage.room = Some(room);
                s.note = Some(match done {
                    Ok(done) => done.into(),
                    Err(error) => error.to_string(),
                });
            },
        );
    }

    /// Keeps the counter and the mark of a look turning.
    pub fn poll_storage(&self, tx: &mut Tx) -> bool {
        let busy = self.panel == Some(crate::Panel::Storage)
            && (self.storage.look.is_some() || self.storage.clearing);
        if busy {
            tx.wake_after(crate::controls::SPIN);
        }
        busy
    }

    pub fn storage_page(&self) -> El {
        let mut list = scroll("storage")
            .gap(18.)
            .child(self.storage_room())
            .child(self.storage_safe());
        if let Some((_, found)) = &self.storage.found {
            for verdict in [Verdict::Safe, Verdict::Look, Verdict::Busy] {
                list = list.children(self.storage_group(found, verdict));
            }
        }
        list.child(self.storage_rules()).child(el().h(12.))
    }

    fn storage_room(&self) -> El {
        let c = self.data.colors;
        let Some(room) = self.storage.room else {
            return el().h(44.);
        };
        let bytes = |v| self.storage.found.as_ref().map_or(0, |(_, f)| f.bytes(v));
        let (safe, look) = (bytes(Verdict::Safe), bytes(Verdict::Look));
        let used = room.total.saturating_sub(room.free);
        let rest = used.saturating_sub(safe).saturating_sub(look);
        let mut bar = row()
            .w_full()
            .h(8.)
            .radius(4.)
            .clip_rounded(4.)
            .fill(c.text.alpha(0.08))
            .label(format!("{} of {} used", size(used), size(room.total)));
        let packed = self.packed();
        let parts = if packed {
            vec![(used, c.text.alpha(0.3)), (room.free, c.text.alpha(0.))]
        } else {
            vec![
                (rest, c.text.alpha(0.3)),
                (look, c.signal.alpha(0.6)),
                (safe, c.accent),
                (room.free, c.text.alpha(0.)),
            ]
        };
        for (part, fill) in parts {
            bar = bar.child(el().w(0.).h(8.).grow(share(part, room.total)).fill(fill));
        }
        let mark = |fill, words: String| {
            row()
                .center_y()
                .gap(6.)
                .child(el().w(8.).h(8.).radius(4.).fill(fill))
                .child(text(words).font(CAPTION).color(c.muted))
        };
        let free = mark(c.text.alpha(0.1), format!("{} free", size(room.free)));
        if packed {
            // What the found folders take on a disk that compresses is not
            // known, so they are not drawn as parts of it.
            let used = mark(c.text.alpha(0.3), format!("{} used", size(used)));
            let marks = row().gap(16.).flex_wrap().child(used).child(free);
            return col().w_full().gap(9.).child(bar).child(marks);
        }
        col().w_full().gap(9.).child(bar).child(
            row()
                .gap(16.)
                .flex_wrap()
                .child(mark(c.accent, format!("{} safe to clear", size(safe))))
                .child(mark(
                    c.signal.alpha(0.6),
                    format!("{} to look at", size(look)),
                ))
                .child(mark(
                    c.text.alpha(0.3),
                    format!("{} everything else", size(rest)),
                ))
                .child(free),
        )
    }

    fn packed(&self) -> bool {
        self.storage.found.as_ref().is_some_and(|(_, f)| f.packed)
    }

    /// The one thing to do here: clear what is safe.
    fn storage_safe(&self) -> El {
        let c = self.data.colors;
        let state = &self.storage;
        let line = row().w_full().min_h(44.).center_y().gap(12.);
        if let Some(look) = &state.look {
            let seen = look.seen.load(Ordering::Relaxed);
            let words = format!("Looking… {} files", grouped(seen));
            return line
                .child(spinning(16., c.muted))
                .child(text(words).font(LABEL).color(c.muted).grow(1.))
                .child(outline("storage-stop", "Stop", c, act(Input::Stop)));
        }
        if state.clearing {
            return line
                .child(spinning(16., c.muted))
                .child(text("Clearing…").font(LABEL).color(c.muted));
        }
        let Some((at, found)) = &state.found else {
            return line;
        };
        let safe: Chosen = found
            .items
            .iter()
            .filter(|i| i.verdict == Verdict::Safe)
            .map(chosen)
            .collect();
        self.safe_line(line, safe, *at, &size(found.bytes(Verdict::Safe)))
    }

    /// How much is safe to clear, and the question before it goes.
    fn safe_line(&self, line: El, safe: Chosen, at: i64, bytes: &str) -> El {
        let c = self.data.colors;
        let mut looked = match age(self.now(), at).as_str() {
            "now" => "Checked just now".to_owned(),
            old => format!("Checked {old} ago"),
        };
        if self.packed() {
            looked.push_str(" · Sizes before compression");
        }
        let words = |title: String, about: String| {
            col()
                .grow(1.)
                .min_w(0.)
                .shrink()
                .child(text(title).key("storage-figure").font(FIGURE).color(c.text))
                .child(text(about).font(CAPTION).color(c.muted))
        };
        if safe.is_empty() {
            return line
                .child(words("Nothing to clear".into(), looked))
                .child(outline("storage-look", "Check again", c, act(Input::Look)));
        }
        if self.storage.ask.as_ref() == Some(&safe) {
            return line
                .child(words(
                    format!("Clear {bytes}?"),
                    "Tools make it again when needed.".into(),
                ))
                .child(outline("storage-no", "Cancel", c, act(Input::Ask(None))))
                .child(primary("storage-yes", "Clear", c, act(Input::Clear(safe))));
        }
        line.child(words(format!("{bytes} safe to clear"), looked))
            .child(small(
                "storage-look",
                "Check again",
                Icon::Refresh,
                c,
                act(Input::Look),
            ))
            .child(primary(
                "storage-clear",
                "Clear",
                c,
                act(Input::Ask(Some(safe))),
            ))
    }

    fn storage_group(&self, found: &Found, verdict: Verdict) -> Option<El> {
        let c = self.data.colors;
        let items: Vec<&Item> = found
            .items
            .iter()
            .filter(|i| i.verdict == verdict)
            .take(MOST)
            .collect();
        if items.is_empty() {
            return None;
        }
        let open = self.storage.open.contains(&verdict);
        let most = if open { MOST } else { FEW };
        let mut rows: Vec<El> = items
            .iter()
            .take(most)
            .map(|item| self.storage_row(item))
            .collect();
        if items.len() > FEW {
            let label = if open {
                "Show fewer".to_owned()
            } else {
                format!("Show all {}", items.len())
            };
            let key = format!("storage-all-{verdict:?}").to_ascii_lowercase();
            rows.push(
                button(key, label.clone(), c, act(Input::Unfold(verdict)))
                    .w_full()
                    .h(38.)
                    .center()
                    .child(text(label).font(LABEL).color(c.muted)),
            );
        }
        let head = row()
            .px(4.)
            .center_y()
            .child(text(named(verdict)).font(TITLE).color(c.text).grow(1.))
            .child(text(size(found.bytes(verdict))).font(LABEL).color(c.muted));
        Some(col().w_full().gap(8.).child(head).child(card(c, rows)))
    }

    fn storage_row(&self, item: &Item) -> El {
        let c = self.data.colors;
        let path = item.path.to_string_lossy().into_owned();
        let mark = match item.kind {
            Kind::Build => Icon::Restart,
            Kind::Copy => Icon::Copy,
            Kind::Unsaved => Icon::Edit,
            Kind::Loose => Icon::Folder,
        };
        let about = match age(self.now(), item.used).as_str() {
            "now" => format!("{} · used just now", item.why),
            old => format!("{} · {old} old", item.why),
        };
        let words = col()
            .grow(1.)
            .shrink()
            .min_w(0.)
            .child(text(item.name.clone()).font(LABEL).color(c.text).truncate())
            .child(text(about).font(CAPTION).color(c.muted).truncate());
        self.row_tools(item, &path, mark, words)
    }

    fn row_tools(&self, item: &Item, path: &str, mark: Icon, words: El) -> El {
        let c = self.data.colors;
        let line = row()
            .key(format!("left-{:?}-{path}", item.kind))
            .w_full()
            .h(52.)
            .px(12.)
            .gap(10.)
            .center_y()
            .help(path)
            .child(mark.draw(15., c.muted).shrink_by(0.))
            .child(words);
        let chosen = vec![chosen(item)];
        if self.storage.ask.as_ref() == Some(&chosen) {
            let yes = if item.kind == Kind::Build {
                "Clear"
            } else {
                "To the trash"
            };
            return line
                .child(outline(
                    format!("no-{path}"),
                    "Keep",
                    c,
                    act(Input::Ask(None)),
                ))
                .child(primary(
                    format!("yes-{path}"),
                    yes,
                    c,
                    act(Input::Clear(chosen)),
                ));
        }
        let line = line
            .child(text(size(item.bytes)).font(LABEL).color(c.text))
            .child(small(
                format!("open-{path}"),
                "Open folder",
                Icon::Folder,
                c,
                act(Input::Open(item.path.clone())),
            ));
        if item.verdict == Verdict::Busy {
            return line.child(el().w(28.));
        }
        line.child(small(
            format!("clear-{path}"),
            "Clear",
            Icon::Trash,
            c,
            act(Input::Ask(Some(chosen))),
        ))
    }

    /// What goes by itself.
    fn storage_rules(&self) -> El {
        let c = self.data.colors;
        let scratch = self.data.switch(Switch::ScratchDays);
        let build = self.data.switch(Switch::BuildDays);
        let days = |n: i64| match n {
            1 => "1 day".to_owned(),
            n => format!("{n} days"),
        };
        let steps = |switch: Switch, now: i64, off: i64, all: &[i64]| {
            let mut bar = row()
                .padding(2.)
                .gap(2.)
                .radius(c.soft(9.))
                .fill(c.text.alpha(0.06));
            for value in all {
                let label = if *value == off {
                    "Never".to_owned()
                } else {
                    days(*value)
                };
                let choice = Choice::new(
                    format!("{switch:?}-{value}").to_ascii_lowercase(),
                    label,
                    now == *value,
                    act(Input::Set(switch, *value)),
                );
                bar = bar.child(pill(c, choice));
            }
            bar
        };
        let rows = [
            Line::new(
                "scratch-days",
                "Clear agents' scratch files after",
                "Each thread has its own folder for them.",
            )
            .show(c, steps(Switch::ScratchDays, scratch, -1, &[1, 3, 7, -1])),
            Line::new(
                "build-days",
                "Clear unused build files after",
                "The next build makes them again.",
            )
            .show(c, steps(Switch::BuildDays, build, 0, &[3, 7, 30, 0])),
        ];
        col()
            .w_full()
            .gap(8.)
            .child(
                row()
                    .px(4.)
                    .child(text("By itself").font(TITLE).color(c.text)),
            )
            .child(card(c, rows))
    }
}

/// One choice of a small row of them.
pub fn pill(c: crate::theme::Colors, choice: Choice) -> El {
    let ink = if choice.on { c.text } else { c.muted };
    let item = button(choice.id, choice.label.clone(), c, choice.action)
        .h(25.)
        .px(9.)
        .center()
        .radius(c.soft(7.));
    let item = if choice.on {
        item.fill(c.text.alpha(0.11))
    } else {
        item
    };
    item.child(text(choice.label).font(LABEL).color(ink))
}

fn act(input: Input) -> Action {
    Action::Storage(input)
}

/// 1234567 as "1,234,567".
fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && digits.len().saturating_sub(i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_read_like_a_person_writes_them() {
        assert_eq!(size(612_000_000_000), "612 GB");
        assert_eq!(size(8_390_000_000), "8.3 GB");
        assert_eq!(size(12_000_000), "12 MB");
        assert_eq!(size(2_000_000_000_000), "2.0 TB");
        assert_eq!(size(900), "under 1 MB");
        assert_eq!(grouped(1_234_567), "1,234,567");
        assert!((share(1, 4) - 0.25).abs() < 0.01);
    }
}
