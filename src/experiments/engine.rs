use super::{
    Arm, Report, Result, check, invalid, race,
    suite::{Case, FINAL, SEARCH},
};
use crate::{Error, Store, upstream::agent::inference};
use serde_json::{Value, json};
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

#[derive(Clone, Debug, Default)]
pub struct Progress {
    pub calls: u32,
    pub cap: u32,
    pub step: String,
}

#[must_use]
pub fn call_limit(epochs: u8) -> u32 {
    10u32.saturating_add(u32::from(epochs).saturating_mul(10))
}

struct Engine<'a, F> {
    progress: F,
    cancel: &'a AtomicBool,
    run: Report,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Suggestions {
    proposals: [String; 2],
}

fn add(current: Option<u64>, count: Option<u64>) -> Option<u64> {
    current?.checked_add(count?)
}

fn note_ok(note: &str) -> bool {
    (12..=600).contains(&note.len())
        && !note.chars().any(char::is_control)
        && !note.contains(['<', '>', '{', '}', '`'])
}

impl<F: FnMut(Progress)> Engine<'_, F> {
    async fn ask(&mut self, prompt: &str, step: String) -> Result<(String, Option<u64>)> {
        check(
            self.run.calls < self.run.call_limit,
            "Experiment request limit reached",
        )?;
        if self.cancel.load(Ordering::Acquire) {
            return Err(Error::Stopped);
        }
        self.run.calls = self.run.calls.saturating_add(1);
        (self.progress)(Progress {
            calls: self.run.calls,
            cap: self.run.call_limit,
            step,
        });
        let body = json!({"model":self.run.model,"temperature":0.0,"stream":false,
            "max_tokens":700,"chat_template_kwargs":{"enable_thinking":false},
            "response_format":{"type":"json_object"},"messages":[{"role":"user","content":prompt}]});
        let result = tokio::select! {
            result=inference("chat/completions",Some(&body))=>result?,
            ()=stop(self.cancel)=>return Err(Error::Stopped),
        };
        let tokens = result
            .pointer("/usage/total_tokens")
            .and_then(Value::as_u64);
        self.run.tokens = add(self.run.tokens, tokens);
        let text = result
            .pointer("/choices/0/message/content")
            .and_then(Value::as_str)
            .filter(|s| s.len() <= 32_768)
            .ok_or_else(|| invalid("No usable local model response"))?;
        Ok((text.into(), tokens))
    }

    async fn evaluate(&mut self, id: &str, instruction: &str, cases: &[Case]) -> Result<Arm> {
        let start = Instant::now();
        let mut cells = Vec::new();
        let mut tokens = Some(0);
        for case in cases.iter().take(3) {
            let (reply, cost) = self
                .ask(&case.prompt(instruction), format!("{id} · {}", case.0))
                .await?;
            tokens = add(tokens, cost);
            cells.push(case.score(&reply));
        }
        Ok(Arm {
            id: id.into(),
            instruction: instruction.into(),
            cells,
            tokens,
            elapsed_ms: u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX),
        })
    }

    async fn propose(&mut self, parent: &Arm, epoch: u8) -> Result<[String; 2]> {
        let prompt = format!(
            "Improve the organize-threads skill for naming and grouping chats. Return only a JSON object with key proposals containing exactly two DISTINCT strings. First give a concise rule for ticket preservation. Then a separate alternative for grouping by subject. Use letters, spaces, commas and periods only. Each rule is a full replacement for the previous guidance. Use English and one paragraph of 12 to 600 bytes each. Be specific. No tools, examples, markup, code or data from the tasks. Current guidance and development results follow.\n{}",
            serde_json::to_string(parent)?
        );
        let (reply, _) = self
            .ask(&prompt, format!("Proposing changes · round {epoch}"))
            .await?;
        let Suggestions { proposals: [a, b] } = serde_json::from_str(&reply)
            .map_err(|_| invalid("The local proposer did not supply two naming rules"))?;
        let (a, b) = (a.trim(), b.trim());
        check(
            note_ok(a)
                && note_ok(b)
                && a != b
                && a != parent.instruction
                && b != parent.instruction,
            "Expected two different single-paragraph rules",
        )?;
        Ok([a.to_owned(), b.to_owned()])
    }

    async fn climb(mut self, base: &str, epochs: u8) -> Result<Report> {
        let mut incumbent = self.evaluate("base", base, &SEARCH).await?;
        let repeat = self.evaluate("base-repeat", base, &SEARCH).await?;
        self.run.arms.extend([incumbent.clone(), repeat]);
        for epoch in 1..=epochs {
            let [one, two] = self.propose(&incumbent, epoch).await?;
            for (slot, rule) in [
                ("control", &incumbent.instruction),
                ("a1", &one),
                ("a2", &two),
            ] {
                let arm = self
                    .evaluate(&format!("e{epoch}-{slot}"), rule, &SEARCH)
                    .await?;
                self.run.arms.push(arm);
            }
            self.run.epochs = epoch;
            if let Some(id) = race::select(&self.run)?.winner {
                incumbent = self
                    .run
                    .arm(&id)
                    .ok_or_else(|| invalid("Missing leader"))?
                    .clone();
            }
        }
        if incumbent.id != "base" {
            let reference = self.evaluate("base", base, &FINAL).await?;
            let last = self
                .evaluate(&incumbent.id, &incumbent.instruction, &FINAL)
                .await?;
            self.run.held_out.extend([reference, last]);
        }
        Ok(self.run)
    }
}

async fn stop(cancel: &AtomicBool) {
    for _ in 0..1800 {
        if cancel.load(Ordering::Acquire) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

pub(super) fn validate(run: &Report) -> Result<()> {
    check(
        run.target == "organize-threads"
            && run.call_limit == call_limit(run.epochs)
            && run.calls <= run.call_limit
            && run.calls
                == run
                    .call_limit
                    .saturating_sub(if run.held_out.is_empty() { 4 } else { 0 }),
        "Unrecognized experiment budget",
    )?;
    let mut current = run.arm("base").ok_or_else(|| invalid("Missing baseline"))?;
    check(
        run.arm("base-repeat")
            .is_some_and(|a| a.instruction == current.instruction),
        "Baseline changed",
    )?;
    for (arms, set) in [(&run.arms, &SEARCH[..]), (&run.held_out, &FINAL[..])] {
        for arm in arms.iter().take(16) {
            check(
                arm.cells.len() == set.len()
                    && arm
                        .cells
                        .iter()
                        .zip(set)
                        .all(|(c, q)| c.case == q.0 && c.total == 12)
                    && (arm.instruction.is_empty() || note_ok(&arm.instruction)),
                "Invalid experiment rows",
            )?;
        }
    }
    for (i, id) in run.replay()?.development.iter().enumerate().take(3) {
        let epoch = i.saturating_add(1);
        check(
            run.arm(&format!("e{epoch}-control"))
                .is_some_and(|a| a.instruction == current.instruction),
            "Experiment control was changed",
        )?;
        if let Some(id) = id {
            current = run.arm(id).ok_or_else(|| invalid("Missing leader"))?;
        }
    }
    Ok(())
}

async fn local_model(cancel: &AtomicBool) -> Result<String> {
    let models = tokio::select! {
        v=inference("models",None)=>v?,
        ()=stop(cancel)=>return Err(Error::Stopped),
    };
    models
        .pointer("/data/0/id")
        .and_then(Value::as_str)
        .filter(|v| !v.is_empty() && v.len() <= 128 && !v.chars().any(char::is_control))
        .map(str::to_owned)
        .ok_or_else(|| invalid("No local model on port 8082"))
}

impl Store {
    /// Run a bounded local experiment with synthetic inputs. Nothing is applied here.
    /// # Errors
    /// Reports unavailable inference, cancellation, invalid model output or a storage error.
    pub fn run_experiment(
        &self,
        epochs: u8,
        cancel: &AtomicBool,
        progress: impl FnMut(Progress),
    ) -> Result<super::Record> {
        check((1..=3).contains(&epochs), "Choose one, two or three rounds")?;
        if cancel.load(Ordering::Acquire) {
            return Err(Error::Stopped);
        }
        let revision = super::active(&self.db()?)?;
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let model = runtime.block_on(local_model(cancel))?;
        let started = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let engine = Engine {
            progress,
            cancel,
            run: Report {
                target: "organize-threads".into(),
                model,
                skill: super::storage::skill(),
                version: revision.id,
                epochs: 0,
                calls: 0,
                call_limit: call_limit(epochs),
                tokens: Some(0),
                started: i64::try_from(started).unwrap_or_default(),
                arms: Vec::new(),
                held_out: Vec::new(),
            },
        };
        let run = runtime.block_on(engine.climb(&revision.instructions, epochs))?;
        if cancel.load(Ordering::Acquire) {
            return Err(Error::Stopped);
        }
        self.save_experiment(&run)
    }
}
