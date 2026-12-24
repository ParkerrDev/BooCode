//! Settings, Two-factor codes: the vault, its accounts, which of them agents
//! may use, and what they used.
use super::{Editing, Input, Present, Studio, card::act, import::Input as Move};
use crate::{
    controls::{CAPTION, Icon, LABEL, TITLE, primary, scroll, small},
    settings::rows::{Line, card, entry, heading, outline, section, toggle},
};
use omarchycode::twofa::{Account, Found, Lock, Switch, Use, Vault};
use rune::{El, TextEdit, col, el, row, text, text_input};

const SHOWN: usize = 500;

fn about(account: &Account) -> String {
    let mut parts = Vec::new();
    if account.title() != account.label && !account.label.is_empty() {
        parts.push(account.label.clone());
    }
    if !account.domains.is_empty() {
        parts.push(account.domains.join(", "));
    }
    parts.join("  ·  ")
}

fn matches(account: &Account, query: &str) -> bool {
    let query = query.trim().to_lowercase();
    [&account.issuer, &account.label]
        .into_iter()
        .chain(&account.domains)
        .any(|text| text.to_lowercase().contains(&query))
}

impl Studio {
    pub fn twofa_page(&self, list: El) -> El {
        let c = self.data.colors;
        let said = |title: &str, detail: &str, control: El| {
            section(
                c,
                "Two-factor codes",
                [Line::new("twofa-state", title, detail).show(c, control)],
            )
        };
        let vault = match &self.twofa.present {
            Present::Unknown => return list.child(said("Looking for twofa…", "", row())),
            Present::Absent => {
                return list.child(said(
                    "twofa is not installed",
                    "twofa keeps your two-factor codes in a vault of your own, and fills them in for you and the agents you allow. Install it with ./install.sh in its folder. This page fills in by itself.",
                    row(),
                ));
            }
            Present::Unusable(why) => return list.child(said("twofa does not answer", why, row())),
            Present::Here(vault) => vault,
        };
        match vault.state {
            Lock::Stopped => {
                let why = vault.error.as_deref();
                let start = outline("twofa-start", "Start it", c, act(Input::Start));
                list.child(said(
                    "twofa is not running",
                    why.unwrap_or("Its service holds the vault while you are logged in."),
                    start,
                ))
                .children(self.twofa_problem())
            }
            Lock::Missing => list.child(self.vault_door(true)),
            Lock::Locked => list.child(self.vault_door(false)),
            Lock::Unlocked => self.open_page(list, vault),
        }
    }

    /// Making the vault, or opening it.
    fn vault_door(&self, new: bool) -> El {
        let c = self.data.colors;
        let mut fields = row().gap(8.).w_full().child(self.master_field().grow(1.));
        if new {
            fields = fields.child(self.hidden_field(
                ("twofa-again", "The same again"),
                &self.twofa.again,
                |s| &mut s.twofa.again,
                (act(Input::ShowAgain), act(Input::Unlock)),
            ));
        }
        let (title, words, go) = if new {
            (
                "Set up two-factor codes",
                "Choose a master password. It encrypts the vault on this computer, and nobody can recover it for you.",
                "Make the vault",
            )
        } else {
            (
                "The vault is locked",
                "While it is, neither you nor an agent can get a code.",
                "Unlock",
            )
        };
        section(
            c,
            title,
            [col()
                .w_full()
                .padding(16.)
                .gap(12.)
                .child(self.twofa_words(words))
                .child(fields)
                .children(self.twofa_problem())
                .child(self.remember_line())
                .child(row().child(el().grow(1.)).child(primary(
                    "twofa-open",
                    go,
                    c,
                    act(Input::Unlock),
                )))],
        )
    }

    fn open_page(&self, list: El, vault: &Vault) -> El {
        let form = self.twofa.form.editing != Editing::Nothing;
        let import = self.twofa.import.path.is_some();
        let mut block = col()
            .w_full()
            .gap(10.)
            .pb(20.)
            .child(self.twofa_bar(vault.accounts.len()));
        if import {
            block = block.child(self.twofa_import_card());
        }
        if form {
            block = block.child(self.twofa_form());
        } else if !self.twofa.keyring.asking {
            block = block.children(self.twofa_problem().map(|p| p.px(16.)));
        }
        list.child(block.child(self.twofa_list(vault)))
            .child(self.vault_section(vault))
            .child(self.source_section(vault))
            .children(self.use_section())
    }

    fn twofa_bar(&self, count: usize) -> El {
        let c = self.data.colors;
        let edit = &self.twofa.filter;
        row()
            .px(16.)
            .gap(8.)
            .center_y()
            .child(heading(c, &format!("Accounts  {count}")))
            .child(el().grow(1.))
            .child(
                row()
                    .w(180.)
                    .h(30.)
                    .px(10.)
                    .center_y()
                    .gap(7.)
                    .radius(c.round(8.))
                    .border(1., if edit.focused { c.signal } else { c.line })
                    .child(Icon::Search.draw(13., c.muted))
                    .child(
                        text_input(edit, LABEL)
                            .key("twofa-filter")
                            .label("Search accounts")
                            .placeholder("Search accounts", c.muted)
                            .single_line()
                            .color(c.text)
                            .grow(1.)
                            .shrink()
                            .min_w(0.)
                            .on_edit(|s: &mut Self| &mut s.twofa.filter),
                    ),
            )
            .child(outline(
                "twofa-import",
                "Import",
                c,
                act(Input::Import(Move::Choose)),
            ))
            .child(outline("twofa-new", "Add", c, act(Input::New)))
    }

    fn twofa_list(&self, vault: &Vault) -> El {
        let c = self.data.colors;
        let query = &self.twofa.filter.text;
        let rows: Vec<El> = vault
            .accounts
            .iter()
            .filter(|a| matches(a, query))
            .take(SHOWN)
            .map(|a| self.twofa_line(a))
            .collect();
        if !rows.is_empty() {
            return card(c, rows);
        }
        self.twofa_words(if vault.accounts.is_empty() {
            "No accounts yet. Add one with the setup key a site shows you, or import a 2FAS backup or a list of otpauth links."
        } else {
            "No matching accounts."
        })
        .px(16.)
    }

    fn twofa_line(&self, account: &Account) -> El {
        let c = self.data.colors;
        let id = &account.id;
        let to = |input: fn(String) -> Input| act(input(id.clone()));
        let mut tools = row().gap(2.).center_y().shrink_by(0.);
        if self.twofa.leaving.as_ref() == Some(id) {
            let gone = format!("twofa-gone-{id}");
            tools =
                tools.child(outline(gone, "Delete it", c, to(Input::Remove)).border(1., c.error));
        } else {
            let grant = act(Input::Grant(id.clone(), !account.agent));
            let title = format!("Agents may use {}", account.title());
            tools = tools
                .child(text("Agents").font(CAPTION).color(c.muted))
                .child(toggle(
                    &format!("twofa-agent-{id}"),
                    &title,
                    account.agent,
                    c,
                    grant,
                ));
            for (word, label, icon, action) in [
                ("copy", "Copy a code", Icon::Copy, to(Input::Copy)),
                ("edit", "Edit", Icon::Edit, to(Input::Edit)),
                ("remove", "Delete", Icon::Trash, to(Input::Remove)),
            ] {
                tools = tools.child(small(format!("twofa-{word}-{id}"), label, icon, c, action));
            }
        }
        let title = text(account.title().to_owned()).font(TITLE).color(c.text);
        let more = about(account);
        let mut words = col()
            .grow(1.)
            .shrink()
            .min_w(0.)
            .gap(3.)
            .child(title.min_w(0.).shrink().truncate());
        if !more.is_empty() {
            words = words.child(text(more).font(CAPTION).color(c.muted).wrap());
        }
        row()
            .key(format!("twofa-account-{id}"))
            .w_full()
            .center_y()
            .gap(12.)
            .px(16.)
            .py(10.)
            .child(words)
            .child(tools)
    }

    fn twofa_form(&self) -> El {
        let c = self.data.colors;
        let form = &self.twofa.form;
        let new = form.editing == Editing::New;
        let field = |key, label, edit: &TextEdit, of: fn(&mut Self) -> &mut TextEdit| {
            entry((key, label), edit, c, of, act(Input::Save))
        };
        let pair = || row().gap(8.).w_full();
        let secret = new.then(|| {
            pair().child(self.hidden_field(
                ("twofa-secret", "Setup key or otpauth link"),
                &form.secret,
                |s| &mut s.twofa.form.secret,
                (act(Input::ShowSecret), act(Input::Save)),
            ))
        });
        col()
            .key("twofa-form")
            .w_full()
            .padding(16.)
            .gap(10.)
            .radius(c.round(12.).min(16.))
            .border(1., c.line)
            .fill(c.surface.alpha(0.4))
            .children(secret)
            .child(
                pair()
                    .child(field(
                        "twofa-issuer",
                        "Service, such as GitHub",
                        &form.issuer,
                        |s| &mut s.twofa.form.issuer,
                    ))
                    .child(field("twofa-label", "Account name", &form.label, |s| {
                        &mut s.twofa.form.label
                    })),
            )
            .child(pair().child(field(
                "twofa-sites",
                "Websites it fills in, such as github.com",
                &form.sites,
                |s| &mut s.twofa.form.sites,
            )))
            .child(self.form_grant())
            .children(self.twofa_problem())
            .child(
                row()
                    .gap(8.)
                    .child(el().grow(1.))
                    .child(outline("twofa-cancel", "Cancel", c, act(Input::CloseForm)).h(32.))
                    .child(primary("twofa-save", "Save", c, act(Input::Save))),
            )
    }

    fn form_grant(&self) -> El {
        let on = self.twofa.form.agent;
        let title = "Agents may use its codes without asking";
        let change = act(Input::Agent(!on));
        row()
            .center_y()
            .gap(10.)
            .child(self.twofa_words(title).grow(1.).shrink().min_w(0.))
            .child(toggle(
                "twofa-form-agent",
                title,
                on,
                self.data.colors,
                change,
            ))
    }

    fn vault_section(&self, vault: &Vault) -> El {
        let c = self.data.colors;
        let flip = |key: &str, title: &str, detail: &str, on: bool, switch: Switch| {
            let change = act(Input::Turn(switch, !on));
            Line::new(key, title, detail).show(c, toggle(key, title, on, c, change))
        };
        let mut rows = vec![
            flip(
                "twofa-texts",
                "Agents use texted and emailed codes",
                "The codes a site sends you while an agent signs in or signs up for you.",
                vault.texts.unwrap_or_default(),
                Switch::Texts,
            ),
            flip(
                "twofa-autofill",
                "Fill codes in the browser at once",
                "When exactly one account belongs to the page. Nothing is submitted for you.",
                vault.autofill.unwrap_or_default(),
                Switch::Autofill,
            ),
            flip(
                "twofa-remember",
                "Open the vault when I log in",
                "Your login keyring keeps the master password. Whoever has your login session has the vault too.",
                vault.remember,
                Switch::Remember,
            ),
        ];
        if self.twofa.keyring.asking {
            rows.push(self.keyring_question());
        }
        rows.push(
            Line::new(
                "twofa-lock",
                "The vault is open",
                "Lock it and no code can be read until you type the master password.",
            )
            .show(c, outline("twofa-lock", "Lock now", c, act(Input::Lock))),
        );
        section(c, "How codes are used", rows)
    }

    /// The master password, which the keyring is to keep.
    fn keyring_question(&self) -> El {
        let c = self.data.colors;
        let on = act(Input::Turn(Switch::Remember, true));
        let field = self.hidden_field(
            ("twofa-password", "Master password"),
            &self.twofa.password,
            |s| &mut s.twofa.password,
            (act(Input::Show), on.clone()),
        );
        let no = outline("twofa-keep-no", "Cancel", c, act(Input::KeepNothing));
        col()
            .padding(16.)
            .gap(10.)
            .child(row().child(field))
            .children(self.twofa_problem())
            .child(
                row()
                    .gap(8.)
                    .child(el().grow(1.))
                    .child(no.h(32.))
                    .child(primary("twofa-keep", "Keep it", c, on)),
            )
    }

    fn source_section(&self, vault: &Vault) -> El {
        let c = self.data.colors;
        let has = vault.sources;
        let line = |key: &str, title: &str, on: bool, how: &str| {
            let state = text(if on { "Set up" } else { "Not set up" })
                .font(LABEL)
                .color(if on { c.text } else { c.muted });
            Line::new(key, title, if on { "" } else { how }).show(c, state)
        };
        section(
            c,
            "Where texted and emailed codes come from",
            [
                line(
                    "twofa-mail",
                    "Proton Mail",
                    has.mail,
                    "Install protonmail-codes to read verification mail.",
                ),
                line(
                    "twofa-phone",
                    "iPhone over Bluetooth",
                    has.phone,
                    "Run twofa-phone pair in a terminal once.",
                ),
                line(
                    "twofa-mac",
                    "Messages on a Mac",
                    has.mac,
                    "Its installer turns this on where there is a Mac to follow.",
                ),
                line(
                    "twofa-relay",
                    "A Shortcut on the iPhone",
                    has.relay,
                    "Run twofa phone-setup in a terminal to see the steps.",
                ),
            ],
        )
    }

    fn use_section(&self) -> Option<El> {
        let c = self.data.colors;
        let line = |(i, one): (usize, &Use)| {
            let what = if one.what == "text" {
                "a texted or emailed code"
            } else {
                "a code"
            };
            Line::new(
                &format!("twofa-use-{i}"),
                &one.account,
                &format!("{} used {what}", one.by),
            )
            .show(
                c,
                text(crate::devices::computers::ago(one.at, crate::limits::now()))
                    .font(LABEL)
                    .color(c.muted),
            )
        };
        let rows: Vec<El> = self
            .twofa
            .uses
            .iter()
            .take(12)
            .enumerate()
            .map(line)
            .collect();
        (!rows.is_empty()).then(|| section(c, "Used by agents", rows))
    }

    fn twofa_import_card(&self) -> El {
        let c = self.data.colors;
        let state = &self.twofa.import;
        let name = state.path.as_ref().and_then(|p| p.file_name());
        let name = name.map_or_default(|n| n.to_string_lossy().into_owned());
        let go =
            |key: &str, title: String, to: Move| primary(key, title, c, act(Input::Import(to)));
        let (holds, main) = match &state.found {
            None if state.busy => (self.twofa_words(&format!("Reading {name}…")), None),
            None => (
                self.twofa_words(&format!("{name} could not be read.")),
                None,
            ),
            Some(found) if found.locked => (
                self.locked_file(&name),
                Some(go("twofa-file-open", "Open".into(), Move::Open)),
            ),
            Some(found) => {
                let new = found.entries.iter().filter(|e| e.state == "new").count();
                let go = go("twofa-file-go", format!("Import {new}"), Move::Go);
                (incoming(self, found), (new > 0).then_some(go))
            }
        };
        let why = state.problem.clone();
        let why = why.map(|why| text(why).font(LABEL).color(c.error).wrap());
        let close = act(Input::Import(Move::Close));
        let foot = row()
            .gap(8.)
            .child(el().grow(1.))
            .child(outline("twofa-file-close", "Cancel", c, close).h(32.))
            .children(main);
        let body = col().key("twofa-file").w_full().padding(16.).gap(12.);
        card(c, [body.child(holds).children(why).child(foot)])
    }

    fn locked_file(&self, name: &str) -> El {
        let to = |input| act(Input::Import(input));
        let field = self.hidden_field(
            ("twofa-file-password", "The file's password"),
            &self.twofa.import.password,
            |s| &mut s.twofa.import.password,
            (to(Move::Show), to(Move::Open)),
        );
        col()
            .gap(12.)
            .child(self.twofa_words(&format!("{name} is protected. Type its password.")))
            .child(row().child(field))
    }
}

/// What a file holds, one account a line.
fn incoming(studio: &Studio, found: &Found) -> El {
    let c = studio.data.colors;
    let line = |words: String, more: &str| {
        row()
            .gap(12.)
            .px(14.)
            .py(8.)
            .child(
                text(words)
                    .font(LABEL)
                    .color(c.text)
                    .grow(1.)
                    .shrink()
                    .min_w(0.)
                    .truncate(),
            )
            .child(text(more.to_owned()).font(CAPTION).color(c.muted))
    };
    let mut rows: Vec<El> = Vec::new();
    for one in found.entries.iter().take(SHOWN) {
        let names = [one.issuer.as_str(), one.label.as_str()];
        let names: Vec<&str> = names.into_iter().filter(|n| !n.is_empty()).collect();
        let state = if one.state == "new" {
            "New"
        } else {
            "Here already"
        };
        rows.push(line(names.join("  ·  "), state));
    }
    for one in found.skipped.iter().take(50) {
        rows.push(line(one.label.clone(), &one.reason));
    }
    let height = f32::from(u16::try_from(rows.len()).unwrap_or(u16::MAX)) * 36.;
    col()
        .w_full()
        .h(height.clamp(36., 280.))
        .child(scroll("twofa-file-list").child(card(c, rows)))
}
