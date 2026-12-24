//! The tools that do part of their work in this process: listing profiles,
//! opening web apps, writing screenshots and PDFs to files, checking upload
//! paths, and downloading video with yt-dlp.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use base64::Engine;
use serde_json::{Map, Value, json};

use crate::client;
use crate::mcp::{Answer, Outcome, Server, timeout_for};
use crate::paths;

/// Runs a local tool by name.
#[must_use]
pub fn run(s: &Server, name: &str, args: &Map<String, Value>) -> Outcome {
    match name {
        "browsers" => browsers(s),
        "webapp_open" => webapp(s, args),
        "screenshot" => screenshot(s, args),
        "pdf" => pdf(s, args),
        "upload" => upload(s, args),
        "download_video" => video(s, args),
        "batch" => crate::extra::batch(s, args),
        _ => Outcome::error(format!("no local tool {name}")),
    }
}

fn browser(args: &Map<String, Value>) -> Option<&str> {
    args.get("browser").and_then(Value::as_str)
}

fn without(args: &Map<String, Value>, keys: &[&str]) -> Map<String, Value> {
    let mut m = args.clone();
    for k in keys {
        m.remove(*k);
    }
    m
}

/// `~` and `~/...` as the home folder; anything else must be absolute.
///
/// # Errors
/// When the path is relative.
pub fn expand(path: &str) -> Result<PathBuf, String> {
    let home = || paths::home().map_err(|e| e.to_string());
    let p = if path == "~" {
        home()?
    } else if let Some(rest) = path.strip_prefix("~/") {
        home()?.join(rest)
    } else {
        PathBuf::from(path)
    };
    if p.is_absolute() {
        Ok(p)
    } else {
        Err(format!("{path}: give an absolute path (or one starting with ~/)"))
    }
}

/// A program by name on the PATH, then in the folders given.
#[must_use]
pub fn find_program(name: &str, extra: &[&str]) -> Option<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let dirs = std::env::split_paths(&path)
        .take(200)
        .chain(extra.iter().map(PathBuf::from));
    for dir in dirs {
        let candidate = dir.join(name);
        if fs::metadata(&candidate).is_ok_and(|m| {
            m.is_file() && std::os::unix::fs::PermissionsExt::mode(&m.permissions()) & 0o111 != 0
        }) {
            return Some(candidate);
        }
    }
    None
}

fn browsers(s: &Server) -> Outcome {
    let live = client::discover(&s.socket_dir);
    let list: Vec<Value> = live.iter().map(|l| l.info.clone()).collect();
    let mut o = Outcome::json(&json!({ "browsers": list, "default": "agents", "socket_dir": s.socket_dir }));
    if live.is_empty() {
        o.content
            .push(json!({ "type": "text", "text": "The agents workspace starts on the first tab command." }));
    }
    o
}

/// The socket name of the profile the Omarchy web apps share.
const WEBAPPS: &str = "webapps";

fn webapp(s: &Server, args: &Map<String, Value>) -> Outcome {
    let url = args.get("url").and_then(Value::as_str).unwrap_or("");
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Outcome::error("webapp_open takes an http or https URL");
    }
    if args.get("personal").and_then(Value::as_bool) != Some(true) {
        let mut params = Map::new();
        params.insert("url".to_owned(), json!(url));
        params.insert("popup".to_owned(), json!(true));
        params.insert("focused".to_owned(), json!(false));
        return match s.ext(None, "window_open", &params, Duration::from_secs(20)) {
            Ok(mut a) => {
                if let Some(obj) = a.result.as_object_mut() {
                    obj.insert("browser".to_owned(), json!(a.live.name));
                    obj.insert("opened".to_owned(), json!(url));
                }
                s.answered("webapp_open", a)
            }
            Err(e) => Outcome::error(e),
        };
    }
    personal_webapp(s, url)
}

fn personal_webapp(s: &Server, url: &str) -> Outcome {
    let Some(launcher) = find_program("omarchy-launch-webapp", &["/usr/share/omarchy/bin"]) else {
        return Outcome::error("omarchy-launch-webapp is not installed: use tab_open or window_open");
    };
    let before: Vec<String> = client::discover(&s.socket_dir)
        .into_iter()
        .map(|l| l.name)
        .collect();
    let child = Command::new(&launcher)
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    let mut child = match child {
        Ok(c) => c,
        Err(e) => return Outcome::error(format!("{}: {e}", launcher.display())),
    };
    // The launcher hands over to the browser and returns, or becomes it.
    thread::spawn(move || child.wait());
    // The web apps share one profile: when it is running already, the app
    // opens as a new window in it, and no new socket appears.
    if before.iter().any(|n| n == WEBAPPS) {
        thread::sleep(Duration::from_secs(2));
        return Outcome::json(
            &json!({ "opened": url, "browser": WEBAPPS, "note": "opened in the web apps' shared profile: find its tab with tabs and browser \"webapps\"" }),
        );
    }
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(15) {
        let now = client::discover(&s.socket_dir);
        if let Some(new) = now.iter().find(|l| !before.contains(&l.name)) {
            return Outcome::json(&json!({ "opened": url, "browser": new.name, "info": new.info }));
        }
        thread::sleep(Duration::from_millis(500));
    }
    Outcome::json(
        &json!({ "opened": url, "browser": null, "note": "no new profile connected in 15 s: its browser may not have loaded the extension yet (call browsers)" }),
    )
}

fn decode(data: &Value) -> Result<Vec<u8>, String> {
    let s = data.as_str().ok_or("the browser sent no data")?;
    base64::engine::general_purpose::STANDARD
        .decode(s)
        .map_err(|e| format!("bad data from the browser: {e}"))
}

fn write_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| format!("{}: no folder", path.display()))?;
    if !parent.is_dir() {
        return Err(format!("{}: no such folder", parent.display()));
    }
    fs::write(path, bytes).map_err(|e| format!("{}: {e}", path.display()))
}

fn ask(s: &Server, name: &str, args: &Map<String, Value>, strip: &[&str]) -> Result<Answer, Outcome> {
    let mut params = without(args, strip);
    params.remove("browser");
    s.ext(browser(args), name, &params, timeout_for(name, args))
        .map_err(Outcome::error)
}

fn screenshot(s: &Server, args: &Map<String, Value>) -> Outcome {
    let path = match args.get("path").and_then(Value::as_str).map(expand).transpose() {
        Ok(p) => p,
        Err(e) => return Outcome::error(e),
    };
    let a = match ask(s, "screenshot", args, &["path"]) {
        Ok(a) => a,
        Err(o) => return o,
    };
    let mut saved = None;
    if let Some(p) = path {
        let written =
            decode(a.result.pointer("/image/data").unwrap_or(&Value::Null)).and_then(|b| write_file(&p, &b));
        if let Err(e) = written {
            return Outcome::error(e);
        }
        saved = Some(p);
    }
    let mut o = s.answered("screenshot", a);
    if let Some(p) = saved {
        o.content
            .push(json!({ "type": "text", "text": format!("saved to {}", p.display()) }));
    }
    o
}

fn slug(title: &str) -> String {
    let s: String = title
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '-' { c } else { '-' })
        .take(60)
        .collect();
    let s = s.trim_matches('-').to_owned();
    if s.is_empty() { "page".to_owned() } else { s }
}

fn unique(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let first = dir.join(format!("{stem}.{ext}"));
    if !first.exists() {
        return first;
    }
    (2..1000u32)
        .map(|n| dir.join(format!("{stem}-{n}.{ext}")))
        .find(|p| !p.exists())
        .unwrap_or(first)
}

fn pdf(s: &Server, args: &Map<String, Value>) -> Outcome {
    let given = match args.get("path").and_then(Value::as_str).map(expand).transpose() {
        Ok(p) => p,
        Err(e) => return Outcome::error(e),
    };
    let a = match ask(s, "pdf", args, &["path"]) {
        Ok(a) => a,
        Err(o) => return o,
    };
    let bytes = match decode(a.result.get("pdf").unwrap_or(&Value::Null)) {
        Ok(b) => b,
        Err(e) => return Outcome::error(e),
    };
    let path = if let Some(p) = given {
        p
    } else {
        let title = a.tab.get("title").and_then(Value::as_str).unwrap_or("page");
        match paths::home() {
            Ok(h) => unique(&h.join("Downloads"), &slug(title), "pdf"),
            Err(e) => return Outcome::error(e.to_string()),
        }
    };
    if let Err(e) = write_file(&path, &bytes) {
        return Outcome::error(e);
    }
    let mut o = s.answered(
        "pdf",
        Answer {
            result: json!({ "file": path, "bytes": bytes.len() }),
            ..a
        },
    );
    o.sensitive = false;
    o
}

/// Each upload path must be an existing file; they go to the browser absolute.
///
/// # Errors
/// With the first path that is not a file.
pub fn upload_paths(files: &[Value]) -> Result<Vec<String>, String> {
    files
        .iter()
        .map(|f| {
            let p = expand(f.as_str().unwrap_or(""))?;
            let real = fs::canonicalize(&p).map_err(|e| format!("{}: {e}", p.display()))?;
            if real.is_file() {
                Ok(real.to_string_lossy().into_owned())
            } else {
                Err(format!("{} is not a file", p.display()))
            }
        })
        .collect()
}

fn upload(s: &Server, args: &Map<String, Value>) -> Outcome {
    let files = args
        .get("files")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if files.is_empty() {
        return Outcome::error("files is empty");
    }
    let paths = match upload_paths(&files) {
        Ok(p) => p,
        Err(e) => return Outcome::error(e),
    };
    let mut params = without(args, &["browser"]);
    params.insert("files".to_owned(), json!(paths));
    match s.ext(browser(args), "upload", &params, timeout_for("upload", args)) {
        Ok(a) => s.answered("upload", a),
        Err(e) => Outcome::error(e),
    }
}

fn video_url(s: &Server, args: &Map<String, Value>) -> Result<(String, Option<String>), String> {
    if let Some(u) = args.get("url").and_then(Value::as_str) {
        return Ok((u.to_owned(), None));
    }
    let a = s.ext(
        browser(args),
        "tab_info",
        &without(args, &["browser", "dir", "playlist", "timeout_s"]),
        Duration::from_secs(20),
    )?;
    let url = a
        .tab
        .get("url")
        .or_else(|| a.result.pointer("/tab/url"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    Ok((url, Some(a.live.name)))
}

/// The yt-dlp arguments: Omarchy's own choices, printing the final path.
#[must_use]
pub fn ytdlp_args(url: &str, dir: &Path, playlist: bool) -> Vec<String> {
    let mut a: Vec<String> = vec![
        if playlist {
            "--yes-playlist"
        } else {
            "--no-playlist"
        }
        .to_owned(),
        "--no-simulate".to_owned(),
        "--quiet".to_owned(),
        "--no-warnings".to_owned(),
        "--no-progress".to_owned(),
        "--no-exec".to_owned(),
        "--paths".to_owned(),
        dir.to_string_lossy().into_owned(),
        "-o".to_owned(),
        "%(title)s.%(ext)s".to_owned(),
        "--print".to_owned(),
        "after_move:filepath".to_owned(),
    ];
    a.push("--".to_owned());
    a.push(url.to_owned());
    a
}

fn video(s: &Server, args: &Map<String, Value>) -> Outcome {
    let (url, from) = match video_url(s, args) {
        Ok(v) => v,
        Err(e) => return Outcome::error(e),
    };
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Outcome::error(format!("not a web address to download from: {url}"));
    }
    let Some(ytdlp) = find_program("yt-dlp", &["/usr/bin", "/usr/local/bin"]) else {
        return Outcome::error("yt-dlp is not installed (omarchy: it comes with the yt-dlp package)");
    };
    let dir = match args.get("dir").and_then(Value::as_str).map_or_else(
        || paths::home().map(|h| h.join("Videos")).map_err(|e| e.to_string()),
        expand,
    ) {
        Ok(d) => d,
        Err(e) => return Outcome::error(e),
    };
    if let Err(e) = fs::create_dir_all(&dir) {
        return Outcome::error(format!("{}: {e}", dir.display()));
    }
    let limit = Duration::from_secs(args.get("timeout_s").and_then(Value::as_u64).unwrap_or(1800));
    let playlist = args.get("playlist").and_then(Value::as_bool).unwrap_or(false);
    let mut o = match run_ytdlp(&ytdlp, &ytdlp_args(&url, &dir, playlist), limit) {
        Ok(files) => Outcome::json(&json!({ "url": url, "files": files, "dir": dir })),
        Err(e) => Outcome::error(e),
    };
    o.browser = from;
    o.tab_url = Some(url);
    o
}

/// Runs yt-dlp to the end or the time limit; the files it printed.
fn run_ytdlp(program: &Path, args: &[String], limit: Duration) -> Result<Vec<String>, String> {
    let out_file = tempfile::NamedTempFile::new().map_err(|e| e.to_string())?;
    let err_file = tempfile::NamedTempFile::new().map_err(|e| e.to_string())?;
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(out_file.reopen().map_err(|e| e.to_string())?)
        .stderr(err_file.reopen().map_err(|e| e.to_string())?)
        .spawn()
        .map_err(|e| format!("{}: {e}", program.display()))?;
    let start = Instant::now();
    let status = loop {
        if let Some(st) = child.try_wait().map_err(|e| e.to_string())? {
            break st;
        }
        if start.elapsed() >= limit {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("yt-dlp did not finish in {} s", limit.as_secs()));
        }
        thread::sleep(Duration::from_millis(250));
    };
    let printed = fs::read_to_string(out_file.path()).unwrap_or_default();
    let files: Vec<String> = printed
        .lines()
        .filter(|l| !l.trim().is_empty())
        .take(1000)
        .map(str::to_owned)
        .collect();
    if status.success() && !files.is_empty() {
        return Ok(files);
    }
    let err = fs::read_to_string(err_file.path()).unwrap_or_default();
    let tail: String = err.lines().rev().take(5).collect::<Vec<_>>().join(" / ");
    Err(format!("yt-dlp failed ({status}): {tail}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_expand() -> Result<(), String> {
        let home = paths::home().map_err(|e| e.to_string())?;
        assert_eq!(expand("~/x")?, home.join("x"));
        assert_eq!(expand("/a/b")?, PathBuf::from("/a/b"));
        assert!(expand("rel/x").is_err());
        Ok(())
    }

    #[test]
    fn upload_needs_files() -> Result<(), Box<dyn std::error::Error>> {
        let t = tempfile::tempdir()?;
        let f = t.path().join("a.txt");
        fs::write(&f, "x")?;
        let ok = upload_paths(&[json!(f.to_string_lossy())])?;
        assert_eq!(ok.len(), 1);
        assert!(
            upload_paths(&[json!(t.path().to_string_lossy())]).is_err(),
            "a folder is not a file"
        );
        assert!(upload_paths(&[json!("relative.txt")]).is_err());
        assert!(upload_paths(&[json!(t.path().join("missing").to_string_lossy())]).is_err());
        Ok(())
    }

    #[test]
    fn ytdlp_arguments_end_with_the_url() {
        let a = ytdlp_args("https://v.example/x", Path::new("/home/u/Videos"), false);
        assert_eq!(a.last().map(String::as_str), Some("https://v.example/x"));
        assert!(a.iter().any(|s| s == "--no-playlist"));
        assert!(a.windows(2).any(|w| w.first().map(String::as_str) == Some("--")
            && w.get(1).map(String::as_str) == Some("https://v.example/x")));
    }

    #[test]
    fn names_for_files() -> Result<(), Box<dyn std::error::Error>> {
        assert_eq!(slug("A Page: Title!"), "A-Page--Title");
        assert_eq!(slug("///"), "page");
        let t = tempfile::tempdir()?;
        fs::write(t.path().join("p.pdf"), "x")?;
        assert_eq!(unique(t.path(), "p", "pdf"), t.path().join("p-2.pdf"));
        Ok(())
    }

    #[test]
    fn programs_are_found() {
        assert!(find_program("sh", &["/bin", "/usr/bin"]).is_some());
        assert!(find_program("surely-not-a-program-here", &[]).is_none());
    }
}
