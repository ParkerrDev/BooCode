//! Running what an extension brings: in its folder, with what happened in the
//! environment, for a minute at most.
use super::{Event, Extension, Panel, View};
use crate::{Error, Result, Store, check, rpc::invalid};
use std::{
    io::{Read, Write},
    os::unix::process::CommandExt,
    path::Path,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

const LONGEST: Duration = Duration::from_mins(1);
const SAID: u64 = 1_048_576;

pub(super) fn present(program: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|path| {
        std::env::split_paths(&path)
            .take(200)
            .any(|dir| dir.join(program).is_file())
    })
}

fn read(pipe: Option<impl Read + Send + 'static>) -> std::sync::mpsc::Receiver<String> {
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut out = Vec::new();
        if let Some(pipe) = pipe {
            // What was read before an error is still worth showing.
            let _read = pipe.take(SAID).read_to_end(&mut out);
        }
        let _gone = send.send(String::from_utf8_lossy(&out).into_owned());
    });
    receive
}

fn end(child: &mut Child) {
    let group = i32::try_from(child.id())
        .ok()
        .and_then(rustix::process::Pid::from_raw);
    if let Some(group) = group {
        // It may have ended by itself.
        let _gone = rustix::process::kill_process_group(group, rustix::process::Signal::KILL);
    }
    let _reaped = child.wait();
}

fn started(command: &str, folder: &Path, variables: &[(String, String)]) -> Result<Child> {
    Ok(Command::new("sh")
        .args(["-c", command])
        .current_dir(folder)
        .envs(variables.iter().map(|(k, v)| (k, v)))
        .process_group(0)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?)
}

/// Runs a command to its end and returns what it printed.
/// # Errors
/// Returns what it said when it failed, and stops it after a minute.
pub fn shell(
    command: &str,
    folder: &Path,
    variables: &[(String, String)],
    input: Option<&str>,
) -> Result<String> {
    let mut child = started(command, folder, variables)?;
    if let Some(mut pipe) = child.stdin.take() {
        let text = input.unwrap_or_default().to_owned();
        std::thread::spawn(move || {
            // A command that does not read its input is fine.
            let _closed = pipe.write_all(text.as_bytes());
        });
    }
    let (said, wrong) = (read(child.stdout.take()), read(child.stderr.take()));
    let began = Instant::now();
    // At most a minute of 20 ms steps.
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if began.elapsed() > LONGEST {
            end(&mut child);
            return Err(invalid("It took longer than a minute"));
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    // Something it left running can hold the pipes open.
    let wait = Duration::from_millis(500);
    let said = said.recv_timeout(wait).unwrap_or_default();
    if status.success() {
        return Ok(said);
    }
    let wrong = wrong.recv_timeout(wait).unwrap_or_default();
    let why = [&wrong, &said]
        .into_iter()
        .find_map(|t| t.lines().rev().find(|l| !l.trim().is_empty()))
        .map_or_else(|| format!("It ended with {status}"), str::to_owned);
    Err(Error::Invalid(why.chars().take(400).collect()))
}

/// Lets something run in the background. What it says goes to its note.
pub fn fire_and_forget(work: impl FnOnce() + Send + 'static) {
    std::thread::spawn(work);
}

impl Store {
    /// What happened, for the commands that hear of it.
    fn scene(&self, thread: Option<i64>) -> Result<Vec<(String, String)>> {
        let Some(id) = thread else {
            return Ok(Vec::new());
        };
        let at = self.thread_by_id(id)?;
        let roots = Self::roots(&self.db()?, at.project)?;
        Ok(vec![
            ("BOOCODE_THREAD".into(), id.to_string()),
            ("BOOCODE_TITLE".into(), at.title),
            ("BOOCODE_PROVIDER".into(), at.provider),
            (
                "BOOCODE_PROJECT".into(),
                roots.into_iter().next().unwrap_or_default(),
            ),
        ])
    }

    /// Runs one command of an extension now.
    /// # Errors
    /// Returns what it said when it failed.
    pub fn run_extension(
        &self,
        extension: &Extension,
        command: &str,
        thread: Option<i64>,
        input: Option<&str>,
    ) -> Result<String> {
        check(extension.active, "Turn the extension on first")?;
        let mut variables = extension.variables();
        variables.extend(self.scene(thread)?);
        std::fs::create_dir_all(extension.folder.join("data"))?;
        shell(command, &extension.folder, &variables, input)
    }

    /// Tells every extension that listens. Returns at once.
    pub fn fire(&self, event: Event, thread: Option<i64>) {
        // Nobody listens on most computers, so look before starting anything.
        let Ok(all) = self.extensions() else { return };
        for extension in all.into_iter().filter(|e| e.active) {
            let Some(command) = extension.manifest.on.get(&event).cloned() else {
                continue;
            };
            let Ok(scene) = self.scene(thread) else {
                continue;
            };
            let mut variables = extension.variables();
            variables.push(("BOOCODE_EVENT".into(), event.name().into()));
            variables.extend(scene);
            let key = format!("event:{}:{}", extension.id, event.name());
            let store = Store::at(self.directory());
            fire_and_forget(move || {
                let data = std::fs::create_dir_all(extension.folder.join("data"));
                let said = data
                    .map_err(Error::from)
                    .and_then(|()| shell(&command, &extension.folder, &variables, None));
                let note = match said {
                    Ok(_) => String::new(),
                    Err(error) => format!("Failed: {error}"),
                };
                if let Ok(store) = store {
                    // The note is only a help for the person.
                    let _noted = store.note_routine(&key, &note);
                }
            });
        }
    }

    /// Passes a prompt through every extension that changes it.
    /// # Errors
    /// One that ends with an error holds the prompt back and says why.
    pub fn before_send(&self, thread: Option<i64>, prompt: &str) -> Result<String> {
        let mut text = prompt.to_owned();
        for extension in self.extensions()?.into_iter().filter(|e| e.active) {
            let Some(command) = &extension.manifest.before_send else {
                continue;
            };
            let said = self
                .run_extension(&extension, command, thread, Some(&text))
                .map_err(|e| Error::Invalid(format!("{}: {e}", extension.manifest.name)))?;
            if !said.trim().is_empty() {
                said.trim_end().clone_into(&mut text);
            }
        }
        crate::validate_body(&text)?;
        Ok(text)
    }

    /// Fills a panel.
    /// # Errors
    /// Reports a command that failed and rows that cannot be read.
    pub fn view(&self, id: &str, panel: &Panel, thread: Option<i64>) -> Result<View> {
        let extension = self.extension(id)?;
        View::read(&self.run_extension(&extension, &panel.run, thread, None)?)
    }

    /// The last failure of each event of an extension.
    /// # Errors
    /// Returns storage errors.
    pub fn extension_failures(&self, id: &str) -> Result<Vec<String>> {
        let db = self.db()?;
        let mut all = db.prepare(
            "SELECT note FROM routine_runs WHERE note LIKE 'Failed:%'
             AND (name GLOB ?1 OR name GLOB ?2) ORDER BY at DESC LIMIT 5",
        )?;
        Ok(all
            .query_map(
                [format!("event:{id}:*"), format!("extension:{id}:*")],
                |r| r.get(0),
            )?
            .collect::<rusqlite::Result<_>>()?)
    }
}
