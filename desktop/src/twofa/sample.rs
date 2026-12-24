//! A made-up vault for render captures and tests.
use super::{Lock, Present, Studio};
use omarchycode::twofa::{Account, Sources, Vault};

fn account(id: &str, issuer: &str, agent: bool) -> Account {
    Account {
        id: id.into(),
        issuer: issuer.into(),
        label: "mira".into(),
        domains: vec!["example.com".into()],
        agent,
    }
}

pub(super) fn vault(state: Lock) -> Present {
    Present::Here(Vault {
        state,
        texts: Some(true),
        autofill: Some(true),
        accounts: vec![
            account("a1", "GitHub", false),
            account("b2", "Proton", true),
        ],
        sources: Sources {
            mail: true,
            ..Sources::default()
        },
        ..Vault::default()
    })
}

impl Studio {
    /// An open vault, or a locked one that an agent is waiting for.
    pub fn sample_twofa(&mut self, open: bool) {
        self.twofa.present = vault(if open { Lock::Unlocked } else { Lock::Locked });
        self.twofa.wanted = !open;
    }
}
