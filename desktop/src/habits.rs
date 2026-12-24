//! The top of the prompt catalog: what a person says most, and how long their
//! prompts are. The transcripts are read beside the window and stay there.
use crate::{
    Action, Event, Panel, Studio,
    controls::{CAPTION, LABEL, TITLE, button},
    settings::rows::heading,
    statistics::tokens,
};
use omarchycode::habits::{Habits, Often, Reader, count};
use rune::{El, TextStyle, col, el, row, text};
use std::time::{Duration, Instant};

const FRESH: Duration = Duration::from_secs(120);
const DAY: i64 = 86_400;
const FIGURE: TextStyle = TextStyle::new(20., 610.);
/// Rows a list shows until it is opened.
const SHORT: usize = 5;

/// How far back the counts go.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Range {
    Week,
    Month,
    #[default]
    All,
}

impl Range {
    const ALL: [(Self, &'static str); 3] = [
        (Self::Week, "7 days"),
        (Self::Month, "30 days"),
        (Self::All, "All time"),
    ];

    fn since(self, now: i64) -> Option<i64> {
        match self {
            Self::Week => Some(now.saturating_sub(DAY.saturating_mul(7))),
            Self::Month => Some(now.saturating_sub(DAY.saturating_mul(30))),
            Self::All => None,
        }
    }
}

#[derive(Clone, Copy)]
pub enum Input {
    Range(Range),
    More,
}

/// The counts of every range, and what to start the next read from.
pub struct Counted {
    reader: Reader,
    ranges: Result<[Habits; 3], String>,
}

#[derive(Default)]
pub struct State {
    reader: Reader,
    counted: Option<Result<[Habits; 3], String>>,
    at: Option<Instant>,
    reading: bool,
    range: Range,
    more: bool,
}

fn act(input: Input) -> Action {
    Action::Habits(input)
}

impl Studio {
    /// Counts again when the catalog opens and the last count is old.
    pub fn read_habits(&mut self) {
        let state = &self.habits;
        if state.reading
            || state.at.is_some_and(|at| at.elapsed() < FRESH)
            || !self.library_ui.interactive
        {
            return;
        }
        let Some(worker) = &self.worker else { return };
        let mut reader = state.reader.clone();
        let (now, offset) = (crate::threads::clock::unix(), crate::clock::offset());
        let sent = worker.task(move |store| {
            let ranges = reader
                .read(store)
                .map(|said| Range::ALL.map(|(range, _)| count(&said, range.since(now), offset)))
                .map_err(|e| e.to_string());
            Event::Habits(Box::new(Counted { reader, ranges }))
        });
        self.habits.reading = sent.is_ok();
    }

    pub fn accept_habits(&mut self, counted: Counted) {
        self.habits.reading = false;
        self.habits.at = Some(Instant::now());
        self.habits.reader = counted.reader;
        self.habits.counted = Some(counted.ranges);
    }

    pub fn habits_input(&mut self, input: Input) {
        match input {
            Input::Range(range) => self.habits.range = range,
            Input::More => self.habits.more = !self.habits.more,
        }
    }

    /// The counts above the catalog's own list, while nothing is searched.
    pub fn habits_view(&self) -> Option<El> {
        let page = self.panel == Some(Panel::Catalog) && self.library_ui.page_mode;
        if !page || !self.field.text.is_empty() {
            return None;
        }
        let c = self.data.colors;
        let block = col().key("habits").w_full().gap(14.).pb(10.);
        let quiet = |words: String| text(words).font(LABEL).color(c.muted).wrap();
        let block = block.child(self.habits_bar());
        let counted = match &self.habits.counted {
            None if self.habits.reading => {
                return Some(block.child(quiet("Counting your prompts…".into())));
            }
            None => return None,
            Some(Err(error)) => {
                return Some(block.child(quiet(format!("Could not count your prompts. {error}"))));
            }
            Some(Ok(counted)) => counted,
        };
        let [week, month, all] = counted;
        let habits = match self.habits.range {
            Range::Week => week,
            Range::Month => month,
            Range::All => all,
        };
        if habits.prompts == 0 {
            return Some(block.child(quiet("No prompts in this time.".into())));
        }
        Some(
            block
                .child(self.habit_figures(habits))
                .child(self.habit_lists(habits))
                .child(self.habit_words(habits))
                .child(quiet(source_line(habits)).font(CAPTION)),
        )
    }

    fn habits_bar(&self) -> El {
        let c = self.data.colors;
        let mut ranges = row().gap(2.);
        for (range, label) in Range::ALL {
            let on = self.habits.range == range;
            ranges = ranges.child(
                button(
                    format!("habits-{label}"),
                    label,
                    c,
                    act(Input::Range(range)),
                )
                .h(26.)
                .px(8.)
                .radius(c.soft(7.))
                .fill(c.text.alpha(if on { 0.09 } else { 0. }))
                .child(
                    text(label)
                        .font(CAPTION)
                        .color(if on { c.text } else { c.muted }),
                ),
            );
        }
        row()
            .center_y()
            .child(heading(c, "What you say most"))
            .child(el().grow(1.))
            .child(ranges)
    }

    fn habit_figures(&self, habits: &Habits) -> El {
        let c = self.data.colors;
        let hour = habits.hour.map_or_else(
            || ("None".to_owned(), String::new()),
            |hour| {
                let on = habits.days;
                let days = if on == 1 { "day" } else { "days" };
                (crate::clock::hour(hour), format!("on {on} {days}"))
            },
        );
        let figures = [
            (
                "Prompts",
                tokens(u64::try_from(habits.prompts).unwrap_or(u64::MAX)),
                format!("{} words", tokens(habits.words)),
            ),
            (
                "Average length",
                format!("{} tokens", tokens(habits.average)),
                format!("about {} for most", tokens(habits.middle)),
            ),
            (
                "Longest",
                format!("{} tokens", tokens(habits.longest)),
                String::new(),
            ),
            ("Busiest hour", hour.0, hour.1),
        ];
        let mut line = row().flex_wrap().gap(10.);
        for (title, value, detail) in figures {
            line = line.child(
                col()
                    .grow(1.)
                    .min_w(150.)
                    .gap(3.)
                    .px(14.)
                    .py(11.)
                    .radius(c.round(12.).min(16.))
                    .border(1., c.line.alpha(0.6))
                    .fill(c.surface.alpha(0.4))
                    .child(text(title).font(CAPTION).color(c.muted))
                    .child(text(value).font(FIGURE).color(c.text))
                    .child(text(detail).font(CAPTION).color(c.muted)),
            );
        }
        line
    }

    fn habit_list(&self, key: &str, title: &'static str, all: &[Often]) -> Option<El> {
        if all.is_empty() {
            return None;
        }
        let c = self.data.colors;
        let shown = if self.habits.more { all.len() } else { SHORT };
        let mut list = col()
            .grow(1.)
            .shrink()
            .min_w(240.)
            .gap(1.)
            .child(text(title).font(TITLE).color(c.text).px(9.).pb(4.));
        for (i, often) in all.iter().take(shown).enumerate() {
            let line: String = often
                .words
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .take(160)
                .collect();
            list = list.child(
                button(
                    format!("habit-{key}-{i}"),
                    format!("Insert {line}"),
                    c,
                    Action::Fill(often.words.clone()),
                )
                .h(30.)
                .child(
                    text(line)
                        .font(LABEL)
                        .color(c.text)
                        .grow(1.)
                        .shrink()
                        .min_w(0.)
                        .truncate(),
                )
                .child(
                    text(format!("{}×", often.times))
                        .font(CAPTION.mono())
                        .color(c.muted),
                ),
            );
        }
        Some(list)
    }

    fn habit_lists(&self, habits: &Habits) -> El {
        let c = self.data.colors;
        let pair = |a: Option<El>, b: Option<El>| {
            row()
                .flex_wrap()
                .gap(18.)
                .items_start()
                .children(a)
                .children(b)
        };
        let lists = [&habits.repeated, &habits.sentences, &habits.phrases];
        let long = lists.iter().any(|l| l.len() > SHORT);
        let label = if self.habits.more {
            "Show less"
        } else {
            "Show more"
        };
        col()
            .gap(14.)
            .child(pair(
                self.habit_list("prompt", "Prompts", &habits.repeated),
                self.habit_list("sentence", "Sentences", &habits.sentences),
            ))
            .children(self.habit_list("phrase", "Phrases", &habits.phrases))
            .children(long.then(|| {
                row().child(
                    button("habits-more", label, c, act(Input::More))
                        .h(28.)
                        .child(text(label).font(CAPTION).color(c.muted)),
                )
            }))
    }

    fn habit_words(&self, habits: &Habits) -> El {
        let c = self.data.colors;
        let mut words = row().flex_wrap().gap(6.).px(9.);
        for often in &habits.common {
            words = words.child(
                row()
                    .center_y()
                    .gap(6.)
                    .h(26.)
                    .px(9.)
                    .radius(c.soft(8.))
                    .fill(c.text.alpha(0.06))
                    .child(text(often.words.clone()).font(LABEL).color(c.text))
                    .child(
                        text(often.times.to_string())
                            .font(CAPTION.mono())
                            .color(c.muted),
                    ),
            );
        }
        col()
            .gap(8.)
            .child(text("Words").font(TITLE).color(c.text).px(9.))
            .child(words)
    }
}

/// Which apps the prompts came from, and that they stay here.
fn source_line(habits: &Habits) -> String {
    let apps: Vec<String> = habits
        .apps
        .iter()
        .map(|(app, n)| format!("{} {n}", app.label()))
        .collect();
    format!(
        "Counted on this computer: {}. Claude Code and Codex include what T3 Code sent. Four characters count as a token.",
        apps.join(", ")
    )
}

#[cfg(test)]
mod tests {
    use super::Range;

    #[test]
    fn ranges_reach_back_from_now() {
        assert_eq!(Range::All.since(1_000_000), None);
        assert_eq!(Range::Week.since(1_000_000), Some(395_200));
        assert!(Range::Month.since(1_000_000) < Range::Week.since(1_000_000));
    }
}
