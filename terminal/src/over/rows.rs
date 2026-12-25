//! The boxes that are the same for everyone, and the keys of the whole app.
use super::{Row, Sheet};
use crate::{
    act::{Act, Over, Waiting},
    model::{Card, Focus, Page, PaneKey},
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use omarchycode::{Reach, threads::Wake};

/// The names the desktop app has for how far an agent may go.
pub fn access_name(reach: Reach) -> &'static str {
    match reach {
        Reach::Project => "Project only",
        Reach::Computer => "Full access",
        Reach::Sudo => "Sudo access",
    }
}

/// How far the agent may go. The act carries `project`, `computer` or `sudo`.
pub fn access(now: Reach) -> Sheet {
    let level = |reach, word: &str, about: &str| {
        Row::new(access_name(reach), Act::Access(word.to_owned()))
            .detail(about)
            .on(reach == now)
    };
    let rows = vec![
        level(Reach::Project, "project", "Only the project's files."),
        level(
            Reach::Computer,
            "computer",
            "Asks before each sudo command.",
        ),
        level(Reach::Sudo, "sudo", "Runs sudo without asking."),
    ];
    Sheet::new(Over::Access, rows)
}

/// When a thread comes back. `now` is in Unix seconds and `offset` is this
/// computer's distance from UTC. The act carries Unix seconds, or nothing for
/// a thread that sleeps until it is woken.
pub fn snooze(thread: i64, now: i64, offset: i64) -> Sheet {
    let rows = Wake::choices(now, offset).into_iter().map(|wake| {
        let until = wake.at.map_or_else(String::new, |at| at.to_string());
        let hint = wake.at.map(|at| clock(now, at, offset));
        Row::new(wake.label, Act::Snooze { thread, until }).hint(hint.unwrap_or_default())
    });
    Sheet::new(Over::Snooze { thread }, rows.collect())
}

/// `18:00` today, `Thu 09:00` on another day.
fn clock(now: i64, at: i64, offset: i64) -> String {
    const DAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
    let local = at.saturating_add(offset);
    let day = local.div_euclid(86_400);
    let minutes = local.rem_euclid(86_400).div_euclid(60);
    let time = format!(
        "{:02}:{:02}",
        minutes.div_euclid(60),
        minutes.rem_euclid(60)
    );
    if day == now.saturating_add(offset).div_euclid(86_400) {
        return time;
    }
    // Day zero was a Thursday.
    let name = usize::try_from(day.rem_euclid(7)).ok();
    let name = name.and_then(|n| DAYS.get(n)).copied().unwrap_or_default();
    format!("{name} {time}")
}

pub fn rename(thread: i64, title: &str) -> Sheet {
    let mut sheet = Sheet::new(Over::Rename { thread }, Vec::new());
    let _short = super::paste(&mut sheet, title);
    sheet
}

/// The messages that wait. Enter takes one back into the box. `doubts` says of
/// each why it may be on another computer already, or nothing.
pub fn queue(waiting: &[String], doubts: &[String]) -> Sheet {
    let rows = waiting.iter().enumerate().map(|(at, words)| {
        let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
        let what = Waiting::Edit;
        let row = Row::new(words, Act::Queued { at, what });
        row.detail(doubts.get(at).cloned().unwrap_or_default())
            .hint(format!("{}", at.saturating_add(1)))
    });
    Sheet::new(Over::Queue, rows.collect())
}

/// What a right click offers: on a message with its number, its words and
/// whether the person wrote it, or else on a thread.
pub fn menu(card: &Card, message: Option<(i64, &str, bool)>) -> Sheet {
    let thread = card.id;
    let kind = Over::Menu {
        thread,
        message: message.map(|(id, _, _)| id),
    };
    if let Some((id, words, own)) = message {
        let mut rows = vec![
            Row::new("Copy message", Act::Copy(words.to_owned())),
            Row::new("Quote in your message", Act::Quote(words.to_owned())),
        ];
        if own {
            rows.push(Row::new("Use again", Act::Reuse { message: id }));
        }
        let act = Act::Fork {
            thread,
            message: id,
        };
        rows.push(Row::new("Fork from here", act));
        return Sheet::new(kind, rows);
    }
    let open = |beside| Act::Open { thread, beside };
    let pin = if card.pinned { "Unpin" } else { "Pin" };
    let settle = if card.settled { "Un-settle" } else { "Settle" };
    let rows = vec![
        Row::new("Open", open(false)),
        Row::new("Open beside this one", open(true)),
        Row::new("Show in the app", Act::ToDesktop(thread)),
        Row::new("Rename", Act::Over(Over::Rename { thread })),
        Row::new(pin, Act::Pin(thread)),
        Row::new(settle, Act::Settle(thread)),
        Row::new("Snooze", Act::Over(Over::Snooze { thread })),
        Row::new("Mark unread", Act::Unread(thread)),
        Row::new("Archive", Act::Archive(thread)),
    ];
    Sheet::new(kind, rows)
}

fn row(label: &str, key: &str, act: Act) -> Row {
    Row::new(label, act).hint(key)
}

fn over(label: &str, key: &str, over: Over) -> Row {
    row(label, key, Act::Over(over))
}

/// What concerns the message and the agent of the pane in use.
fn work() -> Vec<Row> {
    let agents = |delegate| Over::Agents { delegate };
    vec![
        row("New thread", "ctrl+n", Act::New { project: None }),
        over("New thread beside this one", "ctrl+\\", agents(false)),
        over("Hand work to another agent", "alt+t", agents(true)),
        over("Change model", "ctrl+l", Over::Models),
        over("Change effort", "alt+e", Over::Efforts),
        over("Change access", "alt+p", Over::Access),
        over("Choose a project", "", Over::Projects),
        over("Choose a computer", "", Over::Computers),
        over("Attach a file", "ctrl+t", Over::Attach),
        over("Use a saved prompt", "alt+r", Over::Prompts),
        over("Queued messages", "alt+q", Over::Queue),
        row("Stop the agent and send now", "alt+g", Act::Now),
        row("Stop the agent", "", Act::Stop),
        row("Hold or release the queue", "alt+h", Act::Hold),
        over("Edit or find a message", "ctrl+f", Over::Messages),
        row("Take the last turn back", "", Act::Rewind),
        over("Working folder", "alt+c", Over::Folders),
        over("Saved versions of files", "alt+v", Over::Versions),
    ]
}

/// What concerns the screen.
fn view(pane: PaneKey) -> Vec<Row> {
    vec![
        row("Changes", "ctrl+g", Act::Page(Page::Changes)),
        row("Usage", "alt+s", Act::Page(Page::Usage)),
        row("Fold or unfold all work", "ctrl+o", Act::FoldAll),
        row("Show or hide the threads", "ctrl+b", Act::ToggleRail),
        row("Show or hide the panel", "ctrl+r", Act::ToggleAside),
        row("Keys to the threads", "f7", Act::Focus(Focus::Rail)),
        row("Keys to the panel", "f8", Act::Focus(Focus::Aside)),
        row(
            "Keys to the conversation",
            "ctrl+↑",
            Act::Focus(Focus::Stream),
        ),
        row("Keys to the message", "ctrl+↓", Act::Focus(Focus::Write)),
        row("Previous thread", "alt+↑", Act::Step { back: true }),
        row("Next thread", "alt+↓", Act::Step { back: false }),
        row("Next pane", "f6", Act::NextPane),
        row("Zoom the pane", "alt+z", Act::Zoom),
        row("Close the pane", "alt+w", Act::ClosePane(pane)),
    ]
}

fn own(thread: i64) -> Vec<Row> {
    let message = None;
    vec![
        row("Settle the thread", "ctrl+s", Act::Settle(thread)),
        over("Snooze the thread", "", Over::Snooze { thread }),
        over("Rename the thread", "f2", Over::Rename { thread }),
        over(
            "Branches of the thread",
            "alt+l",
            Over::Branches { after: 0 },
        ),
        over(
            "More about the thread",
            "alt+m",
            Over::Menu { thread, message },
        ),
        row("Archive the thread", "", Act::Archive(thread)),
        row("Show in the app", "alt+o", Act::ToDesktop(thread)),
    ]
}

/// What can be done from anywhere, with its key. The palette shows these after
/// the threads and `shortcut` listens to them, so what is shown is true.
pub fn commands(thread: Option<i64>, pane: PaneKey) -> Vec<Row> {
    let mut rows = work();
    rows.extend(view(pane));
    rows.extend(thread.into_iter().flat_map(own));
    rows.extend([
        row("Read everything again", "f5", Act::Reload),
        over("Settings", "", Over::Settings),
        over("Keys", "f1", Over::Keys),
        row("Quit", "ctrl+q", Act::Quit),
    ]);
    rows
}

/// What a key does from anywhere. `app` asks the part in use first.
pub fn shortcut(key: KeyEvent, thread: Option<i64>, pane: PaneKey) -> Option<Act> {
    let name = name_of(key)?;
    if name == "ctrl+k" || name == "ctrl+p" {
        return Some(Act::Over(Over::Palette));
    }
    let rows = commands(thread, pane);
    rows.into_iter().find(|row| row.hint == name).map(|r| r.act)
}

fn name_of(key: KeyEvent) -> Option<String> {
    let own = match key.code {
        // An older terminal sends this for ctrl and a backslash.
        KeyCode::Char('4') if key.modifiers == KeyModifiers::CONTROL => "\\".to_owned(),
        KeyCode::Char(c) => c.to_lowercase().to_string(),
        KeyCode::Up => "↑".to_owned(),
        KeyCode::Down => "↓".to_owned(),
        KeyCode::F(n) => format!("f{n}"),
        _ => return None,
    };
    let holds = |one| key.modifiers.contains(one);
    let front = match (holds(KeyModifiers::CONTROL), holds(KeyModifiers::ALT)) {
        (true, false) => "ctrl+",
        (false, true) => "alt+",
        (false, false) if matches!(key.code, KeyCode::F(_)) => "",
        _ => return None,
    };
    Some(format!("{front}{own}"))
}

type Fixed = &'static [(&'static str, &'static str)];

const WRITING: Fixed = &[
    ("Send, or queue", "enter  tab"),
    ("New line", "shift+enter"),
    ("File, skill, command", "@  $  /"),
    ("Your last message", "↑"),
    ("Select", "shift+arrows"),
    ("Select all", "alt+a"),
    ("Copy, cut", "ctrl+c  ctrl+x"),
    ("Undo, redo", "ctrl+z  ctrl+y"),
    ("Line start, end", "ctrl+a  ctrl+e"),
    ("Delete a word", "ctrl+w"),
    ("Cut before/after", "ctrl+u  alt+k"),
    ("Stop the agent", "esc esc"),
];

const READING: Fixed = &[
    ("Scroll", "pgup  pgdn"),
    ("Back to the newest", "ctrl+end"),
    ("More about a message", "right click"),
];

const PANES: Fixed = &[
    ("Go to a pane", "alt+1 .. 4"),
    ("Size the pane", "ctrl+alt+arrows"),
    ("Even panes", "alt+0"),
];

/// These work on the chosen row of a box.
const LISTS: Fixed = &[
    ("Open beside", "alt+enter"),
    ("Copy a link to the thread", "alt+x"),
    ("Undo, redo an edit", "alt+u  alt+y"),
];

/// Every key and what it does. The ones that work from anywhere can be chosen.
pub fn keys(thread: Option<i64>, pane: PaneKey) -> Sheet {
    let fixed = |group: &'static str, rows: Fixed| -> Vec<Row> {
        let one =
            |(label, key): &(&str, &str)| Row::new(*label, Act::Redraw).hint(*key).group(group);
        rows.iter().map(one).collect()
    };
    let mut rows = fixed("Writing", WRITING);
    let search = Row::new("Search everything", Act::Over(Over::Palette));
    rows.push(search.hint("ctrl+k").group("Anywhere"));
    let all = commands(thread, pane).into_iter();
    rows.extend(
        all.filter(|r| !r.hint.is_empty())
            .map(|r| r.group("Anywhere")),
    );
    rows.extend(fixed("Panes", PANES));
    rows.extend(fixed("Reading", READING));
    rows.extend(fixed("In a list", LISTS));
    Sheet::new(Over::Keys, rows)
}
