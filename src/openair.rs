use anyhow::{Context, Result, bail, ensure};
use omarchycode::{Origin, Store};
use serde::Deserialize;
use serde_json::{Value, json};
use std::io::{self, Read, Write};

mod launch;
pub use launch::ready;

pub fn control(store: &Store, cmd: &str, args: &[String]) -> Result<Value> {
    match (cmd, args) {
        ("inspect", [id]) => Ok(json!(store.inspect(id.parse()?)?)),
        ("stop", [id, turn]) => {
            store.stop_turn(id.parse()?, turn, Origin::Local)?;
            Ok(json!({"requested":true}))
        }
        ("openair-stop", [id, turn, access]) if matches!(access.as_str(), "allow" | "deny") => {
            store.allow_openair_stop(id.parse()?, turn, access == "allow")?;
            Ok(json!({"openair_stop":access == "allow"}))
        }
        _ => bail!("Check the arguments in boocode help"),
    }
}

#[derive(Deserialize)]
#[serde(
    tag = "action",
    content = "params",
    rename_all = "lowercase",
    deny_unknown_fields
)]
enum Action {
    Activity {},
    Inspect { thread: i64 },
    Launch { thread: i64, ticket: String },
    Stop { thread: i64, turn: String },
}

fn respond(payload: Value) -> Result<Value> {
    let action: Action = serde_json::from_value(payload)?;
    let store = Store::open()?;
    match action {
        Action::Activity {} => {
            let (threads, running) = store.counts()?;
            Ok(json!({ "threads": threads, "running": running }))
        }
        Action::Inspect { thread } => Ok(json!(store.inspect(thread)?)),
        Action::Launch { thread, ticket } => launch::request(&store, thread, &ticket),
        Action::Stop { thread, turn } => {
            store.stop_turn(thread, &turn, Origin::OpenAir)?;
            Ok(json!({"requested":true}))
        }
    }
}

pub fn adapter() -> Result<()> {
    let mut bytes = Vec::new();
    io::stdin().take(65_537).read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= 65_536, "Request exceeds 64 KiB");
    let mut req: serde_json::Map<String, Value> = serde_json::from_slice(&bytes)?;
    let id = req
        .remove("id")
        .filter(|v| v.as_str().is_some_and(|s| !s.is_empty() && s.len() <= 128))
        .context("Invalid request id")?;
    let outcome = if req.remove("schema_version") == Some(json!(1))
        && req.get("params").is_some_and(Value::is_object)
    {
        respond(Value::Object(req))
    } else {
        Err(anyhow::anyhow!("Invalid request"))
    };
    let response = if let Ok(result) = outcome {
        json!({"id":id,"schema_version":1,"ok":true,"result":result})
    } else {
        json!({"id":id,"schema_version":1,"ok":false,
            "error":{"code":"rejected","message":"Invalid request, unavailable turn or missing permission"}})
    };
    writeln!(io::stdout(), "{response}")?;
    Ok(())
}
