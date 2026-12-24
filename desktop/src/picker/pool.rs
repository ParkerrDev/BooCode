//! One place per provider in the picker. Its accounts are one pool: the
//! picker shows the account a pick would use, and lets the user change it.
use super::{Choice, Input, Listing};
use crate::{
    Action, Studio,
    controls::{CAPTION, Icon, LABEL, button, turning},
};
use omarchycode::{
    Profile,
    fallback::{Block, Candidate, roomiest},
    pools::pool_name,
};
use rune::{El, col, el, row, text};

impl Studio {
    pub(crate) fn pool_of(&self, name: &str) -> Option<String> {
        let profile = self.data.profiles.iter().find(|p| p.name == name);
        profile.map(Profile::pool)
    }

    /// Every account of a pool, in the user's own order.
    pub(crate) fn members(&self, pool: &str) -> Vec<&Profile> {
        let profiles = self.data.profiles.iter().take(64);
        profiles.filter(|p| p.pool() == pool).collect()
    }

    /// The pools with something to pick or on show, in the user's order.
    pub(super) fn pools(&self) -> Vec<String> {
        let mut pools: Vec<String> = vec![];
        for p in self.data.profiles.iter().take(64) {
            // One that is turned off has nothing to pick. It is in Usage.
            let shown = self.enabled(&p.name)
                || p.name == self.active.provider
                || self.selector.tab.as_ref() == Some(&p.name);
            let pool = p.pool();
            if shown && !pools.contains(&pool) {
                pools.push(pool);
            }
        }
        pools
    }

    pub(crate) fn pool_title(&self, pool: &str) -> String {
        match self.members(pool).as_slice() {
            [only] => super::provider_name(&only.name).to_owned(),
            _ => pool_name(pool).to_owned(),
        }
    }

    /// The account the user chose for a pool, while it can be picked.
    pub(super) fn pinned_account(&self, pool: &str) -> Option<&String> {
        let name = self.prefs.accounts.get(pool)?;
        self.can_pick(name).then_some(name)
    }

    /// The account a pool stands for now. A conversation keeps its own. A new
    /// one takes the user's choice, then the one with the most usage left.
    pub(super) fn pool_face(&self, pool: &str) -> Option<String> {
        let members = self.members(pool);
        let within = |name: &String| members.iter().any(|p| &p.name == name);
        let active = Some(&self.active.provider).filter(|n| within(n));
        let sender = self.pending_handoff().map(|t| &t.sender);
        let sender = sender.filter(|n| within(n) && self.can_pick(n));
        let pinned = self.pinned_account(pool).filter(|n| within(n));
        let kept = if self.blank_draft(&self.active) {
            let rested = |n: &&String| {
                let profile = members.iter().find(|p| &p.name == *n);
                profile.is_some_and(|p| {
                    !matches!(
                        self.standing(p).block(crate::limits::now()),
                        Some(Block::Spent(_) | Block::SignedOut)
                    )
                })
            };
            pinned.or_else(|| active.filter(rested))
        } else {
            active.or(sender).or(pinned)
        };
        if let Some(name) = kept {
            return Some(name.clone());
        }
        let ready: Vec<Candidate> = members
            .iter()
            .filter(|p| self.can_pick(&p.name) && p.fixed_model().is_none())
            .map(|p| self.standing(p))
            .collect();
        roomiest(&ready, crate::limits::now())
            .map(|c| c.account.clone())
            .or_else(|| {
                let pickable = members.iter().find(|p| self.can_pick(&p.name));
                pickable.or(members.first()).map(|p| p.name.clone())
            })
    }

    /// The account to list models of first, then the others of its pool.
    pub(super) fn pool_faces(&self, pool: &str) -> Vec<&Profile> {
        let face = self.pool_face(pool);
        let mut members = self.members(pool);
        members.retain(|p| self.can_pick(&p.name));
        members.sort_by_key(|p| Some(&p.name) != face.as_ref());
        members
    }

    fn pool_keys(&self, m: &Choice) -> Vec<(String, String)> {
        let pool = self.pool_of(&m.provider);
        let members = pool.map_or_default(|p| self.members(&p));
        if members.is_empty() {
            return vec![m.key()];
        }
        let names = members.into_iter().map(|p| p.name.clone());
        names.map(|name| (name, m.id.clone())).collect()
    }

    /// Whether the user starred this model on any account of its provider.
    pub(crate) fn starred(&self, m: &Choice) -> bool {
        let keys = self.pool_keys(m);
        keys.iter().any(|k| self.prefs.favorites.contains(k))
    }

    /// Whether the user hid this model on any account of its provider.
    pub(crate) fn hides(&self, m: &Choice) -> bool {
        let keys = self.pool_keys(m);
        keys.iter().any(|k| self.prefs.hidden.contains(k))
    }

    /// Star or hide a model for its whole provider, or take that back.
    pub(super) fn mark_model(&mut self, (provider, id): (String, String), star: bool) {
        let choice = Choice {
            provider,
            id,
            ..Choice::default()
        };
        let keys = self.pool_keys(&choice);
        let set = if star {
            &mut self.prefs.favorites
        } else {
            &mut self.prefs.hidden
        };
        let before = set.len();
        set.retain(|k| !keys.contains(k));
        if set.len() == before && before < 1024 {
            set.insert(choice.key());
        }
    }

    pub(super) fn toggle_accounts(&mut self, tx: &mut rune::Tx) {
        self.selector.listing = match self.selector.listing {
            Listing::Models => Listing::Accounts,
            Listing::Accounts => Listing::Models,
        };
        tx.scroll_to_instant("picker-entries", 0., 0.);
    }

    /// Choose the account of the open pool, or leave it to the app.
    pub(super) fn pin_account(&mut self, name: Option<String>, tx: &mut rune::Tx) {
        let shown = name.as_ref().or(self.selector.tab.as_ref());
        let Some(pool) = shown.and_then(|n| self.pool_of(n)) else {
            return;
        };
        match &name {
            Some(name) if !self.can_pick(name) => return,
            Some(name) => {
                self.prefs.accounts.insert(pool.clone(), name.clone());
            }
            None => {
                self.prefs.accounts.remove(&pool);
            }
        }
        let face = self.pool_face(&pool);
        // A draft that has no thread yet moves along. It keeps its models.
        if self.active.target.thread.is_none()
            && self.pool_of(&self.active.provider).as_ref() == Some(&pool)
            && let Some(face) = &face
        {
            self.active.provider.clone_from(face);
        }
        self.change_interface();
        self.pick_tab(name.or(face), tx);
    }

    /// What an account has left, in a few words.
    fn room_line(&self, p: &Profile) -> String {
        if !self.enabled(&p.name) {
            return "Turned off".into();
        }
        let now = crate::limits::now();
        let standing = self.standing(p);
        match standing.block(now) {
            Some(Block::SignedOut) => "Signed out".into(),
            Some(Block::Offline) => "Offline".into(),
            Some(Block::Spent(at)) => at
                .and_then(|at| omarchycode::fallback::span(at, now))
                .map_or_else(|| "Out of usage".into(), |t| format!("Out, back in {t}")),
            _ => standing
                .tightest(now)
                .map_or_else(String::new, |w| format!("{:.0}% left", w.left)),
        }
    }

    /// The line over the models that says whose usage they take, for a
    /// provider with more than one account.
    pub(super) fn pool_bar(&self) -> Option<El> {
        let c = self.data.colors;
        let tab = self.selector.tab.as_ref()?;
        let pool = self.pool_of(tab)?;
        if self.members(&pool).len() < 2 || !self.field.text.trim().is_empty() {
            return None;
        }
        let open = self.selector.listing == Listing::Accounts;
        let how = if self.pinned_account(&pool) == Some(tab) {
            tab.clone()
        } else {
            format!("Automatic · {tab}")
        };
        let bar = button(
            "picker-accounts",
            format!("Account: {how}"),
            c,
            Action::Pick(Input::Accounts),
        )
        .help("Choose which account this provider uses")
        .h(34.)
        .px(12.)
        .gap(8.)
        .radius(0.)
        .child(text("Account").font(LABEL).color(c.muted))
        .child(
            text(how)
                .font(LABEL)
                .color(c.text)
                .min_w(0.)
                .grow(1.)
                .shrink()
                .truncate(),
        )
        .child(turning(open, 14., c.muted));
        Some(col().child(bar).child(el().h(1.).fill(c.text.alpha(0.10))))
    }

    /// The accounts of the open provider, in place of its models.
    pub(super) fn pool_accounts(&self, mut list: El) -> El {
        let c = self.data.colors;
        let Some(pool) = self.selector.tab.as_ref().and_then(|t| self.pool_of(t)) else {
            return list;
        };
        let pinned = self.pinned_account(&pool);
        list = list.child(self.pool_row(
            ("account-auto", "Automatic", "Most usage left"),
            pinned.is_none(),
            Some(Input::Account(None)),
        ));
        for p in self.members(&pool) {
            let key = format!("account-{}", p.name);
            let line = self.room_line(p);
            let open = self
                .can_pick(&p.name)
                .then(|| Input::Account(Some(p.name.clone())));
            list = list.child(self.pool_row((&key, &p.name, &line), pinned == Some(&p.name), open));
        }
        list.child(
            text("When an account runs out, the next one of this provider takes over.")
                .font(CAPTION)
                .color(c.muted)
                .px(8.)
                .pt(8.)
                .wrap(),
        )
        .child(
            button(
                "picker-manage-accounts",
                "Manage accounts",
                c,
                Action::Limits(crate::limits::Input::Page),
            )
            .h(30.)
            .px(8.)
            .child(Icon::Settings.draw(14., c.muted))
            .child(text("Manage accounts").font(LABEL).color(c.text)),
        )
    }

    fn pool_row(
        &self,
        (key, name, line): (&str, &str, &str),
        chosen: bool,
        input: Option<Input>,
    ) -> El {
        let c = self.data.colors;
        let off = input.is_none();
        let mark = row().w(16.).center().shrink_by(0.);
        button(
            key,
            format!("{name}. {line}"),
            c,
            Action::Pick(input.unwrap_or(Input::Accounts)),
        )
        .disabled(off)
        .px(8.)
        .radius(c.soft(4.))
        .child(if chosen {
            mark.child(Icon::Check.draw(14., c.text))
        } else {
            mark
        })
        .child(
            text(name.to_owned())
                .font(LABEL)
                .color(if off { c.muted } else { c.text })
                .min_w(0.)
                .grow(1.)
                .shrink()
                .truncate(),
        )
        .child(
            text(line.to_owned())
                .font(CAPTION)
                .color(c.muted)
                .shrink_by(0.),
        )
    }
}
