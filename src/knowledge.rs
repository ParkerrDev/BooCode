use anyhow::{Context, Result, ensure};
use omarchycode::{Brain, Store};
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    process::Command,
};

pub fn execute(store: &Store, args: &[String]) -> Result<Value> {
    let (flag, rest) = args.split_last().context("Choose an action")?;
    ensure!(flag == "--consent", "Review the request and add --consent");
    let [op, id, tail @ ..] = rest else {
        anyhow::bail!("Choose an operation and thread")
    };
    let thread = id.parse()?;
    let parts: Vec<_> = tail.iter().map(String::as_str).collect();
    let action = match (op.as_str(), parts.as_slice()) {
        ("skill", parts) => {
            let op = omarchycode::skills::Op::parse(parts)?;
            return Ok(serde_json::to_value(
                store.project_skills(thread, &op, true)?,
            )?);
        }
        ("teach", decision) => {
            let choice = omarchycode::Teach::parse(decision)?;
            return Ok(serde_json::to_value(
                store.teach_count(thread, choice, true)?,
            )?);
        }
        ("import", [channel]) => {
            let mut input = Vec::new();
            std::io::stdin().take(1_048_577).read_to_end(&mut input)?;
            ensure!(input.len() <= 1_048_576, "Bundle exceeds one MiB");
            let mut payload: Value = serde_json::from_slice(&input)?;
            if let Some(obj) = payload.as_object_mut()
                && obj.len() == 1
            {
                payload = obj.remove("bundle").context("Missing bundle")?;
            }
            Brain::Import((*channel).to_owned(), payload)
        }
        ("share", [name, revision, channel, device]) => {
            let export = Brain::parse("export", &[name, revision, channel])?;
            let data = store.brain(thread, &export, true)?;
            return send(device, &data);
        }
        _ => Brain::parse(op, &parts)?,
    };
    Ok(store.brain(thread, &action, true)?)
}

fn send(device: &str, data: &Value) -> Result<Value> {
    ensure!(
        !device.trim().is_empty()
            && !device.starts_with('-')
            && !device.chars().any(char::is_control),
        "Choose a paired device"
    );
    let file = tempfile::Builder::new()
        .prefix("pbrain-")
        .suffix(".json")
        .tempfile()?;
    serde_json::to_writer(file.as_file(), data)?;
    file.as_file().flush()?;
    let result = Command::new("openair")
        .args(["send", "--to", device])
        .arg(file.path())
        .stdout(std::process::Stdio::null())
        .status()?;
    ensure!(result.success(), "OpenAir did not confirm delivery");
    Ok(json!({"sent":true,"device":device,"file":file.path().file_name()}))
}
