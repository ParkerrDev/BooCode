//! What the program was asked to open.
use crate::model::Page;
use anyhow::{Result, bail, ensure};

pub const USAGE: &str = "omarchycode-terminal [THREAD|LINK...]
  --page usage|changes [THREAD]   Open on that page
  --from-desktop                  A window of the desktop app opened it
  --sample [NAME]                 Invented threads: all, empty, asking, many, panes, usage, changes
  --help";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Args {
    /// Numbers or links, in the order of their panes.
    pub threads: Vec<String>,
    pub page: Page,
    pub from_desktop: bool,
    pub sample: Option<String>,
    pub help: bool,
}

pub fn parse(args: &[String]) -> Result<Args> {
    let mut found = Args::default();
    let mut rest = args.iter().peekable();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--from-desktop" => found.from_desktop = true,
            "--help" | "-h" => found.help = true,
            "--sample" => {
                let name = rest.next_if(|next| !next.starts_with('-'));
                found.sample = Some(name.cloned().unwrap_or_default());
            }
            "--page" => {
                found.page = match rest.next().map(String::as_str) {
                    Some("usage") => Page::Usage,
                    Some("changes") => Page::Changes,
                    _ => bail!("Use --page usage or --page changes"),
                }
            }
            other if other.starts_with('-') => bail!("Unknown option {other}\n{USAGE}"),
            _ => found.threads.push(arg.clone()),
        }
    }
    ensure!(
        found.threads.len() <= super::saved::MAX_PANES,
        "Open up to four threads at once"
    );
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(words: &str) -> Result<Args> {
        parse(
            &words
                .split_whitespace()
                .map(str::to_owned)
                .collect::<Vec<_>>(),
        )
    }

    #[test]
    fn threads_pages_and_samples_are_told_apart() -> Result<()> {
        let found = read("--from-desktop --page changes 7")?;
        assert!(found.from_desktop && found.page == Page::Changes);
        assert_eq!(found.threads, ["7"]);
        assert_eq!(read("--sample")?.sample.as_deref(), Some(""));
        assert_eq!(read("--sample many")?.sample.as_deref(), Some("many"));
        assert_eq!(read("1 2 3 4")?.threads.len(), 4);
        for wrong in ["1 2 3 4 5", "--page", "--page threads", "--other"] {
            assert!(read(wrong).is_err(), "{wrong}");
        }
        Ok(())
    }
}
