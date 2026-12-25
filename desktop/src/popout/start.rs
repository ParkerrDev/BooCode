//! Starts the terminal app in a window of its own and waits until it is there.
use omarchycode::{Store, seat::Place};
use std::{
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

const PROGRAM: &str = "omarchycode-terminal";
/// A terminal that is up takes its seat well within this.
const PATIENCE: Duration = Duration::from_secs(15);
/// A launcher that ended well may have asked a running terminal for a window.
const AFTER: Duration = Duration::from_secs(5);
const STEP: Duration = Duration::from_millis(40);
/// Looks at the seat in `PATIENCE`, with room for slow ones.
const LOOKS: u32 = 1000;

/// What the terminal app is told to show.
pub fn arguments(place: Place, beside: Option<i64>) -> Vec<String> {
    let mut words = match place {
        Place::Thread(id) => vec![id.to_string()],
        Place::Usage => vec!["--page".into(), "usage".into()],
        Place::Changes => vec!["--page".into(), "changes".into()],
    };
    if !matches!(place, Place::Thread(_)) {
        words.extend(beside.map(|id| id.to_string()));
    }
    words.push("--from-desktop".into());
    words
}

/// The terminal app beside this one, or the one on PATH.
fn program() -> Option<PathBuf> {
    let here = std::env::current_exe()
        .ok()
        .and_then(|p| p.canonicalize().ok());
    let beside = here.map(|p| p.with_file_name(PROGRAM));
    let path = std::env::var_os("PATH").unwrap_or_default();
    let listed = std::env::split_paths(&path).map(|dir| dir.join(PROGRAM));
    beside
        .into_iter()
        .chain(listed)
        .take(256)
        .find(|p| p.is_file())
}

/// A terminal may be a window of one that runs already, which does not have
/// this app's surroundings. What matters is said on the command line.
fn words(program: &Path, args: &[String]) -> Result<Vec<String>, String> {
    let text = |path: &Path| {
        let path = path.to_str().map(str::to_owned);
        path.ok_or_else(|| "The folder of the app needs a plain name.".to_owned())
    };
    let mut words = Vec::new();
    if let Some(home) = std::env::var_os("TASTO_HOME") {
        words.extend([
            "env".into(),
            format!("TASTO_HOME={}", text(Path::new(&home))?),
        ]);
    }
    words.push(text(program)?);
    words.extend_from_slice(args);
    Ok(words)
}

/// macOS opens a `.command` file in the terminal the person prefers.
fn script(folder: &Path, words: &[String]) -> std::io::Result<PathBuf> {
    use std::{io::Write, os::unix::fs::PermissionsExt};
    let quoted: Vec<String> = words
        .iter()
        .map(|w| format!("'{}'", w.replace('\'', r"'\''")))
        .collect();
    let mut file = tempfile::Builder::new()
        .prefix("open-")
        .suffix(".command")
        .tempfile_in(folder)?;
    let line = quoted.join(" ");
    write!(file, "#!/bin/sh\nrm -f -- \"$0\"\nclear\nexec {line}\n")?;
    let private = std::fs::Permissions::from_mode(0o700);
    file.as_file().set_permissions(private)?;
    let (_, path) = file.keep().map_err(|e| e.error)?;
    Ok(path)
}

/// The program that opens a window, and what it is told.
fn window(store: &Store, args: &[String]) -> Result<Vec<String>, String> {
    let program = program().ok_or("The terminal app is missing. Install BooCode again.")?;
    let mut words = words(&program, args)?;
    if cfg!(target_os = "macos") {
        let folder = store.seats().map_err(|e| e.to_string())?;
        let file = script(&folder, &words).map_err(|e| e.to_string())?;
        return Ok(vec!["open".into(), file.to_string_lossy().into_owned()]);
    }
    words.insert(0, "xdg-terminal-exec".into());
    Ok(words)
}

fn spawn(store: &Store, stand_in: Option<&[String]>, args: &[String]) -> Result<Child, String> {
    let line = match stand_in {
        Some(own) => own.iter().chain(args).cloned().collect(),
        None => window(store, args)?,
    };
    let (name, rest) = line.split_first().ok_or("No terminal to open.")?;
    Command::new(name)
        .args(rest)
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => format!("No terminal to open. {name} is missing."),
            _ => format!("No terminal opened. {e}"),
        })
}

/// Waits until the terminal app has its seat.
fn arrives(store: &Store, place: Place, child: &mut Child) -> Result<(), String> {
    let began = Instant::now();
    let mut patience = PATIENCE;
    let mut ended = false;
    for _ in 0..LOOKS {
        if store.seated().is_ok_and(|all| all.contains(&place)) {
            return Ok(());
        }
        if !ended && let Ok(Some(status)) = child.try_wait() {
            if !status.success() {
                return Err("The terminal closed again at once.".into());
            }
            ended = true;
            patience = began.elapsed().saturating_add(AFTER).min(PATIENCE);
        }
        if began.elapsed() > patience {
            break;
        }
        std::thread::sleep(STEP);
    }
    Err("The terminal did not start BooCode.".into())
}

/// Opens the window. Once this says it is there, it has what was handed over.
/// Otherwise nothing has changed.
pub fn open(
    store: &Store,
    (place, beside): (Place, Option<i64>),
    stand_in: Option<&[String]>,
) -> Result<(), String> {
    let started = spawn(store, stand_in, &arguments(place, beside)).and_then(|mut child| {
        let there = arrives(store, place, &mut child);
        // Whoever ends first, nobody is left behind as a zombie.
        let _reaper = std::thread::Builder::new().spawn(move || child.wait());
        there
    });
    let (Err(error), Place::Thread(id)) = (&started, place) else {
        return started;
    };
    match store.take_back(id) {
        Ok(true) => started,
        // It came up at the last moment and has the draft.
        Ok(false) => Ok(()),
        Err(e) => Err(format!("{error} {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_command_line_is_the_one_the_terminal_app_reads() {
        let line = |place, beside| arguments(place, beside).join(" ");
        assert_eq!(line(Place::Thread(7), Some(7)), "7 --from-desktop");
        assert_eq!(line(Place::Usage, None), "--page usage --from-desktop");
        assert_eq!(
            line(Place::Changes, Some(7)),
            "--page changes 7 --from-desktop"
        );
    }

    #[test]
    fn the_script_for_macos_runs_the_words_as_they_are_and_leaves_nothing() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let out = dir.path().join("it's here");
        let words = ["touch".to_owned(), out.to_string_lossy().into_owned()];
        let path = script(dir.path(), &words)?;
        assert!(
            Command::new(&path)
                .env("TERM", "dumb")
                .stdout(Stdio::null())
                .status()?
                .success()
        );
        assert!(out.exists() && !path.exists());
        Ok(())
    }
}
