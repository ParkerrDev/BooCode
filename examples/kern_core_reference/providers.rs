//! The provider settings file, `providers.json`, read and checked by
//! `Store::configured` in `src/accounts.rs`.

use crate::cases::{Rule, malformed, mutate};
use crate::checks::STATE;
use omarchycode::{Error, Profile, Store};
use std::{fs, path::PathBuf};

type Inputs = Vec<Vec<Vec<u8>>>;

/// A string as its byte length, a colon and its bytes; none as `-`.
fn piece(out: &mut Vec<u8>, text: Option<&str>) {
    match text {
        Some(text) => {
            out.extend_from_slice(text.len().to_string().as_bytes());
            out.push(b':');
            out.extend_from_slice(text.as_bytes());
        }
        None => out.push(b'-'),
    }
}

/// One line a profile: name, command, `[` arguments `]`, home, usage file
/// and usage account.
fn render(list: &[Profile]) -> Vec<u8> {
    let mut out = Vec::new();
    for p in list {
        piece(&mut out, Some(&p.name));
        out.push(b' ');
        piece(&mut out, Some(&p.command));
        out.extend_from_slice(b" [");
        for (i, arg) in p.args.iter().enumerate() {
            if i > 0 {
                out.push(b' ');
            }
            piece(&mut out, Some(arg));
        }
        out.extend_from_slice(b"] ");
        piece(&mut out, p.home.as_ref().and_then(|h| h.to_str()));
        out.push(b' ');
        piece(&mut out, p.usage_file.as_ref().and_then(|f| f.to_str()));
        out.push(b' ');
        piece(&mut out, p.usage_account.as_deref());
        out.push(b'\n');
    }
    out
}

/// `Store::configured`: `file` and the bytes of `providers.json`, or `none`
/// and anything for a store without one. The profiles, `Invalid JSON` for
/// a file serde rejects, or the validation error.
fn providers(fields: &[&[u8]]) -> Option<Vec<u8>> {
    let dir = PathBuf::from(std::env::var_os(STATE)?).join("store");
    let store = Store::at(&dir).ok()?;
    let path = store.directory().join("providers.json");
    match *fields.first()? {
        b"file" => fs::write(&path, fields.get(1)?).ok()?,
        b"none" => {
            if path.exists() {
                fs::remove_file(&path).ok()?;
            }
        }
        _ => return None,
    }
    Some(match store.configured() {
        Ok(list) => render(&list),
        Err(Error::Data(_)) => b"Invalid JSON".to_vec(),
        Err(error) => error.to_string().into_bytes(),
    })
}

const FILES: [&str; 44] = [
    r#"[{"name":"a","command":"b"}]"#,
    r#"[{"name":"Codex","command":"codex","args":["exec","-"],"home":"/h","usage_file":"/u","usage_account":"acct"}]"#,
    r#" [ { "name" : "a" , "command" : "b" , "args" : [ ] } ] "#,
    r#"[{"name":"a","command":"b","home":null,"usage_file":null,"usage_account":null}]"#,
    r#"[{"name":"caf\u00e9","command":"b\n","args":["\"q\"","\\","\/","\u0000","\ud83e\udd80"]}]"#,
    r#"[{"na\u006de":"a","command":"b"}]"#,
    "[]",
    "",
    "[",
    "[{]",
    r#"[{"name":"a","command":"b"}] x"#,
    r#"[{"name":"a","command":"b"}],"#,
    r#"{"name":"a","command":"b"}"#,
    "[1]",
    r#"[{"name":"a"}]"#,
    r#"[{"command":"b"}]"#,
    r#"[{"name":1,"command":"b"}]"#,
    r#"[{"name":null,"command":"b"}]"#,
    r#"[{"name":"a","command":"b","args":null}]"#,
    r#"[{"name":"a","command":"b","args":"x"}]"#,
    r#"[{"name":"a","command":"b","args":[1]}]"#,
    r#"[{"name":"a","command":"b","args":["x",null]}]"#,
    r#"[{"name":"a","command":"b","home":1}]"#,
    r#"[{"name":"a","command":"b","usage_account":true}]"#,
    r#"[{"name":"a","name":"c","command":"b"}]"#,
    r#"[{"name":"a","command":"b","nam\u0065":"c"}]"#,
    r#"[{"name":"a","command":"b","extra":1}]"#,
    r#"[{"name":"a","command":"b","extra":{"x":[1,{"y":"]"}]}}]"#,
    r#"[{"name":"a","command":"b","args":["\ud800"]}]"#,
    r#"[{"name":"a","command":"b","args":["\x"]}]"#,
    "\u{feff}[{\"name\":\"a\",\"command\":\"b\"}]",
    r#"[{"name":"a","command":"b"},{"name":"A","command":"c"}]"#,
    r#"[{"name":"a\u03a3","command":"b"},{"name":"a\u03c2","command":"c"}]"#,
    r#"[{"name":"a\u03a3","command":"b"},{"name":"a\u03c3","command":"c"}]"#,
    r#"[{"name":"\u03a3a","command":"b"},{"name":"\u03c3a","command":"c"}]"#,
    r#"[{"name":"a\u03a3.","command":"b"},{"name":"a\u03c2.","command":"c"}]"#,
    r#"[{"name":"a\u03a3.b","command":"b"},{"name":"a\u03c3.b","command":"c"}]"#,
    r#"[{"name":"\u0130","command":"b"},{"name":"i\u0307","command":"c"}]"#,
    r#"[{"name":"a.\u03a3","command":"b"},{"name":"a.\u03c2","command":"c"}]"#,
    r#"[{"name":"a\u02b0\u03a3","command":"b"},{"name":"a\u02b0\u03c2","command":"c"}]"#,
    r#"[{"name":"a\u03a3\u02b0","command":"b"},{"name":"a\u03c2\u02b0","command":"c"}]"#,
    r#"[{"name":".\u03a3","command":"b"},{"name":".\u03c3","command":"c"}]"#,
    r#"[{"name":"\u212a","command":"b"},{"name":"k","command":"c"}]"#,
    r#"[{"name":"x","command":"b","args":[]},{"name":"y","command":"c","args":["1"]}]"#,
];

/// A file of one profile with the given members after name and command.
fn one(name: &str, command: &str, rest: &str) -> String {
    format!(r#"[{{"name":{name},"command":{command}{rest}}}]"#)
}

fn json_text(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_default()
}

fn checks() -> Vec<String> {
    let mut out = Vec::new();
    for name in [
        "",
        " ",
        "a b",
        "a_b.c(d)-e",
        "a/b",
        "a\tb",
        "\u{e9}",
        "\u{661}",
        "\u{2163}",
        "a\u{300}",
    ] {
        out.push(one(&json_text(name), "\"c\"", ""));
    }
    for n in [48, 49] {
        out.push(one(&json_text(&"n".repeat(n)), "\"c\"", ""));
    }
    for command in ["", " ", "\u{3000}", "c\u{0}", "c d"] {
        out.push(one("\"a\"", &json_text(command), ""));
    }
    for n in [4_096, 4_097] {
        out.push(one("\"a\"", &json_text(&"c".repeat(n)), ""));
        out.push(one(
            "\"a\"",
            "\"c\"",
            &format!(r#","args":[{}]"#, json_text(&"x".repeat(n))),
        ));
    }
    for n in [64, 65] {
        let args = vec!["\"x\""; n].join(",");
        out.push(one("\"a\"", "\"c\"", &format!(r#","args":[{args}]"#)));
    }
    out.push(one("\"a\"", "\"c\"", r#","args":["x\u0000"]"#));
    for file in ["/u", "u", "", "./u", "//u"] {
        out.push(one(
            "\"a\"",
            "\"c\"",
            &format!(r#","usage_file":{}"#, json_text(file)),
        ));
    }
    out.extend(account_checks());
    out
}

/// Usage accounts and account homes.
fn account_checks() -> Vec<String> {
    let mut out = Vec::new();
    let long = "a".repeat(128);
    let longer = "a".repeat(129);
    for account in [
        "acct",
        "",
        " a",
        "a ",
        "a\u{1}",
        "a\u{85}b",
        "a\u{a0}",
        long.as_str(),
        longer.as_str(),
    ] {
        out.push(one(
            "\"a\"",
            "\"c\"",
            &format!(r#","usage_account":{}"#, json_text(account)),
        ));
    }
    for command in ["claude", "codex", "grok", "opencode", "Claude"] {
        for home in ["/h", "h", ""] {
            out.push(one(
                "\"a\"",
                &json_text(command),
                &format!(r#","home":{}"#, json_text(home)),
            ));
        }
    }
    out
}

fn many(count: usize) -> String {
    let list: Vec<String> = (0..count)
        .map(|i| format!(r#"{{"name":"p{i}","command":"c"}}"#))
        .collect();
    format!("[{}]", list.join(","))
}

fn sized() -> Vec<Vec<u8>> {
    let base = r#"[{"name":"a","command":"b"}]"#;
    let mut out = Vec::new();
    for total in [1_048_576_usize, 1_048_577, 1_048_578] {
        let pad = " ".repeat(total.saturating_sub(base.len()));
        out.push(format!("{base}{pad}").into_bytes());
        out.push(format!("{pad}{base}").into_bytes());
    }
    out
}

/// Arrays of `count` copies of one element, around the 65,536 records
/// the Kern reader holds, and the most minimal profiles that fit the
/// 1 MiB read.
fn counted() -> Vec<Vec<u8>> {
    let fill = |element: &str, count: usize| format!("[{}]", vec![element; count].join(","));
    let mut out = Vec::new();
    for count in [65_535, 65_536, 65_537, 70_000, 349_000] {
        out.push(fill("{}", count).into_bytes());
        out.push(fill("1", count).into_bytes());
    }
    out.push(fill(r#"{"name":"","command":""}"#, 41_943).into_bytes());
    out.push(fill(r#"{"name":"","command":""}"#, 41_944).into_bytes());
    out
}

fn provider_inputs() -> Inputs {
    let mut files: Vec<Vec<u8>> = FILES.iter().map(|f| f.as_bytes().to_vec()).collect();
    files.extend(checks().into_iter().map(String::into_bytes));
    files.extend([0, 1, 64, 65].map(|n| many(n).into_bytes()));
    files.extend(sized());
    files.extend(counted());
    files.extend(malformed());
    files.push(b"[{\"name\":\"a\xff\",\"command\":\"b\"}]".to_vec());
    let pieces = [
        "\"", ",", "[", "]", "{", "}", ":", "\\", "null", "1", " ", "\"args\"", "\u{e9}",
    ];
    files.extend(mutate(
        0x5eed_000f,
        400,
        FILES.get(1).copied().unwrap_or_default(),
        &pieces,
    ));
    let mut out: Inputs = vec![vec![b"none".to_vec(), Vec::new()]];
    out.extend(files.into_iter().map(|f| vec![b"file".to_vec(), f]));
    out
}

/// The settings file rule with its inputs.
#[must_use]
pub fn pieces() -> Vec<(Rule, Inputs)> {
    vec![(
        Rule::bytes("providers_file", 2, providers),
        provider_inputs(),
    )]
}
