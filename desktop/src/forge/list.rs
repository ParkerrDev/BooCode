//! The rows of both lists, in T3 Code's two lines.
use super::{
    Input, Page, act,
    marks::{EYE, LOCK, OPEN, TALK, draw, phase, wait},
    page::github_mark,
    parts::{MONO, STRONG, TINY, ago, changed, label},
};
use crate::{
    Studio,
    controls::{LABEL, button},
    theme::Colors,
};
use omarchycode::github::forge::{Band, Board, Item, Kind, Part, Phase, bands};
use rune::{El, col, el, row, text};

fn header(mark: El, words: &str, count: usize, c: Colors) -> El {
    row()
        .h(32.)
        .px(12.)
        .gap(6.)
        .center_y()
        .child(mark)
        .child(text(words.to_owned()).font(STRONG).color(c.muted))
        .child(text(count.to_string()).font(TINY).color(c.muted.alpha(0.7)))
        .child(el().h(1.).ml(4.).grow(1.).fill(c.text.alpha(0.08)))
}

fn band_mark(band: Band, c: Colors) -> El {
    draw(
        match band {
            Band::Authored => &OPEN,
            Band::Reviewing => &EYE,
            Band::Others => &TALK,
        },
        14.,
        c.muted,
    )
}

fn time(item: &Item, c: Colors) -> El {
    text(ago(item.updated)).font(TINY).color(c.muted)
}

impl Studio {
    pub(super) fn fill_rows(&self, mut list: El, page: &Page, board: &Board, kind: Kind) -> El {
        let c = self.data.colors;
        let open = page.open.as_ref();
        let chosen = |item: &Item| {
            open.is_some_and(|o| o.number == item.number && o.repo.eq_ignore_ascii_case(&item.repo))
        };
        if kind == Kind::Issue {
            let projects: std::collections::BTreeSet<_> =
                board.rows.iter().map(|r| r.repo.as_str()).collect();
            let plural = if projects.len() == 1 { "" } else { "s" };
            let words = format!("GitHub · {} project{plural}", projects.len());
            list = list.child(header(github_mark(14., c), &words, board.rows.len(), c));
            for (at, item) in board.rows.iter().enumerate() {
                if at > 0 {
                    list = list.child(el().h(1.).mx(12.).fill(c.text.alpha(0.05)));
                }
                list = list.child(self.item_row(item, projects.len() > 1, chosen(item)));
            }
            return list;
        }
        let grouped = page.scope.part == Part::All;
        let single = board
            .rows
            .iter()
            .all(|r| Some(&r.repo) == board.rows.first().map(|f| &f.repo));
        for (band, rows) in bands(&board.rows, &board.viewer, page.scope.order) {
            if grouped {
                list = list.child(header(band_mark(band, c), band.label(), rows.len(), c));
            }
            for item in rows {
                list = list.child(self.item_row(item, !single, chosen(item)));
            }
        }
        list
    }

    fn item_row(&self, item: &Item, repo: bool, chosen: bool) -> El {
        let c = self.data.colors;
        let shown = if item.conflicting && item.phase == Phase::Open {
            draw(
                &super::marks::WARNING,
                16.,
                super::marks::Tone::Bad.color(c),
            )
        } else {
            let (mark, tone) = phase(item.kind, item.phase);
            draw(mark, 16., tone.color(c))
        };
        let name = format!("{} #{} {}", item.phase.label(), item.number, item.title);
        let input = Input::Open(item.kind, item.repo.clone(), item.number);
        let mut line = button(
            format!("forge-{}-{}", item.repo, item.number),
            name,
            c,
            act(input),
        )
        .h(56.)
        .w_full()
        .px(12.)
        .gap(9.)
        .radius(c.round(6.))
        .a11y_selected(chosen);
        if chosen {
            line = line.fill(c.text.alpha(0.09));
        }
        line.child(col().h(36.).pt(1.).child(shown)).child(
            col()
                .grow(1.)
                .shrink()
                .min_w(0.)
                .gap(3.)
                .child(self.first_line(item))
                .child(self.second_line(item, repo)),
        )
    }

    fn first_line(&self, item: &Item) -> El {
        let c = self.data.colors;
        let mut line = row()
            .h(19.)
            .gap(6.)
            .center_y()
            .child(
                text(item.title.clone())
                    .font(LABEL)
                    .color(c.text)
                    .min_w(0.)
                    .shrink()
                    .truncate(),
            )
            .child(text(format!("#{}", item.number)).font(MONO).color(c.muted));
        if item.private {
            line = line.child(draw(&LOCK, 12., c.muted));
        }
        line = line.child(el().grow(1.));
        if item.kind == Kind::Pull {
            return line.child(changed(item.added, item.removed, c));
        }
        for person in item.assignees.iter().take(3) {
            line = line.child(self.face(Some(person), 14.));
        }
        if item.comments > 0 {
            line = line
                .child(draw(&TALK, 12., c.muted))
                .child(text(item.comments.to_string()).font(TINY).color(c.muted));
        }
        line
    }

    fn second_line(&self, item: &Item, repo: bool) -> El {
        let c = self.data.colors;
        let login = item.author.as_ref().map_or("ghost", |p| p.login.as_str());
        let small = |words: &str| {
            text(words.to_owned())
                .font(TINY)
                .color(c.muted)
                .min_w(0.)
                .shrink()
                .truncate()
        };
        let mut line = row()
            .h(17.)
            .gap(6.)
            .center_y()
            .child(self.face(item.author.as_ref(), 14.))
            .child(small(login).max_w(140.));
        if repo {
            line = line.child(small(&item.repo));
        }
        for (at, held) in item.labels.iter().take(3).enumerate() {
            let hidden = item
                .labels
                .len()
                .saturating_sub(3)
                .saturating_add(item.more_labels);
            line = line.child(label(held, if at == 2 { hidden } else { 0 }, c));
        }
        line = line.child(el().grow(1.));
        if let Some((mark, tone, words)) = wait(item) {
            line = line.child(
                row()
                    .gap(4.)
                    .center_y()
                    .child(draw(mark, 12., tone.color(c)))
                    .child(text(words).font(TINY).color(c.muted)),
            );
        }
        line.child(time(item, c))
    }
}
