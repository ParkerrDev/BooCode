use crate::{Result, git::bounded};
use std::path::Path;

/// The most files a folder lists, and how deep a plain folder is read.
const FILES: usize = 40_000;
const DEPTH: usize = 6;

/// The files under a working folder, relative to it: what Git tracks or would
/// add, or a bounded walk where there is no repository.
///
/// # Errors
///
/// Fails when the folder cannot be read.
pub fn folder_files(root: &Path) -> Result<Vec<String>> {
    let arguments = [
        "ls-files",
        "-z",
        "--cached",
        "--others",
        "--exclude-standard",
    ];
    let mut files = match bounded(root, &arguments, 6, 8 * 1024 * 1024) {
        Ok(out) => String::from_utf8_lossy(&out)
            .split('\0')
            .filter(|path| !path.is_empty())
            .take(FILES)
            .map(str::to_owned)
            .collect(),
        Err(_) => walk(root)?,
    };
    files.sort_unstable();
    files.dedup();
    Ok(files)
}

fn walk(root: &Path) -> Result<Vec<String>> {
    let mut files = Vec::new();
    let mut level = vec![root.to_path_buf()];
    for depth in 0..DEPTH {
        let mut next = Vec::new();
        for folder in level {
            let entries = match std::fs::read_dir(&folder) {
                Ok(entries) => entries,
                Err(error) if depth == 0 => return Err(error.into()),
                Err(_) => continue,
            };
            for entry in entries.flatten().take(FILES) {
                let hidden = entry.file_name().to_string_lossy().starts_with('.');
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                if hidden || kind.is_symlink() {
                    continue;
                }
                if kind.is_dir() {
                    next.push(entry.path());
                } else if let Ok(path) = entry.path().strip_prefix(root)
                    && let Some(path) = path.to_str()
                {
                    files.push(path.to_owned());
                }
                if files.len() >= FILES {
                    return Ok(files);
                }
            }
        }
        level = next;
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::folder_files;

    #[test]
    fn a_plain_folder_lists_its_files_without_hidden_ones() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        std::fs::create_dir_all(dir.path().join("src"))?;
        std::fs::write(dir.path().join("src/main.rs"), "")?;
        std::fs::write(dir.path().join(".secret"), "")?;
        assert_eq!(folder_files(dir.path())?, ["src/main.rs"]);
        Ok(())
    }
}
