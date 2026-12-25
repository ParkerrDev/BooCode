//! Making a prompt clear before it is sent. Filler goes on this computer at
//! once. A model then puts the rest in order, on its own and apart from the
//! thread. The person has the last word, and what they change teaches the
//! next one.
mod filler;
#[cfg(test)]
mod tests;

pub use filler::tidy;

use crate::{
    Error, Output, Result, Store, check, interface::Preset, provider, rpc::invalid, run::Request,
    switches::Switch,
};
use rusqlite::{OptionalExtension, params};
use std::{fmt::Write as _, path::PathBuf, sync::atomic::AtomicBool};

const LONGEST: usize = 60_000;
/// How the person likes prompts, in their own words.
const STYLE: usize = 8_000;
/// Edits kept, and how many of them a request carries.
const EDITS: i64 = 20;
const SHOWN: i64 = 3;

const RULES: &str = "Rewrite the prompt at the end so that a coding agent can act on it. Answer \
with the rewritten prompt and nothing else.

- Keep every request, name, number, path, limit, reason that decides something, and doubt. Where \
the person corrects themself, keep only the correction.
- Add nothing: no scope, requirement, guess, role, praise, background, advice or closing line. \
What they left open stays open.
- Cut filler, repeats, false starts and thinking aloud.
- Say what to do or what must be true afterwards, in short plain sentences, one point each. Use a \
list for several points. Use short titles only for clearly separate topics.
- Keep their language and their own words where those are clear. Copy @files, $skills, /commands, \
links and code exactly.
- Use the fewest words that keep the exact meaning: every word costs money. Never longer than \
the original.";

/// Until the person writes their own.
pub const DEFAULT_STYLE: &str = "- Compact. No fluff, no roles, no hype.
- Exact things to do, not vague ones.
- A flat list. Titles only for separate topics.";

/// One request to a model.
#[derive(Clone, Debug, Default)]
pub struct Ask {
    pub prompt: String,
    /// The version to work on further, and what to change about it.
    pub change: Option<(String, String)>,
    /// The whole text, when the prompt is one part of it.
    pub whole: Option<String>,
    pub thread: Option<i64>,
    pub with: Preset,
}

/// The files, skills, commands and links a prompt names, which must survive.
fn named(text: &str) -> Vec<&str> {
    let mut all: Vec<&str> = text
        .split_whitespace()
        .map(|w| w.trim_matches(|c: char| ",.;:!?()\"'`".contains(c)))
        .filter(|w| {
            let mut rest = w.chars();
            let first = rest.next();
            let word = rest.next().is_some_and(char::is_alphanumeric);
            (matches!(first, Some('@' | '$')) && word) || w.starts_with("https://")
        })
        .collect();
    all.dedup();
    all
}

/// What the original names and the new one does not.
#[must_use]
pub fn missing(original: &str, refined: &str) -> Vec<String> {
    named(original)
        .into_iter()
        .filter(|w| !refined.contains(w))
        .take(8)
        .map(str::to_owned)
        .collect()
}

/// The answer without what models like to put around it.
fn bare(answer: &str) -> String {
    let text = answer.trim();
    let inner = text
        .strip_prefix("```")
        .and_then(|t| t.strip_suffix("```"))
        .filter(|t| !t.contains("```"))
        .and_then(|t| t.split_once('\n'))
        .map_or(text, |(_, body)| body);
    inner
        .trim()
        .trim_start_matches("<prompt>")
        .trim_end_matches("</prompt>")
        .trim()
        .to_owned()
}

impl Store {
    fn style_file(&self) -> PathBuf {
        self.directory().join("refine.md")
    }

    /// How the person likes prompts.
    #[must_use]
    pub fn refine_style(&self) -> String {
        std::fs::read_to_string(self.style_file())
            .ok()
            .filter(|t| !t.trim().is_empty() && t.len() <= STYLE)
            .unwrap_or_else(|| DEFAULT_STYLE.into())
    }

    /// # Errors
    /// Rejects a text over 8,000 characters and a folder that cannot be
    /// written.
    pub fn set_refine_style(&self, text: &str) -> Result<()> {
        check(text.len() <= STYLE, "Keep it within 8,000 characters")?;
        let mut temp = tempfile::NamedTempFile::new_in(self.directory())?;
        std::io::Write::write_all(&mut temp, text.trim().as_bytes())?;
        temp.persist(self.style_file())
            .map_err(|e| Error::Io(e.error))?;
        Ok(())
    }

    /// The model chosen for it, when one was.
    /// # Errors
    /// Returns storage errors.
    pub fn refine_model(&self) -> Result<Option<Preset>> {
        Ok(self
            .db()?
            .query_row(
                "SELECT provider,coalesce(model,''),effort FROM refine_model WHERE id=1",
                [],
                |r| {
                    Ok(Preset {
                        provider: r.get(0)?,
                        model: r.get(1)?,
                        effort: r.get(2)?,
                    })
                },
            )
            .optional()?)
    }

    /// # Errors
    /// Returns storage errors.
    pub fn set_refine_model(&self, model: Option<&Preset>) -> Result<()> {
        self.write(|db| {
            db.execute("DELETE FROM refine_model", [])?;
            if let Some(m) = model {
                db.execute(
                    "INSERT INTO refine_model VALUES(1,?,?,?)",
                    params![m.provider, m.model, m.effort],
                )?;
            }
            Ok(())
        })
    }

    /// Remembers what the person made of a refined prompt.
    /// # Errors
    /// Returns storage errors.
    pub fn learn_refine(&self, given: &str, kept: &str) -> Result<()> {
        let (given, kept) = (given.trim(), kept.trim());
        let small = given.len() <= 6_000 && kept.len() <= 6_000;
        self.write(|db| {
            if given == kept || kept.is_empty() || !small || !Switch::RefineLearns.on(db)? {
                return Ok(());
            }
            db.execute(
                "INSERT INTO refine_edits(given,kept) VALUES(?,?)",
                [given, kept],
            )?;
            db.execute(
                "DELETE FROM refine_edits WHERE id NOT IN
                 (SELECT id FROM refine_edits ORDER BY id DESC LIMIT ?)",
                [EDITS],
            )?;
            Ok(())
        })
    }

    /// How many edits it learned from, and forgets them when asked to.
    /// # Errors
    /// Returns storage errors.
    pub fn refine_lessons(&self, forget: bool) -> Result<u32> {
        if forget {
            self.change("DELETE FROM refine_edits", [])?;
        }
        Ok(self
            .db()?
            .query_row("SELECT count(*) FROM refine_edits", [], |r| r.get(0))?)
    }

    fn refine_text(&self, ask: &Ask) -> Result<String> {
        let mut out = format!(
            "{RULES}\n\n<how-this-person-likes-prompts>\n{}\n</how-this-person-likes-prompts>",
            self.refine_style().trim()
        );
        let db = self.db()?;
        // Writing to a string cannot fail.
        if Switch::RefineLearns.on(&db)? {
            let mut edits = db.prepare(
                "SELECT given,kept FROM refine_edits
                 WHERE length(given)+length(kept)<3000 ORDER BY id DESC LIMIT ?",
            )?;
            for edit in edits.query_map([SHOWN], |r| Ok((r.get(0)?, r.get(1)?)))? {
                let (given, kept): (String, String) = edit?;
                let _ = write!(
                    out,
                    "\n\n<their-edit-of-an-earlier-one>\nYou wrote:\n{given}\n\nThey changed it \
                     to:\n{kept}\n</their-edit-of-an-earlier-one>"
                );
            }
        }
        if let Some(thread) = ask.thread {
            let mut last: Vec<(String, String)> = db
                .prepare(
                    "SELECT role,substr(body,1,2000) FROM messages WHERE thread=?
                     AND role!='error' ORDER BY id DESC LIMIT 4",
                )?
                .query_map([thread], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<rusqlite::Result<_>>()?;
            last.reverse();
            if !last.is_empty() {
                out.push_str("\n\n<conversation-so-far>\nOnly to know what words refer to.");
                for (role, body) in last {
                    let _ = write!(out, "\n{role}: {body}");
                }
                out.push_str("\n</conversation-so-far>");
            }
        }
        if let Some(whole) = &ask.whole {
            let _ = write!(
                out,
                "\n\n<whole-text>\n{}\n</whole-text>\n\nThe prompt below is one part of it. \
                 Rewrite only that part, so that it fits back in its place.",
                whole.trim()
            );
        }
        let _ = write!(out, "\n\n<prompt>\n{}\n</prompt>", ask.prompt.trim());
        if let Some((version, change)) = &ask.change {
            let _ = write!(
                out,
                "\n\n<your-last-version>\n{}\n</your-last-version>\n\nWrite the next version. The \
                 person asks: {}",
                version.trim(),
                change.trim()
            );
        }
        Ok(out)
    }

    /// Asks a model for a clearer version. Nothing is sent to any thread.
    /// # Errors
    /// Rejects an empty or a very long prompt and reports what the provider
    /// said when it did not answer.
    pub fn refine(&self, ask: &Ask, cancel: &AtomicBool) -> Result<String> {
        check(!ask.prompt.trim().is_empty(), "Write a prompt first")?;
        check(
            ask.prompt.len() <= LONGEST,
            "This is too long to refine in one go",
        )?;
        let mut profile = self.profile(&ask.with.provider)?;
        if ask.with.model.is_empty() {
            profile.apply_start();
        } else {
            profile.apply_model(&ask.with.model)?;
            if let Some(effort) = &ask.with.effort {
                profile.apply_effort(effort)?;
            }
        }
        // It only writes. Others stay in an empty folder.
        if profile.command == "claude" {
            profile.args.extend(["--tools".into(), String::new()]);
        }
        let gate = self.gate()?;
        let (text, _) = gate.outgoing(&self.refine_text(ask)?, "the prompt")?;
        let folder = tempfile::tempdir()?;
        let root = folder.path().canonicalize()?;
        let root = root
            .to_str()
            .ok_or_else(|| invalid("Invalid temporary folder"))?;
        let request = Request {
            files: None,
            link_pulls: false,
            session: crate::run::Session::New,
            control: None,
            without: crate::tools::Withheld::default(),
            lean: crate::harness::supports(&profile.command),
            reach: crate::harness::Reach::Project,
            command: None,
            delegated: false,
            profile,
            roots: vec![root.into()],
            watch: None,
            text,
            thread: 0,
            gate,
            patience: Some(180),
        };
        let mut said = None;
        let answer = provider::execute(&request, cancel, |event| {
            if let Output::Confirmed(text) = event {
                said = Some(text.to_owned());
            }
        })?;
        let refined = bare(&said.unwrap_or(answer));
        check(!refined.is_empty(), "The model answered with nothing")?;
        Ok(refined)
    }
}
