use super::{Brain, Result, Value, check, invalid, json};
use rustix::fs::{Mode, OFlags, openat};
use std::{fs::File, io::Read};

const MAX_DEPTH: usize = 64;
const MAX_BYTES: u64 = 8_388_608;
const KINDS: [&str; 3] = ["lines", "words", "bytes"];

#[derive(Clone, Copy)]
pub(super) enum Inputs<'a> {
    One(&'a str),
    Total(&'a str, &'a str),
    Matching(&'a str, &'a str),
}

fn valid_file(path: &str) -> Result<&str> {
    check(
        (1..=1024).contains(&path.len())
            && path.split('/').count() <= MAX_DEPTH
            && path.split('/').all(|part| {
                !part.is_empty()
                    && !part.starts_with('.')
                    && part
                        .chars()
                        .all(|c| c.is_alphanumeric() || "-._".contains(c))
            }),
        "Choose a non-hidden project text file",
    )?;
    Ok(path)
}

impl<'a> Inputs<'a> {
    pub(super) fn parse(args: &[&'a str]) -> Result<Self> {
        match args {
            [file] => Ok(Self::One(valid_file(file)?)),
            [a, "and", b] => Ok(Self::Total(valid_file(a)?, valid_file(b)?)),
            [file, "containing", term] => {
                check(
                    (1..=96).contains(&term.len())
                        && !term.starts_with('.')
                        && term
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)),
                    "Choose a literal word with letters, numbers, dots, hyphens or underscores",
                )?;
                Ok(Self::Matching(valid_file(file)?, term))
            }
            _ => Err(invalid(
                "Choose FILE, FILE and FILE, or FILE containing WORD",
            )),
        }
    }

    pub(super) fn tasks(self) -> impl Iterator<Item = Task<'a>> {
        KINDS
            .into_iter()
            .filter(move |kind| !matches!(self, Self::Matching(..)) || *kind == "lines")
            .map(move |kind| Task { kind, inputs: self })
    }

    pub(super) fn task(self, kind: &str) -> Result<Task<'a>> {
        self.tasks()
            .find(|task| task.kind == kind)
            .ok_or_else(|| invalid("Choose lines, words or bytes. Filters count lines only."))
    }
}

pub(super) struct Task<'a> {
    kind: &'static str,
    inputs: Inputs<'a>,
}

impl Task<'_> {
    pub(super) fn name(&self) -> String {
        let prefix = match self.inputs {
            Inputs::One(_) => "",
            Inputs::Matching(..) => "matching-",
            Inputs::Total(..) => "total-",
        };
        format!("count-{prefix}{}", self.kind)
    }

    pub(super) fn prompt(&self) -> String {
        let kind = self.kind;
        match self.inputs {
            Inputs::One(file) => format!("count {kind} in {file}"),
            Inputs::Total(a, b) => format!("total {kind} in {a} and {b}"),
            Inputs::Matching(file, term) => format!("count lines containing {term} in {file}"),
        }
    }

    fn count(&self, data: &str) -> Result<usize> {
        match (self.kind, self.inputs) {
            ("lines", Inputs::Matching(_, term)) => {
                Ok(data.lines().filter(|line| line.contains(term)).count())
            }
            ("lines", _) => Ok(data.lines().count()),
            ("words", _) => Ok(data.split_whitespace().count()),
            ("bytes", _) => Ok(data.len()),
            _ => Err(invalid("Unsupported count")),
        }
    }

    fn paths(&self) -> (&str, Option<&str>) {
        match self.inputs {
            Inputs::One(file) | Inputs::Matching(file, _) => (file, None),
            Inputs::Total(a, b) => (a, Some(b)),
        }
    }

    pub(super) fn answer(&self, root: &str) -> Result<usize> {
        let directory = File::open(root)?;
        let (first, second) = self.paths();
        let mut total = self.count(&read(&directory, first)?)?;
        if let Some(other) = second {
            let next = if other == first {
                total
            } else {
                self.count(&read(&directory, other)?)?
            };
            total = total
                .checked_add(next)
                .ok_or_else(|| invalid("Count overflow"))?;
        }
        Ok(total)
    }

    pub(super) fn example(&self, root: &str, provider: &str) -> Result<Value> {
        let total = self.answer(root)?;
        let (first, second) = self.paths();
        let step = |file: &str| json!({"op":self.kind, "path":file});
        let mut steps = vec![step(first)];
        if let Some(other) = second {
            steps.push(step(other));
        }
        let mut value = json!({"source":provider,"text":self.prompt(),
            "answer":total.to_string(),"steps":steps});
        if let Inputs::Matching(_, word) = self.inputs {
            value
                .as_object_mut()
                .ok_or_else(|| invalid("Invalid observation"))?
                .insert("filter".into(), json!(word));
        }
        Ok(value)
    }
}

// A file can change between validation and open. Anchor every component at its
// parent and refuse links during open, including for the final text file.
fn read(directory: &File, path: &str) -> Result<String> {
    let mut file = directory.try_clone()?;
    let mut parts = path.split('/').peekable();
    for _ in 0..MAX_DEPTH {
        let Some(part) = parts.next() else { break };
        let mut flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK;
        if parts.peek().is_some() {
            flags |= OFlags::DIRECTORY;
        }
        file = openat(&file, part, flags, Mode::empty())
            .map_err(|e| {
                if e == rustix::io::Errno::LOOP {
                    invalid("Cannot share a symlink")
                } else {
                    crate::Error::Io(e.into())
                }
            })?
            .into();
    }
    check(
        parts.peek().is_none() && file.metadata()?.is_file(),
        "Choose a regular file",
    )?;
    let mut data = String::new();
    file.take(MAX_BYTES.saturating_add(1))
        .read_to_string(&mut data)?;
    check(
        u64::try_from(data.len()).is_ok_and(|n| n <= MAX_BYTES) && !data.contains('\0'),
        "Choose a text file up to 8 MiB",
    )?;
    Ok(data)
}

pub(super) fn canonical(text: &str) -> Option<Task<'_>> {
    if text.len() > 2400 || !(text.starts_with("count ") || text.starts_with("total ")) {
        return None;
    }
    let words = text.split(' ').take(7).collect::<Vec<_>>();
    let task = match words.as_slice() {
        ["count", kind, "in", file] => Inputs::parse(&[file]).and_then(|i| i.task(kind)),
        ["total", kind, "in", a, "and", b] => {
            Inputs::parse(&[a, "and", b]).and_then(|i| i.task(kind))
        }
        ["count", "lines", "containing", word, "in", file] => {
            Inputs::parse(&[file, "containing", word]).and_then(|i| i.task("lines"))
        }
        _ => return None,
    };
    task.ok().filter(|v| v.prompt() == text)
}

pub(super) fn request_matches(asked: &str, expected: &str) -> bool {
    if canonical(asked).is_some() {
        return asked == expected;
    }
    super::ActionMatch::parse(asked).is_some_and(|item| item.request == expected)
}

pub(super) fn observation(text: &str) -> Option<Brain> {
    let intent;
    let task = if let Some(exact) = canonical(text) {
        exact
    } else {
        intent = super::ActionMatch::parse(text)?;
        canonical(&intent.request)?
    };
    Some(match task.inputs {
        Inputs::One(file) => Brain::Observe(task.kind.into(), file.into()),
        Inputs::Total(a, b) => Brain::ObserveTotal(task.kind.into(), a.into(), b.into()),
        Inputs::Matching(file, term) => Brain::ObserveMatching(file.into(), term.into()),
    })
}

pub(crate) fn may_observe(text: &str) -> bool {
    observation(text).is_some()
}

impl Brain {
    pub(super) fn teaching(&self) -> Result<Option<Task<'_>>> {
        let task = match self {
            Self::Observe(kind, file) => Inputs::parse(&[file])?.task(kind)?,
            Self::ObserveTotal(kind, a, b) => Inputs::parse(&[a, "and", b])?.task(kind)?,
            Self::ObserveMatching(file, term) => {
                Inputs::parse(&[file, "containing", term])?.task("lines")?
            }
            _ => return Ok(None),
        };
        Ok(Some(task))
    }
}

impl super::ActionRevision {
    /// Fill the reviewed file and optional literal or second file into this Action.
    /// # Errors
    /// Refuses unknown or inactive procedures and malformed or missing inputs.
    pub fn count_request(&self, file: &str, extra: Option<&str>) -> Result<String> {
        check(
            matches!(self.status.as_str(), "active" | "optimized"),
            "Verify the Action before running it",
        )?;
        if self.action.starts_with("name-") && extra.is_none() {
            return super::naming::request(&self.action, file);
        }
        let inputs = match extra {
            None => Inputs::parse(&[file])?,
            Some(word) if self.action == "count-matching-lines" => {
                Inputs::parse(&[file, "containing", word])?
            }
            Some(other) => Inputs::parse(&[file, "and", other])?,
        };
        let task = inputs
            .tasks()
            .find(|item| item.name() == self.action)
            .ok_or_else(|| invalid("Choose inputs that match this Action"))?;
        Ok(task.prompt())
    }
}
