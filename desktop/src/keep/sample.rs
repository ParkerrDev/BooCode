//! An export somebody might bring in, for render captures and tests.
use super::{
    Studio,
    transfer::{Looked, Moving},
};
use omarchycode::keep::{Found, Incoming, Options, Saved, Skipped, Standing};

pub(super) fn found() -> Found {
    let one = |id, title: &str, state| Incoming {
        id,
        title: title.into(),
        kind: "password".into(),
        state,
        totp: id == 0,
        ..Incoming::default()
    };
    Found {
        source: "1Password".into(),
        entries: vec![
            one(0, "GitHub", Standing::New),
            one(1, "Wi-Fi", Standing::Same),
            one(2, "Bank", Standing::Taken),
        ],
        skipped: vec![Skipped {
            title: "Passport".into(),
            reason: "a document".into(),
        }],
        ..Found::default()
    }
}

impl Studio {
    pub fn sample_import(&mut self) {
        self.keep.ready = true;
        self.keep.options = Some(Options::default());
        self.keep.saved = Some(Saved::default());
        self.keep.transfer.moving = Moving::In;
        self.keep.transfer.path = Some("/tmp/export.1pux".into());
        self.looked(Looked("/tmp/export.1pux".into(), Ok(found())));
    }
}
