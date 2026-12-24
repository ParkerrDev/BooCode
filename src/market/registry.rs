//! The official registry of MCP servers.
use super::{Offer, Origin, Shop, folder_name};
use crate::{Result, extensions::Server};
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use serde_json::Value;

const ADDRESS: &str = "https://registry.modelcontextprotocol.io/v0/servers";

fn text<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str)
}

/// The variables a package cannot start without.
fn asked(package: &Value) -> Vec<(String, String)> {
    let all = package
        .get("environmentVariables")
        .and_then(Value::as_array);
    all.into_iter()
        .flatten()
        .filter(|v| v.get("isRequired").and_then(Value::as_bool) == Some(true))
        .filter_map(|v| {
            let name = text(v, "name")?;
            let plain = name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
            plain.then(|| {
                let about = text(v, "description").unwrap_or_default();
                (name.to_owned(), about.chars().take(120).collect())
            })
        })
        .take(12)
        .collect()
}

/// How a package is started, for the kinds that need no setup.
fn started(package: &Value) -> Option<Server> {
    if package.pointer("/transport/type").and_then(Value::as_str) != Some("stdio") {
        return None;
    }
    let id = text(package, "identifier")?;
    let version = text(package, "version").filter(|v| !v.is_empty());
    if id.starts_with('-') || version.is_some_and(|v| v.starts_with('-')) {
        return None;
    }
    let pinned = |mark: &str| version.map_or_else(|| id.to_owned(), |v| format!("{id}{mark}{v}"));
    let (command, mut args) = match text(package, "registryType")? {
        "npm" => ("npx", vec!["-y".to_owned(), pinned("@")]),
        "pypi" => ("uvx", vec![pinned("@")]),
        _ => return None,
    };
    let more = package.get("packageArguments").and_then(Value::as_array);
    for arg in more.into_iter().flatten().take(20) {
        let needed = arg.get("isRequired").and_then(Value::as_bool) == Some(true);
        match text(arg, "value").or_else(|| text(arg, "default")) {
            Some(value) => {
                args.extend(text(arg, "name").map(str::to_owned));
                args.push(value.to_owned());
            }
            // Only the person knows this one, and there is no field for it.
            None if needed => return None,
            None => (),
        }
    }
    Some(Server {
        command: command.into(),
        args,
        ..Server::default()
    })
}

fn offer(row: &Value) -> Option<Offer> {
    let server = row.get("server")?;
    let name = text(server, "name")?;
    let list = |key: &str| {
        server
            .get(key)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
    };
    let package = list("packages").find_map(|p| Some((started(p)?, asked(p))));
    let remote = || {
        list("remotes")
            .filter(|r| text(r, "type") == Some("streamable-http"))
            .filter(|r| {
                r.get("headers")
                    .and_then(Value::as_array)
                    .is_none_or(Vec::is_empty)
            })
            .find_map(|r| text(r, "url").filter(|u| u.starts_with("https://") && !u.contains('{')))
            .map(|url| {
                let server = Server {
                    url: Some(url.to_owned()),
                    ..Server::default()
                };
                (server, Vec::new())
            })
    };
    let (found, asks) = package.or_else(remote)?;
    let title = text(server, "title").unwrap_or_else(|| name.rsplit('/').next().unwrap_or(name));
    let link = server
        .pointer("/repository/url")
        .and_then(Value::as_str)
        .or_else(|| text(server, "websiteUrl"))
        .filter(|l| l.starts_with("https://"));
    Some(Offer {
        shop: Shop::Servers,
        id: folder_name(name),
        name: title.chars().take(60).collect(),
        about: text(server, "description").unwrap_or_default().to_owned(),
        by: name.split('/').next().unwrap_or(name).to_owned(),
        stars: None,
        link: link.map(str::to_owned),
        origin: Origin::Server {
            server: found,
            asks,
        },
        have: false,
    })
}

pub(super) fn read(body: &str) -> Result<Vec<Offer>> {
    let found: Value = serde_json::from_str(body)?;
    let rows = found.get("servers").and_then(Value::as_array);
    Ok(rows.into_iter().flatten().filter_map(offer).collect())
}

pub(super) fn search(words: &str) -> Result<Vec<Offer>> {
    let words = utf8_percent_encode(words, NON_ALPHANUMERIC);
    let url = format!("{ADDRESS}?search={words}&limit=60&version=latest");
    read(&crate::analysis::sources::download(&url, 8_388_608, 20)?)
}
