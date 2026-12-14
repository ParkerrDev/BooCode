const ORIGIN: &str = "chrome-extension://meipakhdphgdfhonfnkcmeeaobdpaljg/";

mod frame;
mod mcp;
mod review;
mod wire;

use anyhow::{Context, Result, bail, ensure};
use serde_json::json;
use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use tempfile::NamedTempFile;

const HOST: &str = "dev.parkerr.omarchycode";

fn manifest_dir(browser: &str, home: &Path) -> Result<PathBuf> {
    let mac = cfg!(target_os = "macos");
    let config = home.join(if mac {
        "Library/Application Support"
    } else {
        ".config"
    });
    let location = match (browser, mac) {
        ("brave", _) => "BraveSoftware/Brave-Browser",
        ("chrome", true) => "Google/Chrome",
        ("chrome", false) => "google-chrome",
        ("chromium", true) => "Chromium",
        ("chromium", false) => "chromium",
        _ => bail!("choose brave, chrome or chromium"),
    };
    Ok(config.join(location).join("NativeMessagingHosts"))
}

fn install(browser: &str, home: &Path) -> Result<()> {
    let exe = env::current_exe()?;
    let bundle = exe
        .parent()
        .and_then(Path::parent)
        .context("no integration directory")?;
    let ext = bundle.join("browser/extension");
    ensure!(
        ext.join("manifest.json").is_file(),
        "run integrations/build first"
    );
    let dir = manifest_dir(browser, home)?;
    fs::create_dir_all(&dir)?;
    let path = dir.join(format!("{HOST}.json"));
    let record = json!({
        "name": HOST, "description":"P3 Code tab sharing", "type":"stdio",
        "path":exe,"allowed_origins":[ORIGIN]
    });
    let mut manifest = NamedTempFile::new_in(&dir)?;
    serde_json::to_writer_pretty(&mut manifest, &record)?;
    manifest.as_file().sync_all()?;
    manifest.persist(&path)?;
    writeln!(
        io::stdout(),
        "Load unpacked in {browser} and select {}",
        ext.display()
    )?;
    Ok(())
}

fn main() -> Result<()> {
    let home = PathBuf::from(env::var_os("HOME").context("HOME is not set")?);
    ensure!(home.is_absolute(), "HOME must be absolute");
    let args: Vec<_> = env::args().skip(1).take(3).collect();
    let socket = home.join(".cache/omarchycode/browser.sock");
    match args.as_slice() {
        [action] if action == ORIGIN => wire::host(&socket)?,
        [action, browser] if action == "install" => install(browser, &home)?,
        [action] if action == "mcp" => mcp::serve(&socket)?,
        [action] | [action, _] => {
            let result = wire::call(&socket, action, args.get(1).map(String::as_str))?;
            writeln!(io::stdout(), "{result}")?;
        }
        [] => {
            bail!(
                "choose install BROWSER, snapshot, click LINK_ID, follow LINK_ID, up, down, top, bottom or mcp"
            )
        }
        _ => bail!("invalid browser action"),
    }
    Ok(())
}
