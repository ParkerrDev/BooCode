//! The MCP server: JSON-RPC 2.0 over standard input and output, one message
//! a line. Every answer is scrubbed of every saved secret on its way out, as
//! a backstop behind the tools, which never return one.

use crate::tools::{self, Deps, Refusal};
use serde_json::{json, Value};

const PROTOCOL: &str = "2025-06-18";

const INSTRUCTIONS: &str = "keep is the person's persistent password manager. \
Secrets are saved by name in the login keyring and used through these tools; you never see a value \
and must never ask the person to paste one into the chat. Look first with keep_list. When a secret \
you need is missing, keep_ask has the person type it in (a notification, then a private window), or, \
in T3 Code, call request_secret with delivery \"file\" and pass the file to keep_import. Use a secret \
with keep_run (environment variable or file), keep_type (a password prompt) or keep_fill (a web page \
field). Name secrets plainly and attach a note saying what each is for with keep_describe. A secret \
marked asks_each_use makes the person approve every use on a notification.";

fn string(desc: &str) -> Value {
    json!({ "type": "string", "description": desc })
}

fn strings(desc: &str) -> Value {
    json!({ "type": "array", "items": { "type": "string" }, "description": desc })
}

fn tool(
    name: &str,
    description: &str,
    properties: &Value,
    required: &[&str],
    read_only: bool,
) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": { "type": "object", "properties": properties, "required": required },
        "annotations": { "readOnlyHint": read_only, "openWorldHint": false },
    })
}

/// The fields that describe a new item.
fn item_fields(extra: &[(&str, Value)]) -> Value {
    let mut props = json!({
        "name": string("Short lowercase name, such as github-token or db-prod. Letters, digits, . _ -"),
        "label": string("What it is, in a few words, shown to the person: \"GitHub token for gh\""),
        "username": string("The account it belongs to, if any"),
        "note": string("Context: what it is for, where it is used, when it rotates. Never the secret."),
        "domains": strings("Sites it may be filled into (example.com covers its subdomains)"),
        "env": string("Environment variable keep_run puts it in; default is the name in capitals"),
        "programs": strings("When set, the only programs it may be given to (keep_run runs them without a shell)"),
        "uses": strings("Any of run, type, fill. Default all three."),
        "hours": json!({ "type": "integer", "description": "Make it temporary: it is deleted after this many hours. Leave out for what the person set, which is for good unless they changed it; 0 asks for good." }),
    });
    if let Some(map) = props.as_object_mut() {
        for (key, value) in extra {
            map.insert((*key).to_string(), value.clone());
        }
    }
    props
}

fn reason() -> Value {
    string("Why, in one line: shown to the person when they are asked, and logged")
}

fn definitions() -> Value {
    let settings = crate::settings::current();
    let ask = format!(
        "Ask the person to type in a secret that is not saved yet, and save it, for good or for \
         some hours. They get a notification; clicking it opens a private window. Waits up to {} \
         minutes once they began.",
        settings.request_minutes
    );
    let int = |d: &str| json!({ "type": "integer", "description": d });
    let flag = |d: &str| json!({ "type": "boolean", "description": d });
    json!([
        tool("keep_list", "List saved secrets: names, labels, notes, usernames, domains and allowed uses. Never values.",
            &json!({ "query": string("Only items whose name, label, note, username or domain contains this") }), &[], true),
        tool("keep_ask", &ask,
            &item_fields(&[("reason", reason()), ("replace", flag("Ask for a new value for a secret that is saved already"))]), &["name", "label", "reason"], false),
        tool("keep_import", "Save the value in a file that T3 Code's request_secret wrote (delivery \"file\"), then delete the file. Use this to make a T3 secret persistent.",
            &item_fields(&[("file", string("The path request_secret returned"))]), &["file", "name", "label"], false),
        tool("keep_generate", "Make a new random password and save it, for a sign-up or a rotation. The value is never shown; fill it with keep_fill.",
            &item_fields(&[("length", int("12 to 128, default 24")), ("symbols", flag("Include symbols, default true"))]), &["name", "label"], false),
        tool("keep_run", "Run a bash command with saved secrets in its environment (each in its env variable) or, with as_file, in 0600 files whose paths are in VAR_FILE. Output comes back with every secret redacted.",
            &json!({ "names": strings("Secrets to hand over"), "command": string("The command line"), "reason": reason(),
                "as_file": flag("Hand each over as a file instead of a variable"), "cwd": string("Working directory"),
                "timeout_secs": int("Default 120, at most 1800") }), &["names", "command", "reason"], false),
        tool("keep_type", "Run a command and type a saved secret at its password or passphrase prompt (ssh, gpg, psql, mysql, restic). Answers one prompt, only from a program the secret lists.",
            &json!({ "name": string("The secret"), "command": string("The command line"), "reason": reason(),
                "prompt_pattern": string("A regex for a prompt keep does not recognise"), "timeout_secs": int("Default 120, at most 1800") }),
            &["name", "command", "reason"], false),
        tool("keep_fill", "Type a saved secret's password (or its username) into a field of an agent-browser tab, only when the tab is on one of its domains.",
            &json!({ "name": string("The secret"), "tab": int("agent-browser tab id"), "ref": string("Field ref from a snapshot (e123)"),
                "selector": string("CSS selector, when there is no ref"), "field": string("password (default) or username"), "reason": reason() }),
            &["name", "tab", "reason"], false),
        tool("keep_describe", "Rename a saved secret or change its label or note. What it may be used for is the person's to change, not this tool's.",
            &json!({ "name": string("The secret"), "rename": string("A new name"), "label": string("A new label"), "note": string("A new note; replaces the old one") }),
            &["name"], false),
        tool("keep_forget", "Delete a saved secret. The person confirms on a notification.",
            &json!({ "name": string("The secret"), "reason": reason() }), &["name", "reason"], false),
        tool("keep_audit", "The last uses of saved secrets: what, when, why, and how it went.",
            &json!({ "limit": int("Default 30") }), &[], true),
    ])
}

fn call(deps: &Deps, name: &str, args: &Value) -> Result<Value, Refusal> {
    match name {
        "keep_list" => tools::list(deps, args),
        "keep_ask" => tools::ask(deps, args),
        "keep_import" => tools::import(deps, args),
        "keep_generate" => tools::generate(deps, args),
        "keep_run" => tools::run_command(deps, args),
        "keep_type" => tools::type_into(deps, args),
        "keep_fill" => tools::fill_field(deps, args),
        "keep_describe" => tools::describe(deps, args),
        "keep_forget" => tools::forget(deps, args),
        "keep_audit" => tools::audit_tail(deps, args),
        other => Err(Refusal(format!("no tool called {other}"))),
    }
}

fn result_of(deps: &Deps, params: &Value) -> Value {
    let name = params.get("name").and_then(Value::as_str).unwrap_or("");
    let args = params
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));
    let (body, is_error) = match call(deps, name, &args) {
        Ok(value) => (
            serde_json::to_string_pretty(&value).unwrap_or_default(),
            false,
        ),
        Err(Refusal(why)) => (why, true),
    };
    let body = match deps.keyring.all() {
        Ok(all) => crate::scrub::Scrubbers::new(all.iter().map(|(_, s)| s)).text(&body),
        Err(_) => body,
    };
    json!({ "content": [{ "type": "text", "text": body }], "isError": is_error })
}

/// The answer to one message, or `None` for a notification.
#[must_use]
pub fn answer(deps: &Deps, message: &Value) -> Option<Value> {
    let id = message.get("id")?.clone();
    let params = message.get("params").cloned().unwrap_or(Value::Null);
    let result = match message.get("method").and_then(Value::as_str).unwrap_or("") {
        "initialize" => json!({
            "protocolVersion": params.get("protocolVersion").and_then(Value::as_str).unwrap_or(PROTOCOL),
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "keep", "version": env!("CARGO_PKG_VERSION") },
            "instructions": INSTRUCTIONS,
        }),
        "tools/list" => json!({ "tools": definitions() }),
        "tools/call" => result_of(deps, &params),
        "ping" => json!({}),
        other => {
            return Some(json!({ "jsonrpc": "2.0", "id": id,
                "error": { "code": -32601, "message": format!("no method {other}") } }));
        }
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

/// The answer to one line of input: a parse error is said, not fatal.
#[must_use]
pub fn answer_line(deps: &Deps, line: &str) -> Option<Value> {
    match serde_json::from_str::<Value>(line) {
        Ok(message) => answer(deps, &message),
        Err(_) => Some(json!({ "jsonrpc": "2.0", "id": null,
            "error": { "code": -32700, "message": "not JSON" } })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tool_is_listed_and_dispatched() {
        let defs = definitions();
        let names: Vec<&str> = defs
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap())
            .collect();
        assert_eq!(names.len(), 10);
        let keyring = crate::store::fake::Fake::default();
        let someone = crate::person::fake::Fake::saying(false);
        let brave = crate::fill::fake::Fake {
            at: String::new(),
            calls: std::cell::RefCell::default(),
        };
        let tools = Deps {
            keyring: &keyring,
            person: &someone,
            browser: &brave,
        };
        for name in names {
            if let Err(Refusal(why)) = call(&tools, name, &json!({})) {
                assert!(!why.starts_with("no tool"), "{name}: {why}");
            }
        }
    }
}
