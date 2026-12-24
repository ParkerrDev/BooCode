//! Settings, Passwords: importing, exporting, and how keep behaves.
use super::{
    Input, Studio,
    transfer::{self, Input as Move, Moving, act},
};
use crate::{
    Action,
    controls::{CAPTION, Icon, LABEL, TITLE, primary, scroll},
    settings::rows::{Line, card, outline, section, toggle},
};
use omarchycode::keep::{Found, Imported, Incoming, Options, Standing, Taken};
use rune::{El, col, el, row, text};
use std::fmt::Write as _;

/// As many as anyone reads. The rest come along by the count above.
const SHOWN: usize = 400;
const IMPORT: &str = "From 1Password (1PUX or CSV), Bitwarden (JSON, protected JSON or CSV), or an export made here. You choose what comes along.";
const EXPORT: &str =
    "To one file: protected with a password, which Bitwarden opens too, or plain CSV.";

fn plural(count: u64, one: &str) -> String {
    format!("{count} {one}{}", if count == 1 { "" } else { "s" })
}

/// What came of an import, in a sentence.
fn outcome(done: &Imported) -> String {
    let mut said = format!("{} imported", plural(done.added, "password"));
    for (count, what) in [
        (done.replaced, "replaced"),
        (done.kept, "left as saved here"),
    ] {
        if count > 0 {
            let _in_memory = write!(said, ", {count} {what}");
        }
    }
    said.push('.');
    if done.totp > 0 {
        let codes = plural(done.totp, "two-factor account");
        let _in_memory = write!(said, " {codes} went to twofa.");
    }
    said
}

fn body() -> El {
    col().w_full().padding(16.).gap(12.)
}

impl Studio {
    /// Bringing passwords in, writing them out, and keep's own settings.
    pub(super) fn keep_cards(&self) -> Vec<El> {
        let c = self.data.colors;
        let Some(options) = &self.keep.options else {
            let detail = "A newer keep imports from 1Password and Bitwarden, exports, and is configured here.";
            return vec![section(
                c,
                "Import and export",
                [Line::new("keep-files", "Update keep", detail).show(c, row())],
            )];
        };
        let open = match self.keep.transfer.moving {
            Moving::Nothing => section(
                c,
                "Import and export",
                [
                    Line::new("import", "Import passwords", IMPORT).show(
                        c,
                        outline("passwords-import", "Choose a file", c, act(Move::In)),
                    ),
                    Line::new("export", "Export passwords", EXPORT)
                        .show(c, outline("passwords-export", "Export", c, act(Move::Out))),
                ],
            ),
            Moving::In => section(c, "Import passwords", [self.import_card()]),
            Moving::Out => section(c, "Export passwords", [self.export_card()]),
        };
        vec![open, self.option_section(options)]
    }

    fn says(&self, words: impl Into<String>) -> El {
        text(words.into())
            .font(LABEL)
            .color(self.data.colors.muted)
            .wrap()
    }

    fn transfer_problem(&self) -> Option<El> {
        let c = self.data.colors;
        let why = self.keep.transfer.problem.clone()?;
        Some(
            row()
                .key("transfer-problem")
                .gap(8.)
                .center_y()
                .child(Icon::Alert.draw(14., c.error))
                .child(
                    text(why)
                        .font(LABEL)
                        .color(c.text)
                        .shrink()
                        .min_w(0.)
                        .wrap(),
                ),
        )
    }

    fn import_card(&self) -> El {
        let state = &self.keep.transfer;
        let name = state.path.as_ref().and_then(|p| p.file_name());
        let name = name.map_or_default(|n| n.to_string_lossy().into_owned());
        let body = body().key("import-card");
        if let Some(done) = &state.done {
            return self.import_done(body, done, &name);
        }
        let Some(found) = &state.found else {
            let words = if state.busy {
                format!("Reading {name}…")
            } else {
                format!("{name} could not be read.")
            };
            return body
                .child(self.says(words))
                .children(self.transfer_problem())
                .child(self.close_row(None));
        };
        if found.locked {
            return self.import_locked(body, &name);
        }
        self.import_choice(body, found, &name)
    }

    fn import_locked(&self, body: El, name: &str) -> El {
        let c = self.data.colors;
        let state = &self.keep.transfer;
        let open = primary("import-open", "Open", c, act(Move::Open));
        body.child(self.says(format!(
            "{name} is protected. Type the password it was exported with."
        )))
        .child(row().child(self.secret_field(
            ("import-password", "The file's password"),
            &state.password,
            |s| &mut s.keep.transfer.password,
            (Input::Transfer(Move::Show), Input::Transfer(Move::Open)),
        )))
        .children(self.transfer_problem())
        .child(self.close_row(Some(open)))
    }

    fn import_choice(&self, body: El, found: &Found, name: &str) -> El {
        let c = self.data.colors;
        let state = &self.keep.transfer;
        let all = !found.entries.is_empty() && state.chosen.len() == found.entries.len();
        let total = u64::try_from(found.entries.len()).unwrap_or(u64::MAX);
        let head = format!(
            "{} from {}, in {name}.",
            plural(total, "item"),
            found.source
        );
        let pick = if all { "Select none" } else { "Select all" };
        let rows: Vec<El> = found
            .entries
            .iter()
            .take(SHOWN)
            .map(|entry| self.incoming_line(entry))
            .collect();
        let height = f32::from(u16::try_from(rows.len()).unwrap_or(u16::MAX)) * 45.;
        let count = state.coming(found);
        let title = if state.busy {
            "Importing…".to_owned()
        } else {
            format!("Import {}", plural(count, "item"))
        };
        let import = primary("import-go", title, c, act(Move::Import));
        body.child(
            row()
                .gap(12.)
                .center_y()
                .child(self.says(head).grow(1.).shrink().min_w(0.))
                .child(outline("import-all", pick, c, act(Move::PickAll(!all)))),
        )
        .child(
            col()
                .w_full()
                .h(height.clamp(45., 300.))
                .child(scroll("import-list").child(card(c, rows))),
        )
        .children(left_out(self, found))
        .children(self.import_ways(found))
        .children(self.transfer_problem())
        .child(self.close_row(Some(import)))
    }

    /// How what is chosen comes in.
    fn import_ways(&self, found: &Found) -> Vec<El> {
        let c = self.data.colors;
        let state = &self.keep.transfer;
        let mut ways = Vec::new();
        if found.entries.iter().any(|e| e.state == Standing::Taken) {
            let way = |taken: Taken, key: &str, label| {
                let on = state.taken == taken;
                (key.to_owned(), label, on, act(Move::Taken(taken)))
            };
            ways.push(self.pair(
                "When a name is taken here by another password",
                self.ways(
                    "Name taken",
                    [
                        way(Taken::Skip, "taken-skip", "Keep mine"),
                        way(Taken::Rename, "taken-rename", "Keep both"),
                        way(Taken::Replace, "taken-replace", "Replace"),
                    ],
                ),
            ));
        }
        if !found.own() {
            let title = "Agents use them without asking each time";
            let trust = act(Move::Trust(!state.how.trusted));
            ways.push(self.pair(
                title,
                toggle("import-trust", title, state.how.trusted, c, trust),
            ));
        }
        if found.entries.iter().any(|e| e.totp) {
            let title =
                "Bring the two-factor codes into twofa too. Agents may then use every one of them";
            let on = act(Move::Twofa(!state.how.twofa));
            ways.push(self.pair(title, toggle("import-twofa", title, state.how.twofa, c, on)));
        }
        ways
    }

    fn pair(&self, words: &str, control: El) -> El {
        row()
            .center_y()
            .gap(12.)
            .child(
                text(words.to_owned())
                    .font(LABEL)
                    .color(self.data.colors.text)
                    .grow(1.)
                    .shrink()
                    .min_w(0.)
                    .wrap(),
            )
            .child(control)
    }

    fn incoming_line(&self, entry: &Incoming) -> El {
        let c = self.data.colors;
        let on = self.keep.transfer.chosen.contains(&entry.id);
        let mut about: Vec<&str> = vec![match entry.kind.as_str() {
            "ssh-key" => "SSH key",
            "api-key" => "API key",
            other => other,
        }];
        about.extend([entry.username.as_str(), entry.group.as_str()]);
        about.extend(entry.sites.first().map(String::as_str));
        about.retain(|part| !part.is_empty());
        let mark = match entry.state {
            Standing::New => None,
            Standing::Same => Some("Saved already"),
            Standing::Taken => Some("Name taken"),
        };
        let square = el()
            .w(16.)
            .h(16.)
            .radius(c.round(4.))
            .center()
            .shrink_by(0.)
            .border(1., if on { c.accent } else { c.line })
            .fill(if on { c.accent } else { c.text.alpha(0.) })
            .children(on.then(|| Icon::Check.draw(12., c.ink())));
        let one = |words: String, font, color| {
            text(words)
                .font(font)
                .color(color)
                .min_w(0.)
                .shrink()
                .truncate()
        };
        crate::controls::button(
            format!("import-item-{}", entry.id),
            format!(
                "{}, {}",
                entry.title,
                if on { "chosen" } else { "left out" }
            ),
            c,
            act(Move::Pick(entry.id)),
        )
        .role("checkbox")
        .w_full()
        .h(44.)
        .px(14.)
        .gap(12.)
        .child(square)
        .child(
            col()
                .grow(1.)
                .shrink()
                .min_w(0.)
                .gap(1.)
                .child(one(entry.title.clone(), TITLE, c.text))
                .child(one(about.join("  ·  "), CAPTION, c.muted)),
        )
        .children(mark.map(|m| text(m).font(CAPTION).color(c.muted)))
    }

    fn import_done(&self, body: El, done: &Imported, name: &str) -> El {
        let c = self.data.colors;
        let state = &self.keep.transfer;
        let failed = done
            .failed
            .iter()
            .take(20)
            .map(|f| self.says(format!("{}: {}", f.title, f.reason)));
        let open = !state.opened;
        let warning = open.then(|| {
            row()
                .gap(12.)
                .center_y()
                .child(
                    self.says(format!(
                        "Anyone who opens {name} can read every password in it."
                    ))
                    .grow(1.)
                    .shrink()
                    .min_w(0.),
                )
                .child(outline(
                    "import-shred",
                    "Delete the file",
                    c,
                    act(Move::Shred),
                ))
        });
        body.child(text(outcome(done)).font(TITLE).color(c.text).wrap())
            .children(failed)
            .children(warning)
            .child(row().child(el().grow(1.)).child(primary(
                "import-close",
                "Done",
                c,
                act(Move::Close),
            )))
    }

    fn close_row(&self, main: Option<El>) -> El {
        let c = self.data.colors;
        row()
            .gap(8.)
            .child(el().grow(1.))
            .child(outline("transfer-close", "Cancel", c, act(Move::Close)).h(32.))
            .children(main)
    }

    fn export_card(&self) -> El {
        let c = self.data.colors;
        let state: &transfer::State = &self.keep.transfer;
        let way = |plain: bool, key: &str, label| {
            let on = state.plain == plain;
            (key.to_owned(), label, on, act(Move::Plain(plain)))
        };
        let ways = self.ways(
            "File",
            [
                way(false, "export-sealed", "Protected"),
                way(true, "export-plain", "Plain CSV"),
            ],
        );
        let mut body = body().key("export-card").child(row().child(ways));
        if state.plain {
            body = body.child(self.says(
                "Every password is readable by anyone who opens the file. Delete it as soon as you are done with it.",
            ));
        } else {
            let field = |key, label, edit, of: fn(&mut Self) -> &mut rune::SecretInput, show| {
                let input = (Input::Transfer(show), Input::Transfer(Move::Export));
                self.secret_field((key, label), edit, of, input)
            };
            body = body
                .child(self.says(
                    "The file opens with this password, here and in Bitwarden. It cannot be recovered.",
                ))
                .child(
                    row()
                        .gap(8.)
                        .child(field(
                            "export-password",
                            "Password for the file",
                            &state.password,
                            |s| &mut s.keep.transfer.password,
                            Move::Show,
                        ))
                        .child(field(
                            "export-again",
                            "The same again",
                            &state.again,
                            |s| &mut s.keep.transfer.again,
                            Move::ShowAgain,
                        )),
                );
        }
        let title = if state.busy {
            "Exporting…"
        } else {
            "Choose where"
        };
        let go = primary("export-go", title, c, act(Move::Export));
        body.children(self.transfer_problem())
            .child(self.close_row(Some(go)))
    }

    fn option_section(&self, now: &Options) -> El {
        let c = self.data.colors;
        let stock = Options::default();
        let set = |next: Options| Action::Keep(Input::Options(next));
        let flip =
            |key: &str, title: &str, detail: &str, on: bool, of: fn(&mut Options) -> &mut bool| {
                let mut other = *now;
                let mut first = stock;
                *of(&mut other) = !on;
                let change = set(other);
                Line::new(key, title, detail)
                    .reset(on != *of(&mut first), || change.clone())
                    .show(c, toggle(key, title, on, c, change.clone()))
            };
        section(
            c,
            "How agents use passwords",
            [
                flip(
                    "keep-ask",
                    "Ask before each use",
                    "New passwords start with this on. Each one can differ.",
                    now.ask_each_use,
                    |o| &mut o.ask_each_use,
                ),
                flip(
                    "keep-generate",
                    "Agents make passwords",
                    "An agent that signs up somewhere makes a strong one and saves it, without asking.",
                    now.agents_generate,
                    |o| &mut o.agents_generate,
                ),
                flip(
                    "keep-forget",
                    "Agents ask to delete passwords",
                    "You still approve each one.",
                    now.agents_forget,
                    |o| &mut o.agents_forget,
                ),
                flip(
                    "keep-names",
                    "Agents see usernames",
                    "The username beside each password, never the password.",
                    now.agents_list_usernames,
                    |o| &mut o.agents_list_usernames,
                ),
                self.option_numbers(now, "keep-life"),
                self.option_numbers(now, "keep-clipboard"),
                self.option_numbers(now, "keep-wait"),
            ],
        )
    }

    fn option_numbers(&self, now: &Options, key: &'static str) -> El {
        type Set = fn(&mut Options, u16);
        let c = self.data.colors;
        let stock = Options::default();
        let days = |hours: u32| u16::try_from(hours).unwrap_or(u16::MAX);
        let (title, detail, value, first, all, change): (_, _, _, _, &[(u16, &str)], Set) =
            match key {
                "keep-life" => (
                    "Passwords agents ask you for",
                    "How long one stays when the agent does not say.",
                    days(now.agent_hours),
                    days(stock.agent_hours),
                    &[
                        (0, "For good"),
                        (1, "1 hour"),
                        (24, "1 day"),
                        (168, "1 week"),
                        (720, "30 days"),
                    ],
                    |o, v| o.agent_hours = u32::from(v),
                ),
                "keep-clipboard" => (
                    "Copied passwords leave the clipboard",
                    "",
                    now.clipboard_seconds,
                    stock.clipboard_seconds,
                    &[(15, "15 s"), (45, "45 s"), (90, "90 s"), (300, "5 min")],
                    |o, v| o.clipboard_seconds = v,
                ),
                _ => (
                    "Agents wait for your answer",
                    "",
                    now.request_minutes,
                    stock.request_minutes,
                    &[(2, "2 min"), (5, "5 min"), (15, "15 min"), (60, "1 hour")],
                    |o, v| o.request_minutes = v,
                ),
            };
        let to = |v: u16| {
            let mut next = *now;
            change(&mut next, v);
            Action::Keep(Input::Options(next))
        };
        let ways = all
            .iter()
            .map(|(v, label)| (format!("{key}-{v}"), *label, *v == value, to(*v)));
        Line::new(key, title, detail)
            .reset(value != first, || to(first))
            .show(c, self.ways(title, ways))
    }
}

/// What cannot come along, with the reasons.
fn left_out(studio: &Studio, found: &Found) -> Option<El> {
    if found.skipped.is_empty() {
        return None;
    }
    let mut words = vec![format!("{} cannot come along:", found.skipped.len())];
    let few = found.skipped.iter().take(6);
    words.extend(few.map(|s| format!("{}, {}", s.title, s.reason)));
    let more = found.skipped.len().saturating_sub(6);
    if more > 0 {
        words.push(format!("and {more} more"));
    }
    Some(studio.says(words.join("\n")))
}
