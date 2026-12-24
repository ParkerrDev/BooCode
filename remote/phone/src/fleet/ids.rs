//! Every computer counts its threads, projects and messages from one. On the
//! phone each number also says which computer it belongs to, so two of them
//! never meet. The first computer's numbers stay as they are.
use crate::net::{Query, Reply, Transcript, Workspace};
use crate::pocket::Choose;

const ROOM: i64 = 1 << 48;

/// Which computer a number belongs to.
pub fn slot(id: i64) -> u16 {
    u16::try_from(id.div_euclid(ROOM)).unwrap_or_default()
}

/// The number as its own computer knows it.
pub const fn local(id: i64) -> i64 {
    id.rem_euclid(ROOM)
}

/// The number as the phone knows it. Zero always means none.
pub fn joined(slot: u16, id: i64) -> i64 {
    if id <= 0 || id >= ROOM {
        return id;
    }
    i64::from(slot).saturating_mul(ROOM).saturating_add(id)
}

fn chosen(choice: &mut Choose, f: &mut impl FnMut(&mut i64)) {
    f(&mut choice.project);
    choice.thread.iter_mut().for_each(f);
}

impl Query {
    /// Visit every number in a request to one computer.
    pub fn each(&mut self, mut f: impl FnMut(&mut i64)) {
        match self {
            Self::Upload(send) => f(&mut send.id),
            Self::Drafts(id, ..)
            | Self::Catalog(id, _)
            | Self::Models(id)
            | Self::Earlier(id, ..)
            | Self::Run(id, ..)
            | Self::Queued(id, ..)
            | Self::Stop(id, _)
            | Self::Edit(id, ..)
            | Self::Undo(id, _)
            | Self::Redo(id, _)
            | Self::Fork(id, ..)
            | Self::Tasks(id) => f(id),
            Self::Messages(id, other) | Self::Tree(id, other) => {
                f(id);
                f(other);
            }
            Self::Create(project, _, parent) => {
                f(project);
                parent.iter_mut().for_each(f);
            }
            Self::Decision(answer) => f(&mut answer.id),
            Self::Rewind(point) => {
                f(&mut point.thread);
                f(&mut point.prompt);
            }
            Self::ChangeTask(edit) => f(&mut edit.thread),
            Self::Organize(order) => f(&mut order.id),
            Self::Choose(choice) => chosen(choice, &mut f),
            Self::Disconnect
            | Self::Projects
            | Self::Usage(_)
            | Self::Pulls
            | Self::Introduce(..)
            | Self::Invite(_)
            | Self::Meet(_) => (),
        }
    }
}

impl Transcript {
    fn each(&mut self, f: &mut impl FnMut(&mut i64)) {
        self.messages.iter_mut().for_each(|m| f(&mut m.id));
        self.older.iter_mut().for_each(&mut *f);
        if let Some(point) = &mut self.rewind {
            f(&mut point.thread);
            f(&mut point.prompt);
        }
    }
}

impl Reply {
    /// Visit every number in one computer's answer.
    pub fn each(&mut self, mut f: impl FnMut(&mut i64)) {
        match self {
            Self::Drafts(id, ..)
            | Self::Sent(id, _)
            | Self::Delivered(id, ..)
            | Self::Tasks(id, _) => f(id),
            Self::Tree(branches) => {
                for branch in branches {
                    f(&mut branch.thread);
                    branch.origin.iter_mut().for_each(&mut f);
                    branch.message.iter_mut().for_each(&mut f);
                }
            }
            Self::Messages(id, before, transcript) => {
                f(id);
                f(before);
                transcript.each(&mut f);
            }
            Self::Created(thread) => {
                f(&mut thread.id);
                f(&mut thread.project);
                thread.parent.iter_mut().for_each(f);
            }
            Self::Chosen(id, choice) => {
                f(id);
                chosen(choice, &mut f);
            }
            _ => (),
        }
    }
}

impl Workspace {
    /// The same list with every number saying whose it is.
    pub fn numbered(mut self, slot: u16) -> Self {
        let f = |id: &mut i64| *id = joined(slot, *id);
        self.projects.iter_mut().for_each(|p| f(&mut p.id));
        for thread in &mut self.threads {
            f(&mut thread.id);
            f(&mut thread.project);
            thread.parent.iter_mut().for_each(f);
        }
        let own = |id: i64| joined(slot, id);
        self.pending_reviews = self.pending_reviews.into_iter().map(own).collect();
        let facts = std::mem::take(&mut self.desk.threads);
        self.desk.threads = facts.into_iter().map(|(id, v)| (own(id), v)).collect();
        self.desk.loose = self.desk.loose.map(own);
        self.desk.chats = self.desk.chats.into_iter().map(own).collect();
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_keep_their_computer_and_the_first_one_keeps_its_numbers() {
        assert_eq!(joined(0, 41), 41);
        for (at, id) in [(0, 1), (1, 41), (7, ROOM - 1), (u16::MAX / 2, 9)] {
            let whole = joined(at, id);
            assert!(whole > 0);
            assert_eq!((slot(whole), local(whole)), (at, id));
        }
        // None, and a number no computer hands out, pass as they are.
        assert_eq!((joined(3, 0), joined(3, -4)), (0, -4));
        assert_eq!(joined(3, joined(2, 5)), joined(2, 5));
    }
}
