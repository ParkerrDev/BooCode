mod shell;
use super::{Location, Section};
use std::path::Path;

fn executable(program: &str) -> Option<&str> {
    if program.contains('/') && !program.starts_with('/') {
        return None;
    }
    Path::new(program).file_name()?.to_str()
}

// shlex strips quotes. Exclude shell operators first so a second command
// cannot manufacture the result of a creation.
fn simple(script: &str) -> Option<()> {
    let mut quote = None;
    let mut escaped = false;
    for c in script.chars().take(65_536) {
        if escaped {
            escaped = false;
        } else if Some(c) == quote {
            quote = None;
        } else if quote != Some('\'') {
            match c {
                '\\' => escaped = true,
                '$' | '\x60' => return None,
                '"' | '\'' if quote.is_none() => quote = Some(c),
                ';' | '|' | '&' | '<' | '>' | '(' | ')' | '\n' | '#' if quote.is_none() => {
                    return None;
                }
                _ => (),
            }
        }
    }
    (quote.is_none() && !escaped).then_some(())
}

fn invocation(words: &[String]) -> Option<&[String]> {
    let mut args = words;
    for _ in 0..12 {
        let (first, rest) = args.split_first()?;
        args = match executable(first)? {
            "env" | "command" | "time" | "nohup" => rest,
            "timeout"
                if rest
                    .first()?
                    .bytes()
                    .all(|c| c.is_ascii_digit() || b".smh".contains(&c)) =>
            {
                rest.get(1..)?
            }
            "gh" => return Some(rest),
            _ if first.split_once('=').is_some_and(|(name, _)| {
                !name.is_empty() && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
            }) =>
            {
                rest
            }
            _ => return None,
        };
    }
    None
}

pub(crate) struct Intent {
    id: blake3::Hash,
    repo: Option<String>,
    previous: std::collections::BTreeSet<u64>,
}

pub(crate) struct Candidate {
    pub(super) id: blake3::Hash,
    pub(super) pr: Location,
}

impl Candidate {
    pub(crate) fn matches(&self, url: &str, number: u64) -> bool {
        self.pr.number == number && self.pr.url().eq_ignore_ascii_case(url)
    }
}

impl Intent {
    pub(crate) fn parse(id: &str, input: &str) -> Option<Self> {
        if id.is_empty() || id.len() > 256 || input.len() > 65_536 || !input.contains("create") {
            return None;
        }
        let (words, previous) = shell::creation(input)?;
        let [kind, action, options @ ..] = invocation(&words)? else {
            return None;
        };
        if kind != "pr" || action != "create" {
            return None;
        }
        let mut repo = None;
        let mut args = options.iter();
        for _ in 0..=options.len() {
            let Some(arg) = args.next() else { break };
            if matches!(arg.as_str(), "-h" | "--help" | "--dry-run" | "--web" | "-w")
                || arg.starts_with("--dry-run=")
                || arg.starts_with("--web=")
            {
                return None;
            }
            let value = if matches!(arg.as_str(), "-R" | "--repo") {
                Some(args.next()?.as_str())
            } else {
                arg.strip_prefix("--repo=")
                    .or_else(|| arg.strip_prefix("-R"))
            };
            if let Some(raw) = value {
                let name = crate::alerts::repository(raw).ok()?;
                if repo.replace(name).is_some() {
                    return None;
                }
            }
        }
        Some(Self {
            id: blake3::hash(id.as_bytes()),
            repo,
            previous,
        })
    }

    pub(crate) fn completed(self, output: &str) -> Option<Candidate> {
        if output.len() > 262_144 {
            return None;
        }
        let mut urls = output
            .lines()
            .map(str::trim)
            .filter(|s| s.starts_with("https://"))
            .map(Location::parse)
            .filter(|p| {
                !p.as_ref()
                    .is_ok_and(|p| p.section == Section::Pr && self.previous.contains(&p.number))
            });
        let pr = urls.next()?.ok()?;
        if urls.next().is_some()
            || pr.section != Section::Pr
            || i64::try_from(pr.number).is_err()
            || self.repo.is_some_and(|repo| repo != pr.repo)
        {
            return None;
        }
        Some(Candidate { id: self.id, pr })
    }
}

#[cfg(test)]
fn created(input: &str, output: &str) -> Option<Location> {
    Some(Intent::parse("fixture", input)?.completed(output)?.pr)
}

#[test]
fn only_a_single_creation_can_supply_a_link() {
    let url = "https://github.com/Acme/thing/pull/91";
    for cmd in [
        "gh pr create --title 'hello; world' --body-file foo.md",
        "/bin/zsh -lc 'git push -u origin feature && gh pr create --fill'",
        "cd /project && env GH_PROMPT_DISABLED=1 timeout 10s /usr/bin/gh pr create --repo Acme/thing --draft",
    ] {
        assert_eq!(
            created(cmd, url).map(|p| p.url()).as_deref(),
            Some("https://github.com/acme/thing/pull/91"),
            "{cmd}"
        );
    }
    for cmd in [
        "echo 'gh pr create'",
        "gh pr create --dry-run",
        "env gh pr create --repo acme/other",
        "gh pr create --fill || echo other",
        "gh pr view && gh pr create",
        "gh pr create; echo old",
        "gh pr create --body $(echo other)",
        "gh pr create#x",
        "cat <<'EOF'\ngh pr create\nEOF",
        "gh pr create >out && gh pr list",
        "gh pr create --web",
    ] {
        assert!(created(cmd, url).is_none(), "{cmd}");
    }
    for output in [
        format!("{url}\n{url}"),
        url.replace("pull", "issues"),
        format!("{url}?x=1"),
        format!("created {url}"),
        url.replace("github.com", "github.com.invalid"),
    ] {
        assert!(created("gh pr create --fill", &output).is_none());
    }
}

#[test]
fn distinguish_preparation_and_previous_links_from_the_created_url() {
    let url = "https://github.com/acme/tool/pull/17";
    let old = "https://github.com/acme/tool/pull/15";
    for command in [
        "git push origin docs 2>&1 | tail -3 && gh pr create --fill",
        "gh pr create --body \"$(cat <<'END'\nDon't run gh pr list\nEND\n)\"",
        "diff <<'ONE' <<-'TWO' && gh pr create --fill\nA\nONE\n\tB\n\tTWO",
        "base64 -d <<<dGVzdA== > note.md\ngh pr create --body-file note.md",
        "cat <<'NOTE' | gh pr create --body-file -\n17 changes\nNOTE",
    ] {
        assert_eq!(
            created(command, url).map(|p| p.number),
            Some(17),
            "{command}"
        );
    }
    for command in [
        "gh pr view 15 --json url --jq .url && gh pr create --fill".to_owned(),
        format!("cat <<'END' | gh pr create --body-file -\nReplaces {old}\nEND"),
    ] {
        assert_eq!(
            created(&command, &format!("{old}\n{url}")).map(|p| p.number),
            Some(17)
        );
        assert!(created(&command, old).is_none());
    }
    for command in [
        "git push origin x | echo 12 && gh pr create",
        "cat <<END | gh pr create --body-file -\n$(echo injected)\nEND",
        "cat <<'END' | gh pr create --body-file -\nno terminator",
        "cat <<'END' | gh pr create --body-file -\ntext\nEND\ngh pr list",
        "base64 -d <<<YWJj > foo; cat other\ngh pr create --fill",
        "gh pr create --body \"$(cat <<'EOF'\ntext\nEOF\necho url)\"",
    ] {
        assert!(created(command, url).is_none(), "{command}");
    }
}
