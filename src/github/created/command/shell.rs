//! Extract the final creation from common shell scaffolding. Never evaluate a script.
use super::{Location, Section, executable, simple};
use std::collections::BTreeSet;

fn unwrap_script(input: &str) -> Option<String> {
    if let Some([shell, flag, script]) = shlex::split(input).as_deref()
        && matches!(executable(shell)?, "sh" | "bash" | "zsh" | "dash" | "ksh")
        && matches!(flag.as_str(), "-c" | "-lc" | "-cl")
    {
        simple(input)?;
        return Some(script.clone());
    }
    Some(input.to_owned())
}

fn document<'a>(opener: &str, lines: &'a str) -> Option<(&'a str, &'a str)> {
    let tag = opener.strip_prefix("<<")?;
    let tabs = tag.starts_with('-');
    let tag = tag.strip_prefix('-').unwrap_or(tag);
    let quoted = tag.starts_with(['\'', '"']);
    let tag = if quoted {
        let quote = tag.chars().next()?;
        tag.strip_prefix(quote)?.strip_suffix(quote)?
    } else {
        tag
    };
    if tag.is_empty()
        || tag.len() > 128
        || !tag.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
    {
        return None;
    }
    let mut length = 0;
    for part in lines.split_inclusive('\n').take(65_536) {
        let line = part.strip_suffix('\n').unwrap_or(part);
        let value = if tabs {
            line.trim_start_matches('\t')
        } else {
            line
        };
        if value == tag {
            let (body, rest) = lines.split_at_checked(length)?;
            return Some((body, rest.get(part.len()..)?));
        }
        if !quoted && line.contains(['$', '`', '\\']) {
            return None;
        }
        length = length.checked_add(part.len())?;
    }
    None
}

fn body_argument(script: &str) -> Option<String> {
    let Some((before, rest)) = script.split_once("\"$(cat ") else {
        return Some(script.to_owned());
    };
    simple(before)?;
    let (opener, body) = rest.split_once('\n')?;
    let (_, tail) = document(opener.trim(), body)?;
    let after = tail.strip_prefix(")\"")?;
    Some(format!("{before}''{after}"))
}

fn body_file(line: &str) -> Option<()> {
    let (program, rest) = line.split_once("<<<")?;
    let (content, path) = rest.split_once('>')?;
    if !matches!(program.trim(), "base64 --decode" | "base64 -d")
        || content.trim().is_empty()
        || !content
            .trim()
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"=+/".contains(&c))
    {
        return None;
    }
    simple(path)?;
    (shlex::split(path)?.len() == 1).then_some(())
}

fn previous_numbers(text: &str, previous: &mut BTreeSet<u64>) -> Option<()> {
    for word in text.split_whitespace().take(65_536) {
        let url = word.trim_matches(|c: char| "<>()[]\"'.,;".contains(c));
        if let Ok(location) = Location::parse(url)
            && location.section == Section::Pr
        {
            previous.insert(location.number);
            if previous.len() > 128 {
                return None;
            }
        }
    }
    Some(())
}

fn multiline<'a>(script: &'a str, previous: &mut BTreeSet<u64>) -> Option<&'a str> {
    let Some((line, mut body)) = script.split_once('\n') else {
        return Some(script);
    };
    if line.starts_with("base64 ") {
        body_file(line)?;
        return Some(body.trim());
    }
    let (prefix, command) = if line.starts_with("cat ") {
        line.split_once('|')?
    } else if line.starts_with("diff ") {
        line.split_once("&&")?
    } else {
        return Some(script);
    };
    let mut args = prefix.split_whitespace();
    let program = args.next()?;
    let mut documents = 0_u32;
    for opener in args.take(9) {
        let (data, rest) = document(opener, body)?;
        previous_numbers(data, previous)?;
        body = rest;
        documents = documents.checked_add(1)?;
    }
    if !(1..=8).contains(&documents)
        || !body.trim().is_empty()
        || (program == "cat" && documents != 1)
    {
        return None;
    }
    Some(command.trim())
}

fn preparation(prefix: &str, previous: &mut BTreeSet<u64>) -> Option<()> {
    let mut head = prefix.trim();
    if let Some((push, tail)) = head.split_once('|') {
        simple(tail)?;
        let args = shlex::split(tail)?;
        let [name, count] = args.as_slice() else {
            return None;
        };
        count.strip_prefix('-')?.parse::<u32>().ok()?;
        if name != "tail" || !push.starts_with("git push ") {
            return None;
        }
        head = push.trim_end();
    }
    if head.starts_with("git push ")
        && let Some(clean) = head.strip_suffix(" 2>&1")
    {
        head = clean;
    }
    simple(head)?;
    let words = shlex::split(head)?;
    match words.as_slice() {
        [cd, _] if cd == "cd" => Some(()),
        [git, push, ..] if git == "git" && push == "push" => Some(()),
        [gh, pr, view, number, ..] if gh == "gh" && pr == "pr" && view == "view" => {
            let number = number.trim_start_matches('#').parse::<u64>().ok()?;
            previous.insert(number);
            Some(())
        }
        _ => None,
    }
}

pub(super) fn creation(input: &str) -> Option<(Vec<String>, BTreeSet<u64>)> {
    let mut previous = BTreeSet::new();
    let script = body_argument(&unwrap_script(input.trim())?)?;
    let mut command = multiline(&script, &mut previous)?;
    for _ in 0..8 {
        if simple(command).is_some() {
            return Some((shlex::split(command)?, previous));
        }
        let (prefix, tail) = command.split_once("&&")?;
        preparation(prefix, &mut previous)?;
        command = tail.trim_start();
    }
    None
}
