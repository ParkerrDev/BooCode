//! T3 Code's order of pull requests and the groups it lists them in.
use super::{
    board::Order,
    item::{Item, Phase, Rollup, Verdict},
};
use std::cmp::Reverse;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Band {
    Authored,
    Reviewing,
    Others,
}

impl Band {
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Authored => "Authored",
            Self::Reviewing => "Review requested",
            Self::Others => "Others",
        }
    }
}

fn readiness(item: &Item) -> u8 {
    let passing = item.checks == Some(Rollup::Passing);
    match item.phase {
        _ if item.conflicting => 4,
        Phase::Open if passing && item.verdict == Some(Verdict::Approved) => 0,
        Phase::Open if passing => 1,
        Phase::Open | Phase::Draft => 2,
        _ => 3,
    }
}

/// How much an author has to do before their pull request can move.
fn blocked(item: &Item) -> u8 {
    if !item.phase.open() {
        6
    } else if item.conflicting {
        0
    } else if item.verdict == Some(Verdict::ChangesRequested) {
        1
    } else if item.checks == Some(Rollup::Failing) {
        2
    } else if item.phase == Phase::Draft {
        3
    } else if item.checks == Some(Rollup::Passing) && item.verdict == Some(Verdict::Approved) {
        5
    } else {
        4
    }
}

fn sort(rows: &mut [&Item], band: Band, order: Order) {
    let size = |item: &&Item| item.added.saturating_add(item.removed);
    match order {
        Order::Updated => rows.sort_by_key(|i| Reverse(i.updated)),
        Order::Ready => {
            rows.sort_by_key(|i| (readiness(i), size(i) == 0, size(i), Reverse(i.updated)));
        }
        Order::Blocked => rows.sort_by_key(|i| {
            let tier = match band {
                Band::Authored => blocked(i),
                Band::Reviewing => u8::from(!i.phase.open()),
                Band::Others => 0,
            };
            (tier, Reverse(i.updated))
        }),
        Order::Newest => rows.sort_by_key(|i| Reverse(i.created)),
        Order::Oldest => rows.sort_by_key(|i| i.created),
        Order::Largest => rows.sort_by_key(|i| (size(i) == 0, Reverse(size(i)))),
        Order::Smallest => rows.sort_by_key(|i| (size(i) == 0, size(i))),
    }
}

/// The groups of a list with their rows in order. Empty groups are left out.
#[must_use]
pub fn bands<'a>(rows: &'a [Item], viewer: &str, order: Order) -> Vec<(Band, Vec<&'a Item>)> {
    let band = |item: &Item| {
        let mine = item
            .author
            .as_ref()
            .is_some_and(|a| !viewer.is_empty() && a.login.eq_ignore_ascii_case(viewer));
        if mine {
            Band::Authored
        } else if item.asked {
            Band::Reviewing
        } else {
            Band::Others
        }
    };
    [Band::Authored, Band::Reviewing, Band::Others]
        .into_iter()
        .filter_map(|key| {
            let mut held: Vec<_> = rows.iter().filter(|item| band(item) == key).collect();
            sort(&mut held, key, order);
            (!held.is_empty()).then_some((key, held))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{Band, bands};
    use crate::github::forge::{Item, Order, Person, Phase, Rollup, Verdict};

    fn item(number: u64, change: impl FnOnce(&mut Item)) -> Item {
        let mut item = Item {
            number,
            added: number,
            updated: i64::try_from(number).unwrap_or_default(),
            ..Item::default()
        };
        change(&mut item);
        item
    }

    #[test]
    fn rows_group_by_involvement_and_rank_by_readiness() {
        let rows = [
            item(1, |i| i.conflicting = true),
            item(2, |i| i.checks = Some(Rollup::Passing)),
            item(3, |i| {
                i.checks = Some(Rollup::Passing);
                i.verdict = Some(Verdict::Approved);
            }),
            item(4, |i| i.phase = Phase::Merged),
            item(5, |i| i.asked = true),
            item(6, |i| {
                i.author = Some(Person {
                    login: "Me".into(),
                    ..Person::default()
                });
            }),
        ];
        let shown: Vec<_> = bands(&rows, "me", Order::Ready)
            .into_iter()
            .map(|(band, rows)| (band, rows.iter().map(|i| i.number).collect::<Vec<_>>()))
            .collect();
        assert_eq!(
            shown,
            [
                (Band::Authored, vec![6]),
                (Band::Reviewing, vec![5]),
                (Band::Others, vec![3, 2, 4, 1]),
            ]
        );
        let newest = bands(&rows, "", Order::Updated);
        let first = newest.last().and_then(|(_, rows)| rows.first());
        assert_eq!(first.map(|i| i.number), Some(6));
    }

    #[test]
    fn an_author_sees_what_blocks_them_first() {
        let mine = |i: &mut Item| {
            i.author = Some(Person {
                login: "me".into(),
                ..Person::default()
            });
        };
        let rows = [
            item(9, |i| mine(i)),
            item(1, |i| {
                mine(i);
                i.checks = Some(Rollup::Failing);
            }),
        ];
        let order: Vec<_> = bands(&rows, "me", Order::Blocked)
            .iter()
            .flat_map(|(_, rows)| rows)
            .map(|i| i.number)
            .collect();
        assert_eq!(order, [1, 9]);
    }
}
