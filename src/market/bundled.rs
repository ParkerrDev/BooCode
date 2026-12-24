//! Extensions that come with the app. They are examples too: agents read
//! them to learn how one is made.
use super::{Offer, Origin, Shop};
use crate::{Result, extensions::Manifest, rpc::invalid};
use std::path::Path;

type Files = &'static [(&'static str, &'static str)];

macro_rules! file {
    ($path:literal) => {
        include_str!(concat!("../../extensions/", $path))
    };
}

const ALL: [(&str, Files); 4] = [
    (
        "blink-lights",
        &[
            ("extension.json", file!("blink-lights/extension.json")),
            ("blink.sh", file!("blink-lights/blink.sh")),
        ],
    ),
    (
        "disk-watch",
        &[
            ("extension.json", file!("disk-watch/extension.json")),
            ("look.sh", file!("disk-watch/look.sh")),
        ],
    ),
    (
        "git-pulse",
        &[
            ("extension.json", file!("git-pulse/extension.json")),
            ("pulse.sh", file!("git-pulse/pulse.sh")),
        ],
    ),
    ("zen", &[("extension.json", file!("zen/extension.json"))]),
];

pub(super) fn offers() -> Result<Vec<Offer>> {
    ALL.iter()
        .filter_map(|(id, files)| Some((id, files.first()?.1)))
        .map(|(id, text)| {
            let found: Manifest = serde_json::from_str(text)?;
            Ok(Offer {
                shop: Shop::Extensions,
                id: (*id).into(),
                name: found.name,
                about: found.about,
                by: found.author,
                stars: None,
                link: None,
                origin: Origin::Bundled((*id).into()),
                have: false,
            })
        })
        .collect()
}

pub(super) fn write(id: &str, folder: &Path) -> Result<()> {
    let (_, files) = ALL
        .iter()
        .find(|(name, _)| *name == id)
        .ok_or_else(|| invalid("There is no such extension"))?;
    for (name, text) in *files {
        std::fs::write(folder.join(name), text)?;
    }
    Ok(())
}
