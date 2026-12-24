//! The state icons and colors T3 Code uses for pull requests and issues.
use crate::theme::Colors;
use omarchycode::github::forge::{CheckState, Item, Kind, NoteKind, Phase, Wait};
use rune::{Color, El, Icon, icon};

/// GitHub's own mark, as T3 Code draws it.
pub static GITHUB: Icon = Icon {
    name: "GitHub",
    view: 24.,
    body: r#"<path fill="currentColor" d="M12 .297c-6.63 0-12 5.373-12 12 0 5.303 3.438 9.8 8.205 11.385.6.113.82-.258.82-.577 0-.285-.01-1.04-.015-2.04-3.338.724-4.042-1.61-4.042-1.61C4.422 18.07 3.633 17.7 3.633 17.7c-1.087-.744.084-.729.084-.729 1.205.084 1.838 1.236 1.838 1.236 1.07 1.835 2.809 1.305 3.495.998.108-.776.417-1.305.76-1.605-2.665-.3-5.466-1.332-5.466-5.93 0-1.31.465-2.38 1.235-3.22-.135-.303-.54-1.523.105-3.176 0 0 1.005-.322 3.3 1.23.96-.267 1.98-.399 3-.405 1.02.006 2.04.138 3 .405 2.28-1.552 3.285-1.23 3.285-1.23.645 1.653.24 2.873.12 3.176.765.84 1.23 1.91 1.23 3.22 0 4.61-2.805 5.625-5.475 5.92.42.36.81 1.096.81 2.22 0 1.606-.015 2.896-.015 3.286 0 .315.21.69.825.57C20.565 22.092 24 17.592 24 12.297c0-6.627-5.373-12-12-12"/>"#,
};

macro_rules! marks {
    ($($name:ident, $label:literal, $path:literal;)+) => {
        $(pub static $name: Icon = Icon {
            name: $label,
            view: 24.,
            body: concat!(r#"<path d=""#, $path, r#"" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>"#),
        };)+
    };
}

marks! {
    OPEN, "Open pull request", "M18 21a3 3 0 1 0 0-6 3 3 0 0 0 0 6ZM6 9a3 3 0 1 0 0-6 3 3 0 0 0 0 6ZM13 6h3a2 2 0 0 1 2 2v7M6 9v12";
    DRAFT, "Draft pull request", "M18 21a3 3 0 1 0 0-6 3 3 0 0 0 0 6ZM6 9a3 3 0 1 0 0-6 3 3 0 0 0 0 6ZM18 6V5M18 11v-1M6 9v12";
    SHUT, "Closed pull request", "M6 9a3 3 0 1 0 0-6 3 3 0 0 0 0 6ZM6 9v12M21 3l-6 6M21 9l-6-6M18 11.5V15M18 21a3 3 0 1 0 0-6 3 3 0 0 0 0 6Z";
    MERGED, "Merged pull request", "M18 21a3 3 0 1 0 0-6 3 3 0 0 0 0 6ZM6 9a3 3 0 1 0 0-6 3 3 0 0 0 0 6ZM6 21V9a9 9 0 0 0 9 9";
    DOT, "Open issue", "M12 22a10 10 0 1 0 0-20 10 10 0 0 0 0 20ZM12 13a1 1 0 1 0 0-2 1 1 0 0 0 0 2Z";
    PASS, "Passed", "M12 22a10 10 0 1 0 0-20 10 10 0 0 0 0 20ZM9 12l2 2 4-4";
    FAIL, "Failed", "M12 22a10 10 0 1 0 0-20 10 10 0 0 0 0 20ZM15 9l-6 6M9 9l6 6";
    SLASH, "Not planned", "M12 22a10 10 0 1 0 0-20 10 10 0 0 0 0 20ZM9 15l6-6";
    WAITING, "Waiting", "M12 22a10 10 0 1 0 0-20 10 10 0 0 0 0 20ZM12 6v6l4 2";
    WARNING, "Conflicts", "M10.3 3.9 1.8 18a2 2 0 0 0 1.7 3h17a2 2 0 0 0 1.7-3L13.7 3.9a2 2 0 0 0-3.4 0ZM12 9v4M12 17h.01";
    EYE, "Review", "M2.1 12.3a1 1 0 0 1 0-.7 10.7 10.7 0 0 1 19.8 0 1 1 0 0 1 0 .7 10.7 10.7 0 0 1-19.8 0M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6Z";
    APPROVED, "Approved", "M16 11l2 2 4-4M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2M9 11a4 4 0 1 0 0-8 4 4 0 0 0 0 8Z";
    CHANGES, "Changes requested", "M17 8l5 5M22 8l-5 5M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2M9 11a4 4 0 1 0 0-8 4 4 0 0 0 0 8Z";
    TALK, "Comments", "M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z";
    TAG, "Labels", "M12.6 2.6A2 2 0 0 0 11.2 2H4a2 2 0 0 0-2 2v7.2a2 2 0 0 0 .6 1.4l8.7 8.7a2.4 2.4 0 0 0 3.4 0l6.6-6.6a2.4 2.4 0 0 0 0-3.4zM7.5 7.5h.01";
    FILTER, "Filters", "M3 6h18M7 12h10M10 18h4";
    SORT, "Sort", "M21 16l-4 4-4-4M17 20V4M3 8l4-4 4 4M7 4v16";
    OUTSIDE, "Open on GitHub", "M15 3h6v6M10 14 21 3M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6";
    HAMMER, "Fix", "m15 12-8.4 8.4a2.1 2.1 0 0 1-3-3L12 9M18 15l4-4M21.5 11.5l-1.9-1.9a2 2 0 0 1-.6-1.4V7l-2.3-2.2A6 6 0 0 0 12.5 3H9l.9.8A6.2 6.2 0 0 1 12 8.4V10l2 2h1.2a2 2 0 0 1 1.4.6l1.9 1.9";
    LOCK, "Private", "M5 11h14a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-7a2 2 0 0 1 2-2ZM7 11V7a5 5 0 0 1 10 0v4";
    FILES, "Files", "M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7ZM9 10h6M12 13V7M9 17h6";
    COMMIT, "Commit", "M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6ZM3 12h6M15 12h6";
    ASK, "Question", "M12 22a10 10 0 1 0 0-20 10 10 0 0 0 0 20ZM9.1 9a3 3 0 0 1 5.8 1c0 2-3 3-3 3M12 17h.01";
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Good,
    Bad,
    Wait,
    Merged,
    Quiet,
}

impl Tone {
    pub fn color(self, c: Colors) -> Color {
        let (light, dark) = match self {
            Self::Good => (0x0005_9669, 0x006e_e7b7),
            Self::Bad => (0x00dc_2626, 0x00fc_a5a5),
            Self::Wait => (0x00d9_7706, 0x00fc_d34d),
            Self::Merged => (0x007c_3aed, 0x00c4_b5fd),
            Self::Quiet => return c.muted,
        };
        Color::srgb(if c.dark() { dark } else { light })
    }
}

pub fn draw(mark: &'static Icon, size: f32, color: Color) -> El {
    icon(mark, size).color(color)
}

/// A plain file.
pub fn file_mark(size: f32, color: Color) -> El {
    draw(&FILES, size, color)
}

/// Where a pull request stands, in its color.
pub fn phase_mark(state: Phase, size: f32, c: Colors) -> El {
    let (mark, tone) = phase(Kind::Pull, state);
    draw(mark, size, tone.color(c))
}

pub fn phase(kind: Kind, phase: Phase) -> (&'static Icon, Tone) {
    match (kind, phase) {
        (Kind::Pull, Phase::Draft) => (&DRAFT, Tone::Quiet),
        (Kind::Pull, Phase::Merged) => (&MERGED, Tone::Merged),
        (Kind::Pull, Phase::Open) => (&OPEN, Tone::Good),
        (Kind::Pull, _) => (&SHUT, Tone::Bad),
        (Kind::Issue, Phase::Open | Phase::Draft) => (&DOT, Tone::Good),
        (Kind::Issue, Phase::Dropped) => (&SLASH, Tone::Quiet),
        (Kind::Issue, _) => (&PASS, Tone::Merged),
    }
}

pub fn wait(item: &Item) -> Option<(&'static Icon, Tone, String)> {
    let (mark, tone, words) = match item.wait()? {
        Wait::ChecksFailing => (&FAIL, Tone::Bad, "Checks failing"),
        Wait::Conflicts => {
            let words = format!("Conflicts with {}", item.base);
            return Some((&WARNING, Tone::Bad, words));
        }
        Wait::ChangesRequested => (&CHANGES, Tone::Bad, "Changes requested"),
        Wait::Draft => (&DRAFT, Tone::Quiet, "Draft"),
        Wait::YourReview => (&EYE, Tone::Quiet, "Your review"),
        Wait::ChecksRunning => (&WAITING, Tone::Wait, "Checks running"),
        Wait::ReviewRequired => (&EYE, Tone::Wait, "Review required"),
        Wait::Ready => (&PASS, Tone::Good, "Ready to merge"),
        Wait::Approved => (&APPROVED, Tone::Good, "Approved"),
        Wait::ChecksPassing => (&PASS, Tone::Good, "Checks passing"),
    };
    Some((mark, tone, words.into()))
}

pub fn check(state: CheckState) -> (&'static Icon, Tone) {
    match state {
        CheckState::Passed => (&PASS, Tone::Good),
        CheckState::Failed => (&FAIL, Tone::Bad),
        CheckState::Running | CheckState::Action => (&WAITING, Tone::Wait),
        CheckState::Cancelled | CheckState::Skipped | CheckState::Neutral => (&SLASH, Tone::Quiet),
    }
}

/// What a review said, for the timeline and the reviewers.
pub fn review(kind: NoteKind) -> (&'static Icon, Tone, &'static str) {
    match kind {
        NoteKind::Approved => (&APPROVED, Tone::Good, "Approved"),
        NoteKind::ChangesRequested => (&CHANGES, Tone::Bad, "Changes requested"),
        NoteKind::Dismissed => (&SLASH, Tone::Quiet, "Review dismissed"),
        NoteKind::Reviewed => (&EYE, Tone::Quiet, "Reviewed"),
        NoteKind::Comment => (&TALK, Tone::Quiet, "Commented"),
    }
}
