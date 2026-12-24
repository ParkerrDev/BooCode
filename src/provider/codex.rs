mod activity;
mod pace;
use crate::{Output, Result, check, rpc::invalid, run::Request, turn::Watch};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdin},
};

pub(super) fn active(req: &Request) -> bool {
    if req.profile.command != "codex" || req.watch.is_none() {
        return false;
    }
    let [exec, skip, sandbox, write, rest @ ..] = req.profile.args.as_slice() else {
        return false;
    };
    exec == "exec"
        && skip == "--skip-git-repo-check"
        && sandbox == "--sandbox"
        && write == "workspace-write"
        && known_options(rest)
}

/// The options this app adds itself: a model, then reasoning effort and service tier.
fn known_options(rest: &[String]) -> bool {
    let rest = match rest {
        [flag, _, tail @ ..] if flag == "--model" => tail,
        other => other,
    };
    let Some((end, pairs)) = rest.split_last() else {
        return false;
    };
    end == "-"
        && pairs.len() <= 4
        && pairs.chunks(2).all(|pair| {
            matches!(pair, [flag, value] if flag == "-c"
                && (value.starts_with("model_reasoning_effort=") || value.starts_with("service_tier=")))
        })
}

fn setting<'a>(req: &'a Request, key: &str) -> Option<&'a str> {
    req.profile
        .args
        .iter()
        .find_map(|a| a.strip_prefix(key))
        .map(|s| s.trim_matches('"'))
}

async fn send(input: &mut ChildStdin, body: Value) -> Result<()> {
    input.write_all(format!("{body}\n").as_bytes()).await?;
    Ok(())
}

fn field<'a>(v: &'a Value, key: &str) -> Result<&'a str> {
    v.pointer(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| invalid("Missing Codex event field"))
}

fn requested_model(req: &Request) -> Option<&str> {
    let args = &req.profile.args;
    args.iter()
        .position(|a| a == "--model")
        .and_then(|i| args.get(i.saturating_add(1)))
        .map(String::as_str)
}

/// Codex's setting that gives its model a list of steps.
const PLAN_SETTING: &str = "tools.update_plan.enabled";

/// The number of the request that lists the session's hooks.
const HOOKS: u64 = 4;

fn start(req: &Request, trust: Option<Value>, plan: bool) -> Value {
    let model = requested_model(req);
    let mut config = if req.lean {
        crate::harness::codex_overrides()
    } else {
        json!({})
    };
    if req.lean
        && let (Some(control), Some(map)) = (&req.control, config.as_object_mut())
    {
        map.insert("mcp_servers".into(), control.codex_thread());
    }
    // Newer models have no list of steps until it is asked for.
    if plan && let Some(map) = config.as_object_mut() {
        map.insert(PLAN_SETTING.into(), json!(true));
    }
    if req.roots.len() > 1
        && let Some(map) = config.as_object_mut()
    {
        map.insert(
            "sandbox_workspace_write.writable_roots".into(),
            json!(req.roots),
        );
    }
    if let (Some(trust), Some(map)) = (trust, config.as_object_mut()) {
        map.insert("hooks.state".into(), trust);
    }
    let config = config
        .as_object()
        .is_some_and(|m| !m.is_empty())
        .then_some(config);
    json!({"id":2,"method":"thread/start","params":{"cwd":req.roots.first(),"ephemeral":true,
        "sandbox":if req.reach.free() {"danger-full-access"} else {"workspace-write"},"approvalPolicy":"never","model":model,"config":config}})
}

/// Whether the agent's own list of steps is shown.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Plan {
    #[default]
    Hidden,
    Asked,
    /// Shown, but this Codex does not know the setting that asks for it.
    Refused,
}

#[derive(Default)]
struct Session {
    thread: String,
    turn: String,
    answer: String,
    waiting: Option<(u32, String)>,
    next: u32,
    rejected: bool,
    measured: bool,
    model: Option<String>,
    total: Option<crate::statistics::Tokens>,
    checks: crate::github::created::Checks,
    pace: pace::Pace,
    plan: Plan,
    /// Our hooks, as this Codex trusts them.
    trust: Option<Value>,
}

impl Session {
    async fn steer(&mut self, watch: &Watch, stdin: &mut ChildStdin) -> Result<()> {
        if self.turn.is_empty() || self.rejected || self.waiting.is_some() {
            return Ok(());
        }
        let Some((key, event)) = watch.next_alert()? else {
            return Ok(());
        };
        let id = self.next.saturating_add(10);
        self.next = id;
        send(
            stdin,
            json!({"id":id,"method":"turn/steer","params":{
            "threadId":self.thread,"expectedTurnId":self.turn,
            "input":[{"type":"text","text":event}]}}),
        )
        .await?;
        self.waiting = Some((id, key));
        Ok(())
    }

    fn inputs(req: &Request, text: &str) -> Vec<Value> {
        let mut items = vec![json!({"type":"text","text":text})];
        if let Some(files) = &req.files {
            items.extend(
                files
                    .images()
                    .map(|path| json!({"type":"localImage","path":path})),
            );
        }
        items
    }

    /// The thread is there: start its turn.
    async fn opened(
        &mut self,
        req: &Request,
        data: &Value,
        input: &str,
        stdin: &mut ChildStdin,
    ) -> Result<()> {
        self.thread = field(data, "/result/thread/id")?.into();
        self.model = data
            .pointer("/result/model")
            .and_then(Value::as_str)
            .or_else(|| requested_model(req))
            .map(Into::into);
        let mut params = json!({"threadId":self.thread,
            "effort":setting(req, "model_reasoning_effort="),
            "input":Self::inputs(req,input)});
        if let (Some(tier), Some(map)) = (setting(req, "service_tier="), params.as_object_mut()) {
            map.insert("serviceTier".into(), json!(tier));
        }
        send(stdin, json!({"id":3,"method":"turn/start","params":params})).await
    }

    async fn response(
        &mut self,
        req: &Request,
        data: &Value,
        input: &str,
        stdin: &mut ChildStdin,
    ) -> Result<()> {
        let id = data
            .get("id")
            .and_then(Value::as_u64)
            .ok_or_else(|| invalid("Invalid Codex response"))?;
        if id == HOOKS {
            // A Codex without hooks answers with an error, and runs without them.
            let trust = data
                .pointer("/result/data")
                .and_then(crate::keep::codex_trust);
            if trust.is_some() && req.gate.keep().is_some() {
                req.gate.cover();
            }
            self.trust.clone_from(&trust);
            return send(stdin, start(req, trust, self.plan == Plan::Asked)).await;
        }
        if let Some((number, key)) = &self.waiting
            && u64::from(*number) == id
        {
            if data.pointer("/result/turnId").and_then(Value::as_str) == Some(&self.turn) {
                req.watch
                    .as_ref()
                    .ok_or_else(super::missing)?
                    .accepted(key)?;
            } else {
                self.rejected = true;
            }
            self.waiting = None;
            return Ok(());
        }
        if id == 2 && self.plan == Plan::Asked && data.get("result").is_none() {
            self.plan = Plan::Refused;
            return send(stdin, start(req, self.trust.clone(), false)).await;
        }
        check(
            data.get("result").is_some(),
            "Codex could not start the requested turn",
        )?;
        match id {
            1 => {
                send(stdin, json!({"method":"initialized"})).await?;
                if req.gate.keep().is_some() || super::listener(req).is_some() {
                    let params = json!({"cwds":[req.roots.first()]});
                    let ask = json!({"id":HOOKS,"method":"hooks/list","params":params});
                    send(stdin, ask).await?;
                } else {
                    send(stdin, start(req, None, self.plan == Plan::Asked)).await?;
                }
            }
            2 => self.opened(req, data, input, stdin).await?,
            3 => self.turn = field(data, "/result/turn/id")?.into(),
            _ => return Err(invalid("Unexpected Codex response")),
        }
        Ok(())
    }

    fn command(&mut self, watch: &Watch, item: &Value, emit: &mut impl FnMut(Output<'_>)) {
        if item.get("status").and_then(Value::as_str) == Some("completed")
            && item.get("exitCode").and_then(Value::as_i64) == Some(0)
            && let (Ok(id), Ok(input), Ok(output)) = (
                field(item, "/id"),
                field(item, "/command"),
                field(item, "/aggregatedOutput"),
            )
            && let Some(pr) = crate::github::created::Intent::parse(id, input)
                .and_then(|intent| intent.completed(output))
        {
            self.checks.verify(watch, pr, emit);
        }
    }

    /// The first usage report of a turn describes its first model request.
    /// The last one's running total describes the whole turn.
    fn measure(&mut self, data: &Value, emit: &mut impl FnMut(Output<'_>)) {
        if let Some(total) = data
            .pointer("/params/tokenUsage/total")
            .and_then(crate::statistics::codex_total)
        {
            self.total = Some(total);
        }
        if let Some(tokens) = data
            .pointer("/params/tokenUsage/last/inputTokens")
            .and_then(Value::as_u64)
            .filter(|_| !self.measured)
        {
            self.measured = true;
            emit(Output::Context(tokens));
        }
    }

    /// Codex reports no cost, so only its tokens and model are kept.
    fn completed(&self, data: &Value, emit: &mut impl FnMut(Output<'_>)) -> Result<()> {
        check(
            field(data, "/params/turn/id")? == self.turn,
            "Mismatched Codex turn",
        )?;
        if let Some(spent) = crate::fallback::codex(data) {
            return Err(spent);
        }
        if field(data, "/params/turn/status")? != "completed" {
            return Err(crate::fallback::codex_failed(data));
        }
        check(!self.answer.is_empty(), "Missing Codex final reply")?;
        let usage = [crate::statistics::ModelUsage {
            model: self.model.clone(),
            tokens: self.total,
            cost_usd: None,
        }];
        emit(Output::Usage(&usage));
        emit(Output::Confirmed(&self.answer));
        Ok(())
    }

    /// A tool result goes to the model unread when its hook breaks.
    fn hooked(data: &Value, emit: &mut impl FnMut(Output<'_>)) {
        let run = |key: &str| {
            data.pointer("/params/run")
                .and_then(|r| r.get(key)?.as_str())
        };
        if run("eventName") == Some("postToolUse")
            && run("source") == Some("sessionFlags")
            && !matches!(run("status"), Some("completed" | "blocked"))
        {
            emit(Output::Progress(
                "keep could not check one tool result. A saved password in it would have reached the model.",
            ));
        }
    }

    fn notice(
        &mut self,
        watch: &Watch,
        data: &Value,
        emit: &mut impl FnMut(Output<'_>),
    ) -> Result<bool> {
        if self.turn.is_empty()
            || data.pointer("/params/threadId").and_then(Value::as_str) != Some(&self.thread)
        {
            return Ok(false);
        }
        if data.get("method").and_then(Value::as_str) == Some("turn/completed") {
            self.completed(data, emit)?;
            return Ok(true);
        }
        if data.pointer("/params/turnId").and_then(Value::as_str) != Some(&self.turn) {
            return Ok(false);
        }
        self.pace.observe(data, |meter| emit(Output::Meter(&meter)));
        match data.get("method").and_then(Value::as_str) {
            Some("thread/tokenUsage/updated") => self.measure(data, emit),
            Some("turn/plan/updated") if self.plan != Plan::Hidden => {
                super::steps::whole(data.pointer("/params/plan"), emit);
            }
            Some("turn/plan/updated") => activity::plan(data, emit),
            Some("item/agentMessage/delta") => {
                if let Some(text) = data.pointer("/params/delta").and_then(Value::as_str) {
                    emit(Output::Preview(text));
                }
            }
            Some("item/completed")
                if data.pointer("/params/item/type").and_then(Value::as_str)
                    == Some("agentMessage") =>
            {
                let answer = field(data, "/params/item/text")?;
                check(
                    answer.len() <= crate::MAX_REPLY_BYTES,
                    "Reply exceeds size limit",
                )?;
                answer.clone_into(&mut self.answer);
            }
            Some("hook/completed") => Self::hooked(data, emit),
            Some(method @ ("item/started" | "item/completed")) => {
                let completed = method == "item/completed";
                if let Some(item) = data.pointer("/params/item")
                    && let Some(tool) = activity::from_item(item, completed)
                {
                    emit(Output::Tool(&tool));
                    if completed
                        && item.get("type").and_then(Value::as_str) == Some("commandExecution")
                    {
                        self.command(watch, item, emit);
                    }
                }
            }
            _ => (),
        }
        Ok(false)
    }
}

pub(super) async fn communicate(
    req: &Request,
    child: &mut Child,
    input: &str,
    mut emit: impl FnMut(Output<'_>),
) -> Result<String> {
    let watch = req.watch.as_ref().ok_or_else(super::missing)?;
    let mut stdin = child.stdin.take().ok_or_else(super::missing)?;
    let out = child.stdout.take().ok_or_else(super::missing)?;
    let mut lines = BufReader::new(out.take(33_554_433)).lines();
    let mut state = Session {
        plan: if req.planned() {
            Plan::Asked
        } else {
            Plan::Hidden
        },
        ..Session::default()
    };
    send(
        &mut stdin,
        json!({"id":1,"method":"initialize","params":{
        "clientInfo":{"name":"tasto","title":"BooCode","version":env!("CARGO_PKG_VERSION")}}}),
    )
    .await?;
    let mut timer = tokio::time::interval(Duration::from_millis(500));
    for _ in 0..262_144 {
        let line = tokio::select! {
            ()=state.checks.next(watch,&mut emit), if state.checks.pending()=>continue,
            result=lines.next_line()=>result?.ok_or_else(||invalid("Codex closed before completion"))?,
            _=timer.tick(),if watch.inbox.is_some()=>{state.steer(watch,&mut stdin).await?; continue}
        };
        let data: Value = serde_json::from_str(&line)?;
        if data.get("id").is_some() && data.get("method").is_some() {
            send(&mut stdin,json!({"id":data.get("id"),"error":{"code":-32601,"message":"Request not authorized"}})).await?;
        } else if data.get("id").is_some() {
            state.response(req, &data, input, &mut stdin).await?;
        } else if state.notice(watch, &data, &mut emit)? {
            drop(stdin);
            state.checks.finish(watch, &mut emit).await;
            let _shutdown = tokio::time::timeout(Duration::from_secs(2), child.wait()).await;
            if child.id().is_some() {
                let _reaped = child.kill().await;
            }
            return Ok(state.answer);
        }
    }
    Err(invalid("Codex event limit reached"))
}
