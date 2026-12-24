//! Root commands for coding agents on Omarchy and macOS, with a password the
//! agents never see.
//!
//! `skill/` says how an agent uses it, and `boocode sudo help` how a person
//! does. What this does not protect against: a command that an agent runs as
//! root can do anything root can.
//!
//! Everything that knows about the credential, the pty, the policy and the
//! protocols is here, and none of it prints: it says what it has to say to a
//! [`report::Say`] and answers its callers in values and in errors. The
//! command line over it is `src/sudo_cli.rs` of `BooCode`.

pub mod audit;
pub mod claude;
pub mod config;
pub mod doctor;
pub mod filter;
pub mod harden;
pub mod hooks;
pub mod mcp;
pub mod omarchy;
pub mod person;
pub mod pkg;
pub mod platform;
pub mod policy;
pub mod policy_cli;
pub mod pty;
pub mod report;
pub mod rootfile;
pub mod scrub;
pub mod secret;
pub mod settings;
pub mod setup;
pub mod shim;
pub mod store;
pub mod transcript;
pub mod usage;
pub mod util;

#[cfg(test)]
mod testing;
