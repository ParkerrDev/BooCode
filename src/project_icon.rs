//! The picture a project already carries: its favicon or app icon, found where
//! T3 Code looks for one. Only files inside the project are read.
use std::{
    fs::File,
    io::Read,
    path::{Component, Path, PathBuf},
};

/// Where a picture is looked for, the best one first.
const PLACES: [&str; 48] = [
    "favicon.svg",
    "favicon.ico",
    "favicon.png",
    "public/favicon.svg",
    "public/favicon.ico",
    "public/favicon.png",
    "web/public/favicon.svg",
    "web/public/favicon.ico",
    "web/public/favicon.png",
    "app/favicon.ico",
    "app/favicon.png",
    "app/icon.svg",
    "app/icon.png",
    "app/icon.ico",
    "src/favicon.ico",
    "src/favicon.svg",
    "src/app/favicon.ico",
    "src/app/icon.svg",
    "src/app/icon.png",
    "assets/icon.svg",
    "assets/icon.png",
    "assets/logo.svg",
    "assets/logo.png",
    ".idea/icon.svg",
    "Resources/AppIcon.icns",
    "AppIcon.icns",
    "web/favicon.svg",
    "web/favicon.ico",
    "web/favicon.png",
    "static/favicon.svg",
    "static/favicon.ico",
    "static/favicon.png",
    "src/lib/assets/favicon.svg",
    "src-tauri/icons/icon.png",
    "desktop/assets/icon.svg",
    "desktop/assets/icon.png",
    "docs/favicon.svg",
    "docs/favicon.ico",
    "docs/favicon.png",
    "site/favicon.svg",
    "site/favicon.ico",
    "site/favicon.png",
    "extension/icons/icon.svg",
    "extension/icons/128.png",
    "icon.svg",
    "icon.png",
    "logo.svg",
    "logo.png",
];
/// Pages that may name one.
const PAGES: [&str; 6] = [
    "index.html",
    "public/index.html",
    "src/index.html",
    "web/index.html",
    "app/root.tsx",
    "src/routes/__root.tsx",
];
const PICTURE: u64 = 2 * 1024 * 1024;
const PAGE: u64 = 256 * 1024;
const LINKS: usize = 64;
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";

/// A file inside the project, however its links lead there.
fn read(root: &Path, relative: &Path, limit: u64) -> Option<Vec<u8>> {
    let path = root.join(relative).canonicalize().ok()?;
    let file = path
        .starts_with(root)
        .then(|| File::open(&path).ok())
        .flatten()?;
    let about = file.metadata().ok()?;
    if !about.is_file() || about.len() == 0 || about.len() > limit {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(limit).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

fn number(bytes: &[u8]) -> Option<usize> {
    let four: [u8; 4] = bytes.get(..4)?.try_into().ok()?;
    usize::try_from(u32::from_be_bytes(four)).ok()
}

/// The largest PNG in a Mac icon file.
fn largest(icns: &[u8]) -> Option<Vec<u8>> {
    let mut rest = icns.get(8..)?;
    let mut best: Option<&[u8]> = None;
    for _ in 0..64 {
        let Some(size) = rest.get(4..).and_then(number).filter(|n| *n > 8) else {
            break;
        };
        let picture = rest.get(8..size).filter(|p| p.starts_with(PNG));
        if picture.map_or(0, <[u8]>::len) > best.map_or(0, <[u8]>::len) {
            best = picture;
        }
        let Some(next) = rest.get(size..) else { break };
        rest = next;
    }
    best.map(<[u8]>::to_vec)
}

/// What an attribute of an HTML tag says.
fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let at = tag.find(&format!("{name}="))?;
    let value = tag.get(at..)?.split_once('=')?.1;
    let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    value.get(1..)?.split(quote).next()
}

/// The files a page names as its icon.
fn links(page: &str) -> Vec<PathBuf> {
    page.split("<link")
        .skip(1)
        .take(LINKS)
        .filter_map(|rest| rest.split('>').next())
        .filter(|tag| {
            attribute(tag, "rel")
                .is_some_and(|rel| rel.split_whitespace().any(|word| word.ends_with("icon")))
        })
        .filter_map(|tag| attribute(tag, "href"))
        .filter(|href| !href.contains(':') && !href.starts_with("//"))
        .filter_map(|href| href.split(['?', '#']).next())
        .map(|href| PathBuf::from(href.trim_start_matches(['/', '.'])))
        .filter(|path| path.components().all(|c| matches!(c, Component::Normal(_))))
        .collect()
}

fn picture(root: &Path, relative: &Path) -> Option<Vec<u8>> {
    let bytes = read(root, relative, PICTURE)?;
    if relative.extension().is_some_and(|e| e == "icns") {
        return largest(&bytes);
    }
    Some(bytes)
}

fn linked(root: &Path) -> Option<Vec<u8>> {
    PAGES.iter().find_map(|page| {
        let bytes = read(root, Path::new(page), PAGE)?;
        let beside = Path::new(page).parent().unwrap_or(Path::new(""));
        links(&String::from_utf8_lossy(&bytes))
            .iter()
            .flat_map(|link| [Path::new("public").join(link), beside.join(link)])
            .find_map(|path| picture(root, &path))
    })
}

/// The project's own icon as an image file's bytes, when it has one.
#[must_use]
pub fn find(root: &str) -> Option<Vec<u8>> {
    let root = Path::new(root).canonicalize().ok()?;
    PLACES
        .iter()
        .find_map(|place| picture(&root, Path::new(place)))
        .or_else(|| linked(&root))
}

#[cfg(test)]
mod tests {
    use super::{PNG, find};
    use std::{fs, io::Result, os::unix::fs::symlink};

    #[test]
    fn the_first_known_place_wins_and_nothing_outside_is_read() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let outside = tempfile::NamedTempFile::new()?;
        fs::write(outside.path(), "secret")?;
        let root = dir.path().join("site");
        fs::create_dir_all(root.join("public"))?;
        let text = root.to_string_lossy().into_owned();
        assert_eq!(find(&text), None);
        symlink(outside.path(), root.join("favicon.svg"))?;
        assert_eq!(find(&text), None);
        fs::write(root.join("logo.png"), "logo")?;
        assert_eq!(find(&text).as_deref(), Some(b"logo".as_slice()));
        fs::write(root.join("public/favicon.ico"), "icon")?;
        assert_eq!(find(&text).as_deref(), Some(b"icon".as_slice()));
        Ok(())
    }

    #[test]
    fn a_page_can_name_the_icon() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let text = dir.path().to_string_lossy().into_owned();
        fs::create_dir_all(dir.path().join("public/art"))?;
        fs::write(dir.path().join("public/art/mark.svg"), "mark")?;
        let page = |href: &str| {
            format!(
                "<link rel=\"stylesheet\" href=\"/a.css\"><link rel='shortcut icon' href='{href}'>"
            )
        };
        for bad in ["https://example.com/a.svg", "//cdn/a.svg", "/../../a.svg"] {
            fs::write(dir.path().join("index.html"), page(bad))?;
            assert_eq!(find(&text), None, "{bad}");
        }
        fs::write(dir.path().join("index.html"), page("/art/mark.svg?v=2"))?;
        assert_eq!(find(&text).as_deref(), Some(b"mark".as_slice()));
        Ok(())
    }

    #[test]
    fn a_mac_icon_gives_its_largest_picture() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let part = |extra: &[u8]| {
            let body = [PNG, extra].concat();
            let size = u32::try_from(body.len().saturating_add(8)).unwrap_or(0);
            [b"ic07".as_slice(), &size.to_be_bytes(), &body].concat()
        };
        let file = [b"icns\0\0\0\0".to_vec(), part(b"a"), part(b"large")].concat();
        fs::write(dir.path().join("AppIcon.icns"), file)?;
        let found = find(&dir.path().to_string_lossy());
        assert_eq!(found, Some([PNG, b"large"].concat()));
        Ok(())
    }
}
