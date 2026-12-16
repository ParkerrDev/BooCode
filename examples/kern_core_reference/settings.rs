//! The interface settings the store keeps as JSON in `interface.body`:
//! `read` in `src/interface.rs` decodes them with serde and checks them
//! with `Interface::validate`; `write` stores `serde_json::to_string`.

use crate::cases::{Rule, malformed, mutate};
use omarchycode::interface::Interface;

type Inputs = Vec<Vec<Vec<u8>>>;

const CHAT: &str = r#""chat":{"large":false,"command_send":false,"plain":false}"#;
const TAIL: &str = r#""wide":"Reading","compact":false,"recent":false"#;

/// One field, the stored body. The canonical body `write` would store,
/// `Invalid JSON` when serde rejects it (Rust adds serde's detail), or
/// the validation error.
fn interface_read(fields: &[&str]) -> Option<Vec<u8>> {
    let body = fields.first()?;
    let out = match serde_json::from_str::<Interface>(body) {
        Err(_) => "Invalid JSON".to_owned(),
        Ok(value) => match value.validate() {
            Err(error) => error.to_string(),
            Ok(()) => serde_json::to_string(&value).ok()?,
        },
    };
    Some(out.into_bytes())
}

/// A body with these models and the default chat and display.
fn with_models(models: &str) -> String {
    format!(r#"{{"models":{models},{CHAT},{TAIL}}}"#)
}

/// A body with the default models and these other members.
fn with_rest(rest: &str) -> String {
    format!(r#"{{"models":{{}},{rest}}}"#)
}

const MODELS: [&str; 47] = [
    r"{}",
    r"[]",
    r"null",
    r#"{"favorites":[["Codex","gpt-5"]]}"#,
    r#"{"favorites":[["b","x"],["a","y"],["b","x"],["a","x"]]}"#,
    r#"{"favorites":[["Z","m"],["z","m"],["é","m"],["日本","m"],["a b","m"]]}"#,
    r#"{"favorites":[["a","m"],["a","m."],["a","m-"],["a","M"],["a","m"]]}"#,
    r#"{"favorites":[["\u0041","g\/1"]]}"#,
    r#"{"favorites":[["a"]]}"#,
    r#"{"favorites":[["a","b","c"]]}"#,
    r#"{"favorites":[["a","b",["c","d"]]]}"#,
    r#"{"favorites":[[1,"b"]]}"#,
    r#"{"favorites":["a","b"]}"#,
    r#"{"favorites":[{"0":"a","1":"b"}]}"#,
    r#"{"favorites":[["a",null]]}"#,
    r#"{"favorites":null}"#,
    r#"{"favorites":{}}"#,
    r#"{"favorites":[["a","b"]],"favorites":[]}"#,
    r#"{"favorite":[]}"#,
    r#"{"hidden":[["p","q"]],"custom":[["p","q"]],"order":[["p","q"],["p","q"]]}"#,
    r#"{"order":[["b","x"],["a","x"],["b","x"]]}"#,
    r#"[[["a","b"]]]"#,
    r#"[[],[],[],[["a","b"]]]"#,
    r"[[],[],[],[],[]]",
    r"[[],[],[],[],[],[]]",
    r"[null]",
    r#"{"favorites":[["a!","b"]]}"#,
    r#"{"favorites":[["","b"]]}"#,
    r#"{"favorites":[["   ","b"]]}"#,
    r#"{"favorites":[["a","b:/c"]]}"#,
    r#"{"favorites":[["a","b..c"]]}"#,
    r#"{"favorites":[["a",""]]}"#,
    r#"{"favorites":[["a","-b"]]}"#,
    r#"{"order":[["a","é"]]}"#,
    r#"{"custom":[["a.b (c)-d_e","m"]]}"#,
    r#"{"presets":[]}"#,
    r#"{"presets":[{"provider":"a","model":"b"}]}"#,
    r#"{"presets":[{"provider":"a","model":"b","effort":"high"},{"model":"m","provider":"p","effort":null}]}"#,
    r#"{"presets":[["a","b"],["a","b","low"],["a","b",null]]}"#,
    r#"{"presets":[["a"]]}"#,
    r#"{"presets":[["a","b","c","d"]]}"#,
    r#"{"presets":[{"provider":"a"}]}"#,
    r#"{"presets":[{"provider":"a","model":"b","x":1}]}"#,
    r#"{"presets":[{"provider":"a","model":"b","effort":"HIGH"}]}"#,
    r#"{"presets":[{"provider":"a","model":"b","effort":""}]}"#,
    r#"{"presets":[["a","b",["c"]]]}"#,
    r#"{"presets":[{"provider":"a","model":"b:/","effort":"abcdefghijklmnopq"}]}"#,
];

const RESTS: [&str; 32] = [
    r#""chat":{},"wide":"Full","compact":true,"recent":true"#,
    r#""chat":[],"wide":"Reading","compact":false,"recent":false"#,
    r#""chat":[true],"wide":"Reading","compact":false,"recent":false"#,
    r#""chat":[true,false,true],"wide":"Reading","compact":false,"recent":false"#,
    r#""chat":[true,true,true,true],"wide":"Reading","compact":false,"recent":false"#,
    r#""chat":{"plain":true,"large":true},"wide":"Reading","compact":false,"recent":false"#,
    r#""chat":{"large":1},"wide":"Reading","compact":false,"recent":false"#,
    r#""chat":null,"wide":"Reading","compact":false,"recent":false"#,
    r#""chat":{"large":true,"large":true},"wide":"Reading","compact":false,"recent":false"#,
    r#""chat":{"loud":true},"wide":"Reading","compact":false,"recent":false"#,
    r#""chat":{},"wide":"full","compact":false,"recent":false"#,
    r#""chat":{},"wide":"Fully","compact":false,"recent":false"#,
    r#""chat":{},"wide":{"Full":null}},"compact":false,"recent":false"#,
    r#""chat":{},"wide":{"Full":null},"compact":false,"recent":false"#,
    r#""chat":{},"wide":{ "Reading" : null },"compact":false,"recent":false"#,
    r#""chat":{},"wide":{"Full":1},"compact":false,"recent":false"#,
    r#""chat":{},"wide":{"Full":null,"Reading":null},"compact":false,"recent":false"#,
    r#""chat":{},"wide":{},"compact":false,"recent":false"#,
    r#""chat":{},"wide":[],"compact":false,"recent":false"#,
    r#""chat":{},"wide":"\u0046ull","compact":false,"recent":false"#,
    r#""chat":{},"wide":null,"compact":false,"recent":false"#,
    r#""chat":{},"wide":{"0":null},"compact":false,"recent":false"#,
    r#""chat":{},"wide":0,"compact":false,"recent":false"#,
    r#""chat":{},"wide":"Full","compact":1,"recent":false"#,
    r#""chat":{},"wide":"Full","compact":null,"recent":false"#,
    r#""chat":{},"wide":"Full","compact":"true","recent":false"#,
    r#""chat":{},"wide":"Full","compact":false"#,
    r#""chat":{},"wide":"Full","recent":false"#,
    r#""chat":{},"compact":false,"recent":false"#,
    r#""wide":"Full","compact":false,"recent":false"#,
    r#""chat":{},"wide":"Full","compact":false,"recent":false,"x":0"#,
    r#""chat":{},"wide":"Full","compact":false,"recent":false,"recent":true"#,
];

const WHOLE: [&str; 16] = [
    r#"[{},{},"Full",true,false]"#,
    r#"[{},{"large":true},{"Full":null},false,true]"#,
    r#"[{},{},"Full",true]"#,
    r#"[{},{},"Full",true,false,false]"#,
    r"[]",
    r"{}",
    r"null",
    r"1",
    r#""x""#,
    r"",
    r#"  {"recent":false,"compact":false,"wide":"Reading","chat":{},"models":{}}  "#,
    "\t{ \"models\" : { } , \"chat\" : { } ,\n\"wide\" : \"Full\" , \"compact\" : true , \"recent\" : true }\r\n",
    r#"{"models":{},"chat":{},"wide":"Full","compact":false,"recent":false} x"#,
    r#"{"models":{},"chat":{},"wide":"Full","compact":false,"recent":false}}"#,
    r#"{"models":{},"chat":{},"wide":"Full","compact":false,"recent":false},{}"#,
    r#"{"\u006dodels":{},"chat":{},"wide":"Full","compact":false,"recent":false}"#,
];

/// `count` distinct keys from `first`, as a JSON array of pairs.
fn keys(first: usize, count: usize) -> String {
    let list: Vec<String> = (first..first.saturating_add(count))
        .map(|i| format!(r#"["p{}","m{i}"]"#, i % 7))
        .collect();
    format!("[{}]", list.join(","))
}

/// Collections at and past each limit.
fn limits() -> Vec<String> {
    let mut out = Vec::new();
    for (name, limit, past) in [
        ("favorites", 1024, 1025),
        ("hidden", 1024, 1025),
        ("custom", 256, 257),
        ("order", 256, 257),
    ] {
        for count in [limit, past] {
            out.push(with_models(&format!(r#"{{"{name}":{}}}"#, keys(0, count))));
        }
    }
    let twice = keys(0, 1024).replacen('[', "[[\"p0\",\"m0\"],", 1);
    out.push(with_models(&format!(r#"{{"favorites":{twice}}}"#)));
    out.push(with_models(&format!(r#"{{"order":{}}}"#, keys(0, 256).replacen('[', "[[\"p0\",\"m0\"],", 1))));
    let bad = keys(0, 1025).replacen("[\"p0\"", "[\"p!\"", 1);
    out.push(with_models(&format!(r#"{{"favorites":{bad},"presets":[1]}}"#)));
    out.push(with_models(&format!(r#"{{"favorites":{bad}}}"#)));
    let preset = r#"{"provider":"a","model":"b"}"#;
    for count in [8, 9] {
        let list = vec![preset; count].join(",");
        out.push(with_models(&format!(r#"{{"presets":[{list}]}}"#)));
    }
    out.push(with_models(&format!(r#"{{"presets":[{}]}}"#, [r#"["a","b!"]"#; 9].join(","))));
    out.push(with_models(&format!(r#"{{"favorites":{}}}"#, keys(0, 60_000))));
    out
}

fn interface_inputs() -> Inputs {
    let mut bodies: Vec<String> = MODELS.iter().map(|m| with_models(m)).collect();
    bodies.extend(RESTS.iter().map(|r| with_rest(r)));
    bodies.extend(WHOLE.iter().map(|w| (*w).to_owned()));
    bodies.extend(limits());
    let full = with_models(
        r#"{"favorites":[["b","x"],["a","y"]],"hidden":[["c","z"]],"custom":[["d","w"]],"order":[["a","y"]],"presets":[{"provider":"a","model":"y","effort":"high"},["b","x"]]}"#,
    );
    let pieces = [
        "\"", ",", "[", "]", "{", "}", ":", "\\", "null", "1", " ", "true", "é", "a",
    ];
    let mut out: Inputs = bodies.into_iter().map(|b| vec![b.into_bytes()]).collect();
    out.extend(mutate(0x5eed_0011, 600, &full, &pieces).into_iter().map(|b| vec![b]));
    out.extend(malformed().into_iter().map(|b| vec![b]));
    out
}

pub fn pieces() -> Vec<(Rule, Inputs)> {
    vec![(Rule::text("interface_read", 1, interface_read), interface_inputs())]
}
