//! Reading repositories on GitHub. Only the files that are needed are
//! fetched, links are left out, and nothing in a repository is ever run.
use super::{ActionRow, Offer, Origin, Shop, action_offer, folder_name};
use crate::{Error, Result, check, rpc::invalid};
use serde_json::Value;
use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant, SystemTime},
};

/// A copy older than this is fetched again.
const FRESH: Duration = Duration::from_hours(24);
const PATIENCE: Duration = Duration::from_mins(2);
const FILES: usize = 2_000;
const BYTES: u64 = 30 * 1_048_576;

fn run(mut cmd: Command) -> Result<String> {
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let (out, wrong) = (child.stdout.take(), child.stderr.take());
    let read = |pipe: Option<Box<dyn std::io::Read + Send>>| {
        std::thread::spawn(move || {
            let mut text = String::new();
            if let Some(pipe) = pipe {
                // What came before an error still helps.
                let _read = std::io::Read::read_to_string(
                    &mut std::io::Read::take(pipe, 4_194_304),
                    &mut text,
                );
            }
            text
        })
    };
    let out = read(out.map(|p| Box::new(p) as _));
    let wrong = read(wrong.map(|p| Box::new(p) as _));
    let began = Instant::now();
    // At most two minutes of 30 ms steps.
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if began.elapsed() > PATIENCE {
            child.kill()?;
            child.wait()?;
            return Err(invalid("GitHub took too long"));
        }
        std::thread::sleep(Duration::from_millis(30));
    };
    let text = out.join().unwrap_or_default();
    if status.success() {
        return Ok(text);
    }
    let wrong = wrong.join().unwrap_or_default();
    let why = wrong.lines().rev().find(|l| !l.trim().is_empty());
    let why: String = why
        .unwrap_or("It did not answer")
        .chars()
        .take(200)
        .collect();
    Err(Error::Invalid(format!("GitHub: {why}")))
}

fn git(folder: Option<&Path>, args: &[&str]) -> Result<String> {
    let mut cmd = Command::new("git");
    if let Some(folder) = folder {
        cmd.arg("-C").arg(folder);
    }
    // Links would be a way out of the folder, and hooks a way to run.
    cmd.args([
        "-c",
        "core.symlinks=false",
        "-c",
        "core.hooksPath=/dev/null",
    ])
    .args([
        "-c",
        "core.fsmonitor=false",
        "-c",
        "protocol.file.allow=user",
    ])
    .args(args)
    .env("GIT_TERMINAL_PROMPT", "0")
    .env("GIT_LFS_SKIP_SMUDGE", "1")
    .env_remove("GIT_DIR");
    run(cmd)
}

fn fresh(folder: &Path) -> bool {
    std::fs::metadata(folder.join(".git/HEAD"))
        .and_then(|m| m.modified())
        .is_ok_and(|at| SystemTime::now().duration_since(at).unwrap_or_default() < FRESH)
}

/// The repository with nothing but its marker files.
fn cache(home: &Path, shop: Shop, address: &str, repo: &str) -> Result<PathBuf> {
    let folder = home
        .join(shop.title().to_lowercase().replace(' ', "-"))
        .join(repo.replace('/', "~"));
    if fresh(&folder) {
        return Ok(folder);
    }
    let parent = folder.parent().ok_or_else(|| invalid("No folder"))?;
    std::fs::create_dir_all(parent)?;
    let new = tempfile::tempdir_in(parent)?;
    let into = new.path().join("repo");
    let into_text = into.to_str().ok_or_else(|| invalid("Unreadable path"))?;
    let clone = [
        "clone",
        "--quiet",
        "--depth",
        "1",
        "--filter=blob:none",
        "--no-checkout",
    ];
    let mut args = clone.to_vec();
    args.extend(["--no-tags", "--", address, into_text]);
    git(None, &args)?;
    let pattern = format!("**/{}", shop.marker());
    let top = format!("/{}", shop.marker());
    git(
        Some(&into),
        &["sparse-checkout", "set", "--no-cone", &pattern, &top],
    )?;
    git(Some(&into), &["checkout", "--quiet"])?;
    if folder.exists() {
        std::fs::remove_dir_all(&folder)?;
    }
    std::fs::rename(&into, &folder)?;
    Ok(folder)
}

fn address(repo: &str) -> String {
    format!("https://github.com/{repo}")
}

/// `name` and `description` from the head of a skill.
fn head(text: &str) -> (Option<String>, String) {
    let mut lines = text.lines();
    if lines.next().map(str::trim) != Some("---") {
        return (None, String::new());
    }
    let (mut name, mut about, mut open) = (None, String::new(), false);
    for line in lines.take(80).take_while(|l| l.trim() != "---") {
        let clean = |v: &str| v.trim().trim_matches(['"', '\'']).to_owned();
        if let Some(value) = line.strip_prefix("name:") {
            name = Some(clean(value));
            open = false;
        } else if let Some(value) = line.strip_prefix("description:") {
            about = clean(value.trim().trim_start_matches(['>', '|', '-']));
            open = true;
        } else if open && line.starts_with(' ') {
            about.push(' ');
            about.push_str(line.trim());
        } else {
            open = false;
        }
    }
    (name, about.trim().to_owned())
}

fn markers(folder: &Path, name: &str) -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = walkdir::WalkDir::new(folder)
        .max_depth(8)
        .into_iter()
        .filter_entry(|e| e.file_name() != ".git")
        .take(20_000)
        .filter_map(std::result::Result::ok)
        .filter(|e| e.file_type().is_file() && e.file_name() == name)
        .filter_map(|e| e.path().strip_prefix(folder).ok().map(Path::to_owned))
        .collect();
    all.sort();
    all.truncate(300);
    all
}

/// Everything of one kind in a repository.
pub(super) fn repo(home: &Path, shop: Shop, repo: &str) -> Result<Vec<Offer>> {
    from(home, shop, &address(repo), repo)
}

pub(super) fn from(home: &Path, shop: Shop, address: &str, repo: &str) -> Result<Vec<Offer>> {
    let folder = cache(home, shop, address, repo)?;
    let by = repo.split('/').next().unwrap_or(repo).to_owned();
    let mut all = Vec::new();
    for marker in markers(&folder, shop.marker()) {
        let Ok(text) = std::fs::read_to_string(folder.join(&marker)) else {
            continue;
        };
        let inside = marker.parent().unwrap_or(Path::new("")).to_string_lossy();
        let link = Some(format!("https://github.com/{repo}/tree/HEAD/{inside}"));
        if shop == Shop::Actions {
            let rows: Vec<ActionRow> = serde_json::from_str(&text).unwrap_or_default();
            all.extend(
                rows.iter()
                    .take(300)
                    .map(|r| action_offer(r, &by, link.clone())),
            );
            continue;
        }
        let own = marker.parent().and_then(Path::file_name);
        let own = own.map_or_else(
            || repo.split('/').next_back().unwrap_or(repo).to_owned(),
            |n| n.to_string_lossy().into_owned(),
        );
        let (name, about) = if shop == Shop::Skills {
            let (name, about) = head(&text);
            (name.unwrap_or_else(|| own.clone()), about)
        } else {
            let Ok(found) = serde_json::from_str::<crate::extensions::Manifest>(&text) else {
                continue;
            };
            (found.name, found.about)
        };
        all.push(Offer {
            shop,
            id: folder_name(&own),
            name,
            about,
            by: by.clone(),
            stars: None,
            link,
            origin: Origin::Repo {
                repo: repo.to_owned(),
                path: inside.into_owned(),
            },
            have: false,
        });
    }
    check(
        !all.is_empty(),
        &format!("{repo} has no {}", shop.title().to_lowercase()),
    )?;
    Ok(all)
}

/// Repositories that people marked for this shop.
pub(super) fn topic(shop: Shop, words: &str) -> Result<Vec<Offer>> {
    let mut cmd = Command::new("gh");
    let words: String = words
        .chars()
        .filter(|c| c.is_alphanumeric() || " -_".contains(*c))
        .take(80)
        .collect();
    cmd.args(["api", "--method", "GET", "search/repositories", "-f"])
        .arg(format!("q={words} topic:{}", shop.topic()))
        .args(["-f", "per_page=50", "-f", "sort=stars"])
        .env("GH_PROMPT_DISABLED", "1");
    let found: Value = serde_json::from_str(&run(cmd)?)?;
    let rows = found.get("items").and_then(Value::as_array);
    Ok(rows
        .into_iter()
        .flatten()
        .filter_map(|row| {
            let text = |key: &str| row.get(key).and_then(Value::as_str);
            let repo = text("full_name")?.to_owned();
            let (by, name) = repo.split_once('/')?;
            Some(Offer {
                shop,
                id: folder_name(name),
                name: name.to_owned(),
                about: text("description").unwrap_or_default().to_owned(),
                by: by.to_owned(),
                stars: row.get("stargazers_count").and_then(Value::as_u64),
                link: text("html_url").map(str::to_owned),
                origin: Origin::Repo {
                    repo: repo.clone(),
                    path: String::new(),
                },
                have: false,
            })
        })
        .collect())
}

/// Copies plain files and folders, within the limits.
pub(super) fn copy(from: &Path, to: &Path) -> Result<()> {
    let (mut files, mut bytes) = (0usize, 0u64);
    check(!to.exists(), "It is there already")?;
    for entry in walkdir::WalkDir::new(from)
        .max_depth(12)
        .into_iter()
        .filter_entry(|e| e.file_name() != ".git")
        .take(FILES.saturating_mul(3))
    {
        let entry = entry.map_err(|e| Error::Invalid(e.to_string()))?;
        let part = entry
            .path()
            .strip_prefix(from)
            .map_err(|_| invalid("Unreadable path"))?;
        let place = to.join(part);
        if entry.file_type().is_dir() {
            std::fs::create_dir_all(&place)?;
        } else if entry.file_type().is_file() {
            files = files.saturating_add(1);
            let size = entry.metadata().map_or(0, |m| m.len());
            bytes = bytes.saturating_add(size);
            check(
                files <= FILES && bytes <= BYTES,
                "It has over 2,000 files or 30 MB",
            )?;
            std::fs::copy(entry.path(), &place)?;
        }
    }
    Ok(())
}

/// One folder of a repository, in a place of its own, and its version.
pub(super) fn folder(
    home: &Path,
    shop: Shop,
    repo: &str,
    path: &str,
) -> Result<(tempfile::TempDir, String)> {
    let cached = cache(home, shop, &address(repo), repo)?;
    take(&cached, shop, path)
}

pub(super) fn take(cached: &Path, shop: Shop, path: &str) -> Result<(tempfile::TempDir, String)> {
    let mut path = path.to_owned();
    if path.is_empty() && !cached.join(shop.marker()).is_file() {
        // It keeps the only one in a folder.
        let all = markers(cached, shop.marker());
        let [only] = all.as_slice() else {
            return Err(invalid(
                "It holds several. Type its owner/name in the search to see them.",
            ));
        };
        path = only
            .parent()
            .unwrap_or(Path::new(""))
            .to_string_lossy()
            .into_owned();
    }
    check(
        !path.contains(['*', '?', '[', '\\', '\n', '!']) && !path.split('/').any(|p| p == ".."),
        "Its folder has an unusual name",
    )?;
    let pattern = if path.is_empty() {
        "/*".to_owned()
    } else {
        format!("/{path}/")
    };
    git(Some(cached), &["sparse-checkout", "add", &pattern])?;
    let commit = git(Some(cached), &["rev-parse", "--short=12", "HEAD"])?;
    let place = tempfile::tempdir()?;
    let into = place.path().join("it");
    copy(&cached.join(&path), &into)?;
    // The folder itself is what is looked at and added.
    for entry in std::fs::read_dir(&into)?.take(FILES) {
        let entry = entry?;
        std::fs::rename(entry.path(), place.path().join(entry.file_name()))?;
    }
    // A file called "it" took its place, and nothing else can be left.
    if into.is_dir() {
        std::fs::remove_dir(&into)?;
    }
    Ok((place, commit.trim().to_owned()))
}

/// Its text files, the most telling first.
pub(super) fn texts(folder: &Path) -> Vec<(String, String)> {
    let mut all: Vec<(String, String)> = walkdir::WalkDir::new(folder)
        .max_depth(8)
        .into_iter()
        .take(FILES)
        .filter_map(std::result::Result::ok)
        .filter(|e| e.file_type().is_file())
        .filter(|e| e.metadata().is_ok_and(|m| m.len() <= 200_000))
        .filter_map(|e| {
            let name = e.path().strip_prefix(folder).ok()?.to_string_lossy();
            Some((name.into_owned(), std::fs::read_to_string(e.path()).ok()?))
        })
        .take(60)
        .collect();
    let rank = |name: &str| match name {
        "SKILL.md" | "extension.json" => 0,
        "README.md" => 1,
        _ => 2,
    };
    all.sort_by(|a, b| rank(&a.0).cmp(&rank(&b.0)).then_with(|| a.0.cmp(&b.0)));
    all
}
