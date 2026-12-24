//! One card per provider with its accounts inside, as Settings shows them on
//! the Accounts and Providers pages.
use crate::{
    Action, Studio,
    accounts::Input,
    controls::{Icon, TITLE, small},
    limits::groups::add_label,
};
use omarchycode::Profile;
use rune::{El, col, el, row, text};

/// A provider and every account of it, in the user's own order.
pub struct Family<'a> {
    pub pool: String,
    pub members: Vec<&'a Profile>,
}

impl Studio {
    /// The profiles that pass, one family per provider.
    pub fn families(&self, keep: impl Fn(&Profile) -> bool) -> Vec<Family<'_>> {
        let mut all: Vec<Family<'_>> = vec![];
        for p in self.data.profiles.iter().take(64).filter(|p| keep(p)) {
            let pool = p.pool();
            match all.iter_mut().find(|f| f.pool == pool) {
                Some(family) => family.members.push(p),
                None => all.push(Family {
                    pool,
                    members: vec![p],
                }),
            }
        }
        all
    }

    /// The card: the provider's name, one button that adds an account, and a
    /// line for each account.
    pub fn family_card(
        &self,
        family: &Family<'_>,
        tools: Option<El>,
        line: impl Fn(&Profile) -> El,
    ) -> El {
        let c = self.data.colors;
        let mark = family.members.first().map_or("", |p| p.name.as_str());
        let mut head = row()
            .h(44.)
            .pl(14.)
            .pr(8.)
            .gap(10.)
            .center_y()
            .child(self.provider_mark(mark, 18.))
            .child(
                text(self.pool_title(&family.pool))
                    .font(TITLE)
                    .color(c.text)
                    .truncate()
                    .min_w(0.)
                    .shrink(),
            );
        head = head.child(el().grow(1.)).children(tools);
        if let Some(command) = omarchycode::MULTI_ACCOUNT
            .into_iter()
            .find(|command| *command == family.pool)
        {
            head = head.child(small(
                format!("new-{command}"),
                add_label(command),
                Icon::Add,
                c,
                Action::Account(Input::New(command)),
            ));
        }
        let mut card = col()
            .key(format!("family-{}", family.pool))
            .radius(c.soft(12.))
            .border(1., c.line.alpha(0.6))
            .fill(c.rail)
            .child(head);
        for p in family.members.iter().take(32) {
            card = card
                .child(el().h(1.).fill(c.line.alpha(0.22)))
                .child(line(p));
        }
        card
    }
}
