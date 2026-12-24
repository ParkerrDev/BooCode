//! Pull requests and issues of every project's GitHub repository, for the
//! desktop's Pull requests and Issues pages. Every request goes through the
//! `gh` command and its own sign-in. A token is never read, printed or kept.
mod act;
mod board;
mod branch;
mod brief;
mod detail;
mod files;
pub mod gh;
mod item;
pub mod profile;
mod rank;
mod repos;
mod view;
pub use act::{Act, Done, Draft};
pub use board::{Board, Order, Part, Scope, Source, Standing, Verdicts, address};
pub use brief::{Ask, brief, issue_brief};
pub use detail::{Access, Check, CheckState, Commit, Note, NoteKind, Remark, Report, Reviewer};
pub use files::{File, Line, Mark};
pub use gh::Trouble;
pub use item::{Item, Kind, Label, Person, Phase, Rollup, Verdict, Wait, elapsed, seconds};
pub use rank::{Band, bands};
pub use repos::{Repo, repos};
pub use view::SavedPage;
