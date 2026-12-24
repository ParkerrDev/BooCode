//! What the buttons of the detail panel do: writes to GitHub, new threads and
//! checkouts. An action that others see or that is hard to take back asks once
//! more on the same button.
use super::{Input, Open, Part, Reply, Tab};
use crate::{Change, Studio};
use omarchycode::{
    Target,
    github::{
        Method, Pull, Verdict,
        forge::{self, Act, Draft, Kind, NoteKind, Report, Source, Trouble},
    },
};
use rune::{TextEdit, Tx};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Press {
    Approve,
    Merge,
    Arm,
    Disarm,
    Ready,
    ToDraft,
    Close,
    /// Close an issue as completed, or as not planned.
    CloseAs(bool),
    Reopen,
    Revert,
    DeleteBranch,
    Comment,
    /// Comment, then close or reopen.
    CommentToggle,
    Submit,
    Reply(String),
    Resolve(String, bool),
    Save,
}

impl Press {
    fn asks(&self, kind: Kind, open: bool) -> bool {
        matches!(
            self,
            Self::Approve
                | Self::Merge
                | Self::Arm
                | Self::Close
                | Self::Revert
                | Self::DeleteBranch
        ) || *self == Self::CommentToggle && kind == Kind::Pull && open
    }

    /// The conversation or the head of the item changes with this.
    fn said(&self) -> Option<&'static str> {
        Some(match self {
            Self::Approve => "Approved",
            Self::Merge => "Merged",
            Self::Arm => "Auto-merge enabled",
            Self::Disarm => "Auto-merge disabled",
            Self::Ready => "Ready for review",
            Self::ToDraft => "Converted to draft",
            Self::Close | Self::CloseAs(_) => "Closed",
            Self::Reopen => "Reopened",
            Self::DeleteBranch => "Branch deleted",
            Self::Submit => "Review submitted",
            _ => return None,
        })
    }
}

impl Open {
    /// How this pull request would merge.
    pub fn chosen_method(&self) -> Option<Method> {
        let report = self.report.as_ref()?;
        self.method
            .filter(|m| report.methods.contains(m))
            .or_else(|| {
                [Method::Squash, Method::Merge, Method::Rebase]
                    .into_iter()
                    .find(|m| report.methods.contains(m))
            })
    }

    /// The review verdict in the composer. Authors can only comment.
    pub fn chosen_verdict(&self) -> Verdict {
        let author = self.report.as_ref().is_some_and(|r| r.access.author);
        self.verdict.filter(|_| !author).unwrap_or(Verdict::Comment)
    }

    fn acts(&self, press: &Press) -> Option<Vec<Act>> {
        let report = self.report.as_ref()?;
        let id = || report.item.id.clone();
        let tip = || report.tip.clone();
        let pull = report.item.kind == Kind::Pull;
        let one = match press {
            Press::Approve => Act::Review {
                id: id(),
                tip: tip(),
                verdict: Verdict::Approve,
                body: String::new(),
                lines: Vec::new(),
            },
            Press::Merge => Act::Merge(id(), self.chosen_method()?, tip()),
            Press::Arm => Act::Arm(id(), self.chosen_method()?, tip()),
            Press::Disarm => Act::Disarm(id()),
            Press::Ready => Act::Ready(id()),
            Press::ToDraft => Act::ToDraft(id()),
            Press::Close if pull => Act::ClosePull(id()),
            Press::Close => Act::CloseIssue(id(), true),
            Press::CloseAs(done) => Act::CloseIssue(id(), *done),
            Press::Reopen if pull => Act::ReopenPull(id()),
            Press::Reopen => Act::ReopenIssue(id()),
            Press::Revert => Act::Revert(id()),
            Press::DeleteBranch => Act::DeleteBranch(report.branch.clone()?),
            Press::Comment => Act::Comment(id(), self.comment.text.clone()),
            Press::CommentToggle => {
                let next = if report.open() {
                    Press::Close
                } else {
                    Press::Reopen
                };
                let mut both = vec![Act::Comment(id(), self.comment.text.clone())];
                both.extend(self.acts(&next)?);
                return Some(both);
            }
            Press::Submit => Act::Review {
                id: id(),
                tip: tip(),
                verdict: self.chosen_verdict(),
                body: self.summary.text.clone(),
                lines: self.drafts.clone(),
            },
            Press::Reply(thread) => Act::Reply(thread.clone(), self.short.text.clone()),
            Press::Resolve(thread, on) => Act::Resolve(thread.clone(), *on),
            Press::Save => self.saved(report)?,
        };
        Some(vec![one])
    }

    fn saved(&self, report: &Report) -> Option<Act> {
        let (id, text) = (report.item.id.clone(), self.edit.text.clone());
        Some(match (self.editing?, report.item.kind) {
            (Part::Title, Kind::Pull) => Act::PullTitle(id, text),
            (Part::Title, Kind::Issue) => Act::IssueTitle(id, text),
            (Part::Body, Kind::Pull) => Act::PullBody(id, text),
            (Part::Body, Kind::Issue) => Act::IssueBody(id, text),
        })
    }

    /// Clear what GitHub now holds.
    fn settle(&mut self, press: &Press) {
        match press {
            Press::Comment | Press::CommentToggle => {
                self.comment.clear();
                self.composer = false;
            }
            Press::Submit => {
                self.summary.clear();
                self.drafts.clear();
                self.composer = false;
                self.reviewing = false;
            }
            Press::Reply(_) => {
                self.short.clear();
                self.answering = None;
            }
            Press::Save => {
                self.editing = None;
                self.edit.clear();
            }
            _ => (),
        }
    }
}

impl Studio {
    /// The project folder a repository is checked out in.
    pub fn forge_source(&self, repo: &str) -> Option<&Source> {
        let page = self.desk();
        [page, &self.forge.pulls, &self.forge.issues]
            .into_iter()
            .find_map(|p| p.board.as_ref()?.source(repo, page.scope.project))
    }

    pub(super) fn press(&mut self, press: Press) {
        let kind = self.forge_kind();
        let ticket = self.forge.next();
        let Some(open) = self.forge.page_mut(kind).open.as_mut() else {
            return;
        };
        let Some(state) = open.report.as_ref().map(Report::open) else {
            return;
        };
        if open.busy.is_some() {
            return;
        }
        if press.asks(kind, state) && open.confirm.as_ref() != Some(&press) {
            open.confirm = Some(press);
            return;
        }
        open.confirm = None;
        open.refused = None;
        let unchanged = open.editing == Some(Part::Title)
            && open
                .report
                .as_ref()
                .is_some_and(|r| r.item.title == open.edit.text.trim());
        if press == Press::Save && unchanged {
            open.settle(&press);
            return;
        }
        let Some(acts) = open.acts(&press) else {
            return;
        };
        let sent = press.clone();
        let started = self.forge_task(move |store| {
            let mut last = Ok(forge::Done::default());
            let mut done = 0_usize;
            for act in acts.iter().take(2) {
                last = store.forge_act(act);
                if last.is_err() {
                    break;
                }
                done = done.saturating_add(1);
            }
            Reply::Acted(kind, ticket, sent, done, last)
        });
        let page = self.forge.page_mut(kind);
        page.menu = None;
        if let Some(open) = page.open.as_mut().filter(|_| started) {
            open.sent = ticket;
            open.busy = Some(press);
        }
    }

    pub(super) fn acted(
        &mut self,
        kind: Kind,
        ticket: u64,
        press: &Press,
        (done, result): (usize, Result<forge::Done, Trouble>),
    ) {
        let page = self.forge.page_mut(kind);
        let Some(open) = page
            .open
            .as_mut()
            .filter(|o| o.busy.is_some() && o.sent == ticket)
        else {
            return;
        };
        open.busy = None;
        match result {
            Ok(done) => {
                open.settle(press);
                self.note = press.said().map(str::to_owned);
                if let Some(url) = done.url
                    && let Ok((kind, repo, number)) = forge::address(&url)
                {
                    self.open_item(kind, repo, number);
                    self.note = Some("Opened a pull request that reverts this one".into());
                }
            }
            Err(error) if done > 0 => {
                open.comment.clear();
                open.refused = Some(format!("The comment was posted. {error}"));
            }
            Err(error) => open.refused = Some(error.to_string()),
        }
        self.read_board(kind, None);
        self.read_report(kind);
    }

    pub(super) fn use_item(&mut self, input: &Input, tx: &mut Tx) {
        self.desk_mut().menu = None;
        let Some(open) = &self.desk().open else {
            return;
        };
        let Some(report) = &open.report else { return };
        let source = self.forge_source(&open.repo).cloned();
        match input {
            Input::Link(on) => {
                let url = report.item.url.clone();
                self.read_linked(Some((url, *on)));
            }
            Input::Start(ask) => {
                let words = forge::brief(report, *ask);
                self.start_from(source, words, tx);
            }
            Input::StartIssue => {
                let words = forge::issue_brief(report);
                self.start_from(source, words, tx);
            }
            Input::Checkout(apart) => {
                let pull = Pull {
                    repo: String::new(),
                    number: open.number,
                    head: report.tip.clone(),
                };
                self.check_out(source, pull, *apart);
            }
            _ => (),
        }
    }

    /// Put `words` in the composer of a new thread in the repository's
    /// project. The person reads and sends it.
    fn start_from(&mut self, source: Option<Source>, words: String, tx: &mut Tx) {
        let Some(source) = source else {
            self.note = Some("Add this repository as a project to start a thread from it.".into());
            return;
        };
        self.note = None;
        self.select(Target::blank(source.project), tx);
        if self.note.is_none() {
            self.launch_draft(words);
            self.focus_editor(tx);
        }
    }

    fn check_out(&mut self, source: Option<Source>, mut pull: Pull, apart: bool) {
        let Some(source) = source else {
            self.note = Some("Add this repository as a project to check it out.".into());
            return;
        };
        if apart {
            pull.repo.clone_from(&source.repo);
            self.write(Change::Checkout(
                source.project,
                Some(source.root),
                Box::new(pull),
            ));
            return;
        }
        let number = pull.number;
        self.note = Some(format!("Checking out #{number} in {}…", source.name));
        self.forge_task(move |store| {
            let done = store.forge_checkout(source.project, &source.root, &source.repo, number);
            Reply::Switched(source.project, done)
        });
    }

    pub fn forge_reply(&mut self, reply: Reply, tx: &mut Tx) {
        match reply {
            Reply::Board(kind, ticket, more, result) => self.got_board(kind, ticket, more, result),
            Reply::Report(kind, ticket, result) => self.got_report(kind, ticket, result),
            Reply::Files(repo, number, result) => {
                if let Some(open) = self
                    .forge
                    .pulls
                    .open
                    .as_mut()
                    .filter(|o| o.number == number && o.repo == repo)
                {
                    open.files = Some(result);
                    open.reading_files = false;
                }
            }
            Reply::Acted(kind, ticket, press, done, result) => {
                self.acted(kind, ticket, &press, (done, result));
            }
            Reply::Views(kind, result) => match result {
                Ok(views) => self.forge.page_mut(kind).views = views,
                Err(error) => self.note = Some(error),
            },
            Reply::Linked(thread, result) => match result {
                Ok(links) => self.forge.linked = Some((thread, links)),
                Err(error) => self.note = Some(error),
            },
            Reply::Switched(project, result) => match result {
                Ok(()) => {
                    self.note = None;
                    self.select(Target::blank(project), tx);
                }
                Err(error) => self.note = Some(error.to_string()),
            },
            Reply::Pictures(found) => self.forge.pictures.keep(found),
            Reply::Repos(list) => self.accept_repos(list),
            Reply::Account(reply) => self.github_account_reply(reply),
        }
        self.fetch_pictures();
    }

    fn got_board(
        &mut self,
        kind: Kind,
        ticket: u64,
        more: bool,
        result: Result<forge::Board, Trouble>,
    ) {
        let page = self.forge.page_mut(kind);
        if page.ticket != ticket {
            return;
        }
        page.loading = false;
        page.extending = false;
        match result {
            Ok(mut next) => {
                page.error = None;
                if more && let Some(board) = &mut page.board {
                    next.rows
                        .retain(|row| !board.rows.iter().any(|held| held.id == row.id));
                    board.rows.append(&mut next.rows);
                    board.cursor = next.cursor;
                    board.total = next.total;
                } else {
                    page.board = Some(next);
                }
            }
            Err(error) => page.error = Some(error),
        }
    }

    fn got_report(&mut self, kind: Kind, ticket: u64, result: Result<Box<Report>, Trouble>) {
        let Some(open) = self
            .forge
            .page_mut(kind)
            .open
            .as_mut()
            .filter(|o| o.ticket == ticket)
        else {
            return;
        };
        open.loading = false;
        match result {
            Ok(report) => {
                let moved = open
                    .report
                    .as_ref()
                    .is_some_and(|old| old.tip != report.tip);
                open.error = None;
                open.report = Some(*report);
                if moved {
                    open.files = None;
                    if open.tab == Tab::Code {
                        self.read_files();
                    }
                }
            }
            Err(error) => open.error = Some(error),
        }
    }

    pub(super) fn write_input(&mut self, input: Input, tx: &mut Tx) {
        let Some(open) = self.opened() else { return };
        match input {
            Input::Composer(on) => {
                open.composer = on;
                open.refused = None;
                if on {
                    open.reviewing |= !open.drafts.is_empty();
                    tx.focus(
                        if open.reviewing {
                            "forge-summary"
                        } else {
                            "forge-comment"
                        },
                        false,
                    );
                }
            }
            Input::Reviewing(on) => {
                open.reviewing = on;
                tx.focus(if on { "forge-summary" } else { "forge-comment" }, false);
            }
            Input::Verdict(verdict) => open.verdict = Some(verdict),
            Input::Answer(thread) => {
                open.spot = None;
                open.short.clear();
                open.answering = thread;
                if open.answering.is_some() {
                    tx.focus("forge-short", false);
                }
            }
            Input::Spot(spot) => {
                open.answering = None;
                open.short.clear();
                open.spot = spot;
                if open.spot.is_some() {
                    tx.focus("forge-short", false);
                }
            }
            Input::AddDraft => {
                let body = open.short.text.trim().to_owned();
                if !body.is_empty()
                    && let Some(spot) = open.spot.take()
                {
                    open.drafts.push(Draft {
                        path: spot.path,
                        line: spot.line,
                        before: spot.before,
                        body,
                    });
                    open.short = TextEdit::default();
                }
            }
            Input::DropDraft(at) if at < open.drafts.len() => {
                open.drafts.remove(at);
            }
            Input::ClearDrafts => open.drafts.clear(),
            _ => (),
        }
    }
}

/// The signed-in person's latest review counts as an approval.
pub fn approved(report: &Report) -> bool {
    report.mine == Some(NoteKind::Approved)
}
