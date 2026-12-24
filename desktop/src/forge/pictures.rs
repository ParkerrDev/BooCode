//! Profile pictures. The initial stands in until one has arrived.
use super::Reply;
use crate::Studio;
use omarchycode::github::forge::{Person, Report, profile};
use rune::{El, Image, ImageCache, SurfaceFit, TextStyle, Waker, el, row, text};
use std::collections::{BTreeMap, BTreeSet};

const HELD: usize = 400;
const ROUND: usize = 24;

#[derive(Default)]
pub struct Pictures {
    cache: Option<ImageCache>,
    held: BTreeMap<String, Image>,
    asked: BTreeSet<String>,
}

impl Pictures {
    pub fn start(&mut self, wake: Waker) {
        self.cache = Some(ImageCache::new(wake));
    }

    /// The addresses not asked for yet, one round of them.
    fn missing<'a>(&mut self, urls: impl Iterator<Item = &'a str>) -> Vec<String> {
        let mut next = Vec::new();
        for url in urls {
            if next.len() >= ROUND || self.asked.len() >= HELD {
                break;
            }
            if self.asked.insert(url.to_owned()) {
                next.push(url.to_owned());
            }
        }
        next
    }

    pub fn keep(&mut self, found: Vec<(String, Vec<u8>)>) {
        let Some(cache) = &self.cache else { return };
        for (url, bytes) in found {
            self.held.insert(url, cache.load(bytes));
        }
    }

    fn get(&self, url: &str) -> Option<&Image> {
        self.held
            .get(url)
            .filter(|image| image.is_ready() && image.error().is_none())
    }
}

fn faces(report: &Report) -> impl Iterator<Item = &Person> {
    let notes = report
        .notes
        .iter()
        .chain(report.remarks.iter().flat_map(|r| &r.notes));
    report
        .item
        .author
        .iter()
        .chain(&report.item.assignees)
        .chain(report.reviewers.iter().map(|r| &r.person))
        .chain(notes.filter_map(|note| note.author.as_ref()))
        .chain(report.commits.iter().filter_map(|c| c.author.as_ref()))
}

impl Studio {
    /// Ask for the pictures of the people on screen that are not held yet.
    pub fn fetch_pictures(&mut self) {
        let state = &mut self.forge;
        if state.pictures.cache.is_none() {
            return;
        }
        let mut urls: Vec<&str> = state.account.avatar().into_iter().collect();
        for page in [&state.pulls, &state.issues] {
            let rows = page.board.iter().flat_map(|board| &board.rows);
            let people = rows.flat_map(|row| row.author.iter().chain(&row.assignees));
            let detail = page.open.iter().filter_map(|open| open.report.as_ref());
            urls.extend(
                detail
                    .flat_map(faces)
                    .chain(people)
                    .filter_map(|person| person.avatar.as_deref()),
            );
        }
        let next = state.pictures.missing(urls.into_iter());
        if !next.is_empty() {
            self.forge_task(move |_| Reply::Pictures(profile::pictures(&next)));
        }
    }

    pub fn face(&self, person: Option<&Person>, size: f32) -> El {
        let login = person.map_or("ghost", |p| p.login.as_str());
        self.portrait(login, person.and_then(|p| p.avatar.as_deref()), size)
    }

    pub fn portrait(&self, login: &str, avatar: Option<&str>, size: f32) -> El {
        let c = self.data.colors;
        if let Some(image) = avatar.and_then(|url| self.forge.pictures.get(url)) {
            return el()
                .w(size)
                .h(size)
                .radius(size / 2.)
                .pixels_fit(image.pixels(), SurfaceFit::Fill);
        }
        let initial: String = login
            .chars()
            .next()
            .into_iter()
            .flat_map(char::to_uppercase)
            .collect();
        row()
            .w(size)
            .h(size)
            .center()
            .radius(size / 2.)
            .fill(c.text.alpha(0.12))
            .child(
                text(initial)
                    .font(TextStyle::new((size * 0.52).max(7.), 600.))
                    .color(c.muted),
            )
    }
}
