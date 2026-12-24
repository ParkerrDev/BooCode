//! Every version of what was typed. The composer is followed as it changes,
//! and each branch of the writing is kept, also after it was deleted, sent,
//! left behind or lost with the power. Here it can be brought back whole or
//! piece by piece.
use crate::{
    Action, Panel, Studio,
    controls::{BODY, CAPTION, Icon, LABEL, TITLE, button, primary, scroll, small},
    fallback::chain::{segment, segments},
    settings::rows::outline,
};
use omarchycode::typed::{End, Journal, Save, Version};
use rune::{El, Key, KeyEvent, TextEdit, Tx, col, el, row, text, text_input};
use std::{
    collections::{BTreeMap, BTreeSet},
    time::{Duration, Instant},
};

/// A text at rest this long is written down.
const PAUSE: Duration = Duration::from_millis(2_500);
const TICK: Duration = Duration::from_millis(250);
/// How long the way back is offered after a prompt was emptied or undone.
const OFFER: Duration = Duration::from_secs(15);
/// A line longer than this is shown sentence by sentence.
const LINE: usize = 160;
const ROWS: usize = 200;

type Place = (i64, Option<i64>);

#[derive(Clone, Copy)]
pub enum Input {
    Open,
    Pick(usize),
    Everywhere(bool),
    /// Puts the picked version in the prompt. What is there is kept first.
    Restore,
    /// Adds one piece of it.
    Add(usize),
    Forget(i64),
    /// Brings back what was just emptied.
    Back,
}

/// The writing in one pane.
#[derive(Default)]
struct Track {
    place: Place,
    raw: String,
    journal: Journal,
    due: Option<Instant>,
    saving: bool,
}

#[derive(Default)]
pub struct State {
    tracks: BTreeMap<u8, Track>,
    emptied: Option<(u8, String, Instant)>,
    /// The pane where Ctrl+Z was pressed, which is when the history is of use.
    undone: Option<(u8, Instant)>,
    versions: Vec<Version>,
    at: usize,
    everywhere: bool,
    find: TextEdit,
    asked: Option<(bool, String)>,
}

impl State {
    #[cfg(test)]
    pub fn found(&self) -> usize {
        self.versions.len()
    }

    #[cfg(test)]
    pub fn position(&self, body: &str) -> Option<usize> {
        self.versions.iter().position(|v| v.body == body)
    }

    pub fn sample(versions: Vec<Version>) -> Self {
        Self {
            versions,
            asked: Some((false, String::new())),
            ..Self::default()
        }
    }
}

/// A text in pieces that make sense alone: its lines, and the sentences of a
/// long one.
fn pieces(body: &str) -> Vec<&str> {
    let mut out = Vec::new();
    for line in body.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if line.len() <= LINE {
            out.push(line);
            continue;
        }
        let mut from = 0_usize;
        let ends = line
            .match_indices(['.', '?', '!'])
            .map(|(at, mark)| at.saturating_add(mark.len()))
            .filter(|at| line.get(*at..).is_some_and(|rest| rest.starts_with(' ')));
        for end in ends.chain([line.len()]) {
            let piece = line.get(from..end).unwrap_or_default().trim();
            if !piece.is_empty() {
                out.push(piece);
            }
            from = end;
        }
    }
    out
}

fn soon(after: Duration) -> Instant {
    let now = Instant::now();
    now.checked_add(after).unwrap_or(now)
}

fn ended(end: End) -> &'static str {
    match end {
        End::Typed => "",
        End::Sent => "Sent",
        End::Cleared => "Deleted",
        End::Stashed => "Stashed",
    }
}

impl Studio {
    /// Follows every composer. Says what has to be written down, and offers
    /// the way back when one was emptied.
    pub(crate) fn follow_typing(&mut self) {
        let changed: Vec<(u8, Place)> = self
            .panes()
            .filter_map(|pane| {
                let place = (pane.target.project, pane.target.thread);
                let track = self.typed.tracks.get(&pane.number);
                let same = track.map_or(pane.draft.text.is_empty(), |t| {
                    t.raw == pane.draft.text && t.place == place
                });
                (!same).then_some((pane.number, place))
            })
            .collect();
        for (number, place) in changed {
            self.typing_changed(number, place);
        }
    }

    fn typing_changed(&mut self, number: u8, place: Place) {
        let Some(pane) = self.pane(number) else {
            return;
        };
        let raw = pane.draft.text.clone();
        let body = crate::references::markdown(&pane.draft);
        let now = crate::threads::clock::unix();
        let track = self.typed.tracks.entry(number).or_insert_with(|| Track {
            place,
            ..Track::default()
        });
        let moved = track.place != place && track.raw != raw;
        let left = std::mem::replace(&mut track.place, place);
        track.raw = raw;
        let save = if moved {
            // Another thread came into the pane, with its own draft.
            let save = track.journal.pause();
            track.journal = Journal::from(&body);
            save.map(|save| (left, save))
        } else {
            track.journal.change(&body, now).map(|save| (place, save))
        };
        track.due.get_or_insert_with(|| soon(PAUSE));
        if let Some((place, save)) = save {
            if save.end == End::Cleared && !moved {
                self.typed.emptied = Some((number, save.body.clone(), soon(OFFER)));
            }
            self.write_typed(number, place, save);
        }
        if !body.is_empty() && self.typed.emptied.as_ref().is_some_and(|e| e.0 == number) {
            self.typed.emptied = None;
        }
    }

    fn write_typed(&mut self, number: u8, place: Place, save: Save) {
        let body = save.body.clone();
        self.ask_still(
            move |store| store.keep_typed(place.0, place.1, &save),
            move |s, answer, _| {
                // It stays in the window either way, and is tried again.
                let row = answer.ok();
                if let Some(track) = s.typed.tracks.get_mut(&number) {
                    track.saving = false;
                    if let Some(row) = row {
                        track.journal.saved(row, &body);
                    }
                }
            },
        );
    }

    /// The prompt of a pane leaves it: sent, or put on the stash.
    pub fn typed_left(&mut self, number: u8, end: End) {
        self.shrink_composer();
        self.follow_typing();
        let Some(track) = self.typed.tracks.get_mut(&number) else {
            return;
        };
        track.raw.clear();
        track.due = None;
        let place = track.place;
        if let Some(save) = track.journal.finish(end) {
            self.write_typed(number, place, save);
        }
        self.typed.emptied = None;
    }

    pub fn poll_typed(&mut self, tx: &mut Tx) -> bool {
        self.follow_typing();
        self.look_up_typed();
        let now = Instant::now();
        let over = |e: &(u8, String, Instant)| e.2 <= now;
        let expired = self.typed.emptied.as_ref().is_some_and(over);
        if expired {
            self.typed.emptied = None;
            tx.animated();
        }
        if let Some((_, _, until)) = &self.typed.emptied {
            tx.wake_after(until.saturating_duration_since(now));
        }
        let expired = self.end_undo_offer(now, tx) || expired;
        let mut saves = Vec::new();
        for (number, track) in &mut self.typed.tracks {
            let Some(due) = track.due else { continue };
            if due > now || track.saving {
                tx.wake_after(due.saturating_duration_since(now).max(TICK));
                continue;
            }
            track.due = None;
            if let Some(save) = track.journal.pause() {
                track.saving = true;
                saves.push((*number, track.place, save));
            }
        }
        for (number, place, save) in saves {
            self.write_typed(number, place, save);
        }
        expired
    }

    /// Undo and redo reach the prompt as always. They also show the history.
    pub fn typed_undo(&mut self, number: u8, event: &KeyEvent, tx: &mut Tx) {
        if matches!(event.key, Key::Command('z' | 'Z' | 'y' | 'Y')) {
            self.typed.undone = Some((number, soon(OFFER)));
            tx.wake_after(OFFER);
        }
    }

    fn end_undo_offer(&mut self, now: Instant, tx: &mut Tx) -> bool {
        let Some((_, until)) = self.typed.undone else {
            return false;
        };
        if until > now {
            tx.wake_after(until.saturating_duration_since(now));
            return false;
        }
        self.typed.undone = None;
        tx.animated();
        true
    }

    /// Writes down what is still open, before the window closes.
    pub fn finish_typing(&mut self) {
        self.follow_typing();
        let Some(store) = &self.store else { return };
        for track in self.typed.tracks.values() {
            if let Some(save) = track.journal.pause() {
                // The draft itself is saved with the window.
                let _kept = store.keep_typed(track.place.0, track.place.1, &save);
            }
        }
    }

    pub fn typed_input(&mut self, input: Input, tx: &mut Tx) {
        match input {
            Input::Open => {
                self.show(Panel::Typed, tx);
                tx.focus("typed-find", false);
            }
            Input::Pick(at) => {
                self.typed.at = at;
                tx.scroll_to("typed-body", 0., 0.);
            }
            Input::Everywhere(on) => self.typed.everywhere = on,
            Input::Restore => {
                if let Some(body) = self.picked().map(|v| v.body.clone()) {
                    self.put_prompt(&body, tx);
                    self.dismiss(tx);
                }
            }
            Input::Add(at) => {
                let Some(version) = self.picked() else { return };
                let Some(piece) = pieces(&version.body).get(at).map(|p| (*p).to_owned()) else {
                    return;
                };
                let now = crate::references::markdown(&self.active.draft);
                let next = if now.trim().is_empty() {
                    piece
                } else {
                    format!("{}\n{piece}", now.trim_end())
                };
                self.put_prompt(&next, tx);
            }
            Input::Forget(id) => self.ask(
                move |store| store.forget_typed(Some(id)),
                |s, answer, _| {
                    s.got(answer);
                    s.typed.asked = None;
                },
            ),
            Input::Back => {
                if let Some((number, body, _)) = self.typed.emptied.take() {
                    self.focus_pane(number, tx);
                    self.put_prompt(&body, tx);
                }
            }
        }
    }

    /// Replaces the active prompt. What was there is one of the versions.
    pub fn put_prompt(&mut self, body: &str, tx: &mut Tx) {
        self.follow_typing();
        let next = crate::references::restore(body, self.data.workspace);
        let focused = self.active.draft.focused;
        self.active.draft = next;
        self.active.draft.focused = focused;
        self.follow_typing();
        self.draft_changed(tx);
    }

    pub fn open_typed(&mut self) {
        self.typed.find.clear();
        self.typed.at = 0;
        self.typed.versions.clear();
        self.typed.asked = None;
        self.typed.everywhere = self.active.target.thread.is_none();
    }

    /// Reads the versions again once the words or the place changed.
    fn look_up_typed(&mut self) {
        if self.panel != Some(Panel::Typed) || self.worker.is_none() {
            return;
        }
        let want = (self.typed.everywhere, self.typed.find.text.clone());
        if self.typed.asked.as_ref() == Some(&want) {
            return;
        }
        self.typed.asked = Some(want.clone());
        let place = (self.active.target.project, self.active.target.thread);
        self.ask(
            move |store| {
                let thread = place.1.filter(|_| !want.0);
                let mut all = store.typed(thread, &want.1)?;
                if !want.0 {
                    all.retain(|v| (v.project, v.thread) == place);
                }
                Ok((want, all))
            },
            |s, answer, _| {
                let Some((want, all)) = s.got(answer) else {
                    return;
                };
                if s.typed.asked.as_ref() == Some(&want) {
                    let now = crate::references::markdown(&s.active.draft);
                    s.typed.at = usize::from(
                        all.len() > 1 && all.first().is_some_and(|v| v.body.trim() == now.trim()),
                    );
                    s.typed.versions = all;
                }
            },
        );
    }

    fn picked(&self) -> Option<&Version> {
        self.typed.versions.get(self.typed.at)
    }

    fn typed_key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        let last = self.typed.versions.len().saturating_sub(1);
        let at = match event.key {
            Key::Up => self.typed.at.saturating_sub(1),
            Key::Down => self.typed.at.saturating_add(1).min(last),
            Key::Enter => {
                self.typed_input(Input::Restore, tx);
                return true;
            }
            _ => return false,
        };
        self.typed_input(Input::Pick(at), tx);
        tx.scroll_into_view(format!("typed-{at}"));
        true
    }

    /// In the composer, for a moment: the history after Ctrl+Z, or the way back
    /// right after a prompt was emptied.
    pub fn typed_button(&self, number: u8) -> Option<El> {
        let c = self.data.colors;
        let (label, help, icon, input) = if self.typed.emptied.as_ref().map(|e| e.0) == Some(number)
        {
            let help = "Bring back what you deleted";
            ("Bring back", help.to_owned(), Icon::UndoEdit, Input::Back)
        } else if self.typed.undone.map(|u| u.0) == Some(number) {
            let help = self.keys.hint("Every version of this prompt", "typed");
            ("Prompt history", help, Icon::History, Input::Open)
        } else {
            return None;
        };
        let offer = button(
            format!("pane-{number}/history"),
            label,
            c,
            Action::Typed(input),
        )
        .h(28.)
        .gap(6.)
        .fill(c.tint)
        .help(help)
        .child(icon.draw(15., c.muted))
        .child(text(label).font(LABEL).color(c.text));
        Some(self.paced(offer, rune::Transition::opacity()))
    }

    pub fn typed_view(&self) -> El {
        let c = self.data.colors;
        let head = row()
            .w_full()
            .center_y()
            .gap(12.)
            .child(text("Prompt history").font(TITLE).color(c.text))
            .child(self.typed_finder())
            .child(row().w(190.).child(self.typed_places()))
            .child(small("close-panel", "Close", Icon::X, c, Action::Dismiss));
        col()
            .grow(1.)
            .min_h(0.)
            .padding(14.)
            .gap(12.)
            .child(head)
            .child(
                row()
                    .grow(1.)
                    .min_h(0.)
                    .gap(14.)
                    .child(self.typed_list())
                    .child(self.typed_picked()),
            )
    }

    fn typed_places(&self) -> El {
        let c = self.data.colors;
        let everywhere = self.typed.everywhere;
        let mut bar = segments("typed-places", c);
        for (on, name) in [(false, "This thread"), (true, "Everywhere")] {
            bar = bar.child(segment(
                format!("typed-everywhere-{on}"),
                name,
                on == everywhere,
                c,
                Action::Typed(Input::Everywhere(on)),
            ));
        }
        bar
    }

    fn typed_finder(&self) -> El {
        let c = self.data.colors;
        row()
            .h(32.)
            .px(10.)
            .gap(8.)
            .grow(1.)
            .center_y()
            .radius(c.round(8.))
            .fill(c.text.alpha(0.05))
            .child(Icon::Search.draw(14., c.muted))
            .child(
                text_input(&self.typed.find, LABEL)
                    .key("typed-find")
                    .label("Search what you typed")
                    .placeholder("Search what you typed", c.muted)
                    .single_line()
                    .color(c.text)
                    .grow(1.)
                    .on_edit(|s: &mut Self| &mut s.typed.find)
                    .on_input_key(Self::typed_key),
            )
    }

    fn typed_list(&self) -> El {
        let c = self.data.colors;
        let mut list = scroll("typed-list").gap(2.);
        for (i, version) in self.typed.versions.iter().take(ROWS).enumerate() {
            let on = i == self.typed.at;
            let words = version.body.split_whitespace().take(24);
            let words = words.collect::<Vec<_>>().join(" ");
            let mut about = crate::clock::moment(version.at);
            let end = ended(version.end);
            if !end.is_empty() {
                about = format!("{about} · {end}");
            }
            let item = button(
                format!("typed-{i}"),
                words.clone(),
                c,
                Action::Typed(Input::Pick(i)),
            )
            .w_full()
            .h(56.)
            .checked(on)
            .child(
                col()
                    .grow(1.)
                    .min_w(0.)
                    .shrink()
                    .gap(2.)
                    .child(text(words).font(LABEL).color(c.text).truncate())
                    .child(text(about).font(CAPTION).color(c.muted).truncate()),
            );
            list = list.child(if on {
                item.fill(c.text.alpha(0.09))
            } else {
                item
            });
        }
        col().w(270.).h_full().child(list)
    }

    /// The picked version, piece by piece. What the prompt does not have
    /// stands out.
    fn typed_picked(&self) -> El {
        let c = self.data.colors;
        let place = col().grow(1.).min_w(0.).shrink().h_full().gap(10.);
        let Some(version) = self.picked() else {
            let words = if self.typed.asked.is_some() {
                "Nothing here yet"
            } else {
                ""
            };
            return place.center().child(text(words).font(LABEL).color(c.muted));
        };
        let now = crate::references::markdown(&self.active.draft);
        let have: BTreeSet<&str> = pieces(&now).into_iter().collect();
        let mut list = scroll("typed-body").gap(2.);
        for (i, piece) in pieces(&version.body).into_iter().enumerate().take(600) {
            let kept = have.contains(piece);
            let ink = if kept { c.muted } else { c.text };
            let mark = if kept { c.text.alpha(0.) } else { c.accent };
            let line = row()
                .key(format!("piece-{i}"))
                .w_full()
                .gap(8.)
                .py(3.)
                .hover_group()
                .child(el().w(2.).radius(1.).fill(mark))
                .child(
                    text(piece.to_owned())
                        .font(BODY)
                        .color(ink)
                        .wrap_anywhere()
                        .selectable(true)
                        .grow(1.)
                        .min_w(0.)
                        .shrink(),
                );
            list = list.child(if kept {
                line.child(el().w(28.))
            } else {
                line.child(
                    small(
                        format!("add-piece-{i}"),
                        "Add to the prompt",
                        Icon::Add,
                        c,
                        Action::Typed(Input::Add(i)),
                    )
                    .group_opacity(0.35, 1.),
                )
            });
        }
        place
            .child(list)
            .child(self.typed_now(&now))
            .child(self.typed_buttons(version, version.body.trim() == now.trim()))
    }

    fn typed_now(&self, now: &str) -> El {
        let c = self.data.colors;
        let (words, ink) = if now.trim().is_empty() {
            ("Your prompt is empty".to_owned(), c.muted)
        } else {
            (now.trim().to_owned(), c.text)
        };
        col()
            .w_full()
            .padding(10.)
            .gap(4.)
            .radius(c.round(10.))
            .border(1., c.line)
            .child(text("Your prompt now").font(CAPTION).color(c.muted))
            .child(text(words).font(LABEL).color(ink).max_lines(3))
    }

    fn typed_buttons(&self, version: &Version, same: bool) -> El {
        let c = self.data.colors;
        row()
            .w_full()
            .gap(8.)
            .center_y()
            .child(small(
                "typed-forget",
                "Forget this version",
                Icon::Trash,
                c,
                Action::Typed(Input::Forget(version.id)),
            ))
            .child(el().grow(1.))
            .child(outline("typed-close", "Done", c, Action::Dismiss))
            .child(
                primary("typed-restore", "Restore", c, Action::Typed(Input::Restore))
                    .disabled(same),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::pieces;

    #[test]
    fn a_long_line_comes_apart_by_its_sentences() {
        let long = format!("{} first. Is it second? Third v1.2 here!", "a".repeat(150));
        let all = pieces(&long);
        assert_eq!(all.len(), 3);
        assert_eq!(all.get(1), Some(&"Is it second?"));
        assert_eq!(pieces("one. two\n\n three"), ["one. two", "three"]);
        assert_eq!(pieces(" \n "), Vec::<&str>::new());
    }
}
