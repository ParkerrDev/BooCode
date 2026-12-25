//! The model, reasoning effort and speed a turn applies to a provider
//! profile: `Profile::apply_model`, `apply_effort` and `apply_speed` in
//! `src/model.rs`, compiled here through `#[path]` (see `shim.rs`).

use crate::cases::{Rng, Rule, malformed};
use crate::shim::Profile;
use anyhow::ensure;

type Inputs = Vec<Vec<Vec<u8>>>;

const COMMANDS: [&str; 16] = [
    "codex", "claude", "opencode", "bs", "grok", "agy", "hermes", "pi", "tasto", "", "Codex",
    "codex ", " pi", "claude2", "codéx", "b",
];

const ARGS: [&[&str]; 42] = [
    &[],
    &["-"],
    &["--"],
    &["exec", "--skip-git-repo-check", "--sandbox", "workspace-write", "-"],
    &["-p"],
    &["run"],
    &["--ask", "--quiet"],
    &["a", "--", "b", "-"],
    &["a", "-", "--"],
    &["--model"],
    &["--model=x"],
    &["--modelx"],
    &["-m"],
    &["-mx"],
    &["-max"],
    &["x-m"],
    &["--Model"],
    &["-M"],
    &["--effort"],
    &["--effortless"],
    &["--effort=high"],
    &["-effort"],
    &["--reasoning-effort=low"],
    &["--thinking"],
    &["--thinking=high"],
    &["--reasoning-effort"],
    &["x--thinking"],
    &["c=model_reasoning_effort"],
    &["service_tier"],
    &["-c", "service_tier=\"flex\""],
    &["SERVICE_TIER"],
    &[""],
    &["", "-"],
    &["é", "日本", "-", "🦀"],
    &["- "],
    &[" -"],
    &["---"],
    &["-\n"],
    &["x", "-", "--model"],
    &["--", "-m"],
    &["-c", "model_reasoning_effort=\"high\"", "-"],
    &["tool", "chat", "ask"],
];

const MODELS: [Option<&str>; 26] = [
    None,
    Some("gpt-5"),
    Some("a/b"),
    Some("openai/gpt-5.1"),
    Some("a/"),
    Some("/b"),
    Some("a//b"),
    Some("a/b/c"),
    Some("a..b"),
    Some("a.b"),
    Some(".a"),
    Some("-a"),
    Some("_a"),
    Some("a b"),
    Some("é"),
    Some("aé"),
    Some("A"),
    Some("9"),
    Some(""),
    Some("model_reasoning_effort"),
    Some("service_tier"),
    Some("x:y#z@w+v"),
    Some("a\0"),
    Some("a\n"),
    Some("gpt-5.1-codex-max"),
    Some("p/service_tier"),
];

const EFFORTS: [Option<&str>; 16] = [
    None,
    Some("low"),
    Some("medium"),
    Some("high"),
    Some("max"),
    Some("xhigh"),
    Some("none"),
    Some("minimal"),
    Some("ultra"),
    Some("persistent"),
    Some("off"),
    Some("Low"),
    Some(""),
    Some("extreme"),
    Some("high "),
    Some("medium\0"),
];

/// A string as its byte length, a colon and its bytes.
fn piece(out: &mut String, text: &str) {
    out.push_str(&text.len().to_string());
    out.push(':');
    out.push_str(text);
}

/// Each argument followed by a NUL byte, or `None` when the last one is
/// not terminated.
fn split(field: &str) -> Option<Vec<String>> {
    let body = if field.is_empty() {
        return Some(Vec::new());
    } else {
        field.strip_suffix('\0')?
    };
    Some(body.split('\0').map(String::from).collect())
}

/// A step field is `-` to skip the step or `=` and its value.
fn step(field: &str) -> bool {
    field == "-" || field.starts_with('=')
}

/// The value of a step field, or none when the step is skipped.
fn value(field: &str) -> Option<&str> {
    field.strip_prefix('=')
}

/// Each step in turn, as a turn applies them; the first error stops.
fn apply(
    profile: &mut Profile,
    model: Option<&str>,
    effort: Option<&str>,
    fast: bool,
) -> omarchycode::Result<()> {
    if let Some(value) = model {
        profile.apply_model(value)?;
    }
    if let Some(level) = effort {
        profile.apply_effort(level)?;
    }
    if fast {
        profile.apply_speed()?;
    }
    Ok(())
}

fn profile(command: &str, args: Vec<String>) -> Profile {
    Profile {
        name: "P".into(),
        command: command.into(),
        args,
        home: None,
        usage_file: None,
        usage_account: None,
    }
}

/// Fields: command, arguments (each NUL terminated), model (`-` or
/// `=ID`), effort (`-` or `=LEVEL`) and fast (`0` or `1`). The final
/// arguments as `[` pieces `]`, or the error message.
fn model_args(fields: &[&str]) -> Option<Vec<u8>> {
    let [command, args, model, effort, fast] = fields else {
        return None;
    };
    if !step(model) || !step(effort) {
        return None;
    }
    let (model, effort) = (value(model), value(effort));
    let fast = match *fast {
        "0" => false,
        "1" => true,
        _ => return None,
    };
    let mut p = profile(command, split(args)?);
    let out = match apply(&mut p, model, effort, fast) {
        Ok(()) => {
            let mut out = String::from("[");
            for (i, arg) in p.args.iter().enumerate() {
                if i > 0 {
                    out.push(' ');
                }
                piece(&mut out, arg);
            }
            out.push(']');
            out
        }
        Err(error) => error.to_string(),
    };
    Some(out.into_bytes())
}

fn case(command: &str, args: &[&str], model: Option<&str>, effort: Option<&str>, fast: bool) -> Vec<Vec<u8>> {
    let list = args.iter().fold(String::new(), |mut list, a| {
        list.push_str(a);
        list.push('\0');
        list
    });
    let tag = |v: Option<&str>| v.map_or_else(|| "-".to_owned(), |v| format!("={v}"));
    vec![
        command.as_bytes().to_vec(),
        list.into_bytes(),
        tag(model).into_bytes(),
        tag(effort).into_bytes(),
        if fast { b"1".to_vec() } else { b"0".to_vec() },
    ]
}

/// Every command with every argument list, and each model and effort.
fn grid() -> Inputs {
    let mut out = Vec::new();
    for command in COMMANDS {
        for args in ARGS {
            out.push(case(command, args, None, None, false));
            out.push(case(command, args, Some("a/b"), None, false));
            out.push(case(command, args, None, Some("high"), false));
            out.push(case(command, args, None, None, true));
            out.push(case(command, args, Some("a/b"), Some("high"), true));
        }
        for model in MODELS {
            out.push(case(command, &[], model, None, false));
            out.push(case(command, &["x", "-"], model, Some("max"), true));
        }
        for effort in EFFORTS {
            out.push(case(command, &[], None, effort, false));
            out.push(case(command, &["--", "y"], Some("a/b"), effort, true));
        }
    }
    out
}

/// Seeded mixes of every pool.
fn random(seed: u64, count: usize) -> Inputs {
    let mut rng = Rng::new(seed);
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let command = COMMANDS.get(rng.below(COMMANDS.len())).copied().unwrap_or("");
        let mut args: Vec<&str> = Vec::new();
        for _ in 0..rng.below(4) {
            let list = ARGS.get(rng.below(ARGS.len())).copied().unwrap_or(&[]);
            args.extend_from_slice(list);
        }
        let model = MODELS.get(rng.below(MODELS.len())).copied().flatten();
        let effort = EFFORTS.get(rng.below(EFFORTS.len())).copied().flatten();
        out.push(case(command, &args, model, effort, rng.below(2) == 1));
    }
    out
}

/// Fields the rule rejects or Rust refuses as text.
fn broken() -> Inputs {
    let good = case("codex", &["-"], Some("a/b"), Some("high"), true);
    let mut out = Vec::new();
    for at in 0..good.len() {
        for bad in malformed() {
            let mut fields = good.clone();
            if let Some(slot) = fields.get_mut(at) {
                *slot = bad;
            }
            out.push(fields);
        }
    }
    let swaps: [(usize, &[u8]); 9] = [
        (1, b"a"),
        (1, b"a\0b"),
        (2, b""),
        (2, b"a/b"),
        (3, b"high"),
        (3, b"--"),
        (4, b""),
        (4, b"2"),
        (4, b"10"),
    ];
    for (at, bad) in swaps {
        let mut fields = good.clone();
        if let Some(slot) = fields.get_mut(at) {
            *slot = bad.to_vec();
        }
        out.push(fields);
    }
    out
}

/// The compiled copy of `src/model.rs` must agree with the crate's public
/// `accepts_model` and `accepts_speed` on every case.
fn agrees(inputs: &Inputs) -> anyhow::Result<()> {
    for fields in inputs {
        let text: Option<Vec<&str>> = fields.iter().map(|f| std::str::from_utf8(f).ok()).collect();
        let Some([command, args, model, _, _]) = text.as_deref() else {
            continue;
        };
        let Some(args) = split(args).filter(|_| step(model)) else {
            continue;
        };
        let model = value(model);
        let public = omarchycode::Profile {
            name: "P".into(),
            command: (*command).into(),
            args: args.clone(),
            home: None,
            usage_file: None,
            usage_account: None,
        };
        let mine = profile(command, args);
        if let Some(value) = model {
            let ok = apply(&mut mine.clone(), Some(value), None, false).is_ok();
            ensure!(ok == public.accepts_model(value), "accepts_model differs: {fields:?}");
        }
        let ok = apply(&mut mine.clone(), None, None, true).is_ok();
        ensure!(ok == public.accepts_speed(), "accepts_speed differs: {fields:?}");
    }
    Ok(())
}

pub fn pieces() -> anyhow::Result<Vec<(Rule, Inputs)>> {
    let mut inputs = grid();
    inputs.extend(random(0x5eed_0010, 1500));
    inputs.extend(broken());
    agrees(&inputs)?;
    Ok(vec![(Rule::text("model_args", 5, model_args), inputs)])
}
