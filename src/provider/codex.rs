//! A dedicated, ephemeral app-server session can steer an enrolled Codex turn.
use crate::{Output, Result, check, rpc::invalid, run::Request, turn::Watch};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdin},
};

pub(super) fn active(req: &Request) -> bool {
    if req.profile.command != "codex" || req.watch.as_ref().is_none_or(|w| w.inbox.is_none()) {
        return false;
    }
    let [exec, skip, sandbox, write, rest @ ..] = req.profile.args.as_slice() else {
        return false;
    };
    exec == "exec"
        && skip == "--skip-git-repo-check"
        && sandbox == "--sandbox"
        && write == "workspace-write"
        && (matches!(rest,[end] if end=="-")
            || matches!(rest,[flag,_,end] if flag=="--model" && end=="-"))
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

fn start(req: &Request) -> Value {
    let model = match req.profile.args.as_slice() {
        [.., flag, model, _] if flag == "--model" => Some(model),
        _ => None,
    };
    let config =
        (req.roots.len() > 1).then(|| json!({"sandbox_workspace_write.writable_roots":req.roots}));
    json!({"id":2,"method":"thread/start","params":{"cwd":req.roots.first(),"ephemeral":true,
        "sandbox":"workspace-write","approvalPolicy":"never","model":model,"config":config}})
}

#[derive(Default)]
struct Session {
    thread: String,
    turn: String,
    answer: String,
    waiting: Option<(u32, String)>,
    next: u32,
    rejected: bool,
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
        check(
            data.get("result").is_some(),
            "Codex could not start the requested turn",
        )?;
        match id {
            1 => {
                send(stdin, json!({"method":"initialized"})).await?;
                send(stdin, start(req)).await?;
            }
            2 => {
                self.thread = field(data, "/result/thread/id")?.into();
                send(
                    stdin,
                    json!({"id":3,"method":"turn/start","params":{
                    "threadId":self.thread,"input":[{"type":"text","text":input}]}}),
                )
                .await?;
            }
            3 => self.turn = field(data, "/result/turn/id")?.into(),
            _ => return Err(invalid("Unexpected Codex response")),
        }
        Ok(())
    }

    fn notice(&mut self, data: &Value, emit: &mut impl FnMut(Output<'_>)) -> Result<bool> {
        if self.turn.is_empty()
            || data.pointer("/params/threadId").and_then(Value::as_str) != Some(&self.thread)
        {
            return Ok(false);
        }
        if data.get("method").and_then(Value::as_str) == Some("turn/completed") {
            check(
                field(data, "/params/turn/id")? == self.turn,
                "Mismatched Codex turn",
            )?;
            check(
                field(data, "/params/turn/status")? == "completed",
                "Codex stopped before completing the turn",
            )?;
            check(!self.answer.is_empty(), "Missing Codex final reply")?;
            emit(Output::Confirmed(&self.answer));
            return Ok(true);
        }
        if data.pointer("/params/turnId").and_then(Value::as_str) != Some(&self.turn) {
            return Ok(false);
        }
        match data.get("method").and_then(Value::as_str) {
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
    let mut state = Session::default();
    send(
        &mut stdin,
        json!({"id":1,"method":"initialize","params":{
        "clientInfo":{"name":"boocode","title":"BooCode","version":env!("CARGO_PKG_VERSION")}}}),
    )
    .await?;
    let mut timer = tokio::time::interval(Duration::from_millis(500));
    for _ in 0..262_144 {
        let line = tokio::select! {
            result=lines.next_line()=>result?.ok_or_else(||invalid("Codex closed before completion"))?,
            _=timer.tick()=>{state.steer(watch,&mut stdin).await?; continue}
        };
        let data: Value = serde_json::from_str(&line)?;
        if data.get("id").is_some() && data.get("method").is_some() {
            send(&mut stdin,json!({"id":data.get("id"),"error":{"code":-32601,"message":"Request not authorized"}})).await?;
        } else if data.get("id").is_some() {
            state.response(req, &data, input, &mut stdin).await?;
        } else if state.notice(&data, &mut emit)? {
            drop(stdin);
            let _shutdown = tokio::time::timeout(Duration::from_secs(2), child.wait()).await;
            if child.id().is_some() {
                let _reaped = child.kill().await;
            }
            return Ok(state.answer);
        }
    }
    Err(invalid("Codex event limit reached"))
}
