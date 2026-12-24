//! keep's core: a persistent password manager for AI agents on Omarchy.
//!
//! Secrets are saved by name in the login keyring, each with a description
//! (label, note, username, domains, the programs and uses it is allowed) that
//! only the person can widen. Agents use them through the MCP tools in
//! [`tools`]: handed to a command, typed at a prompt or filled into a page,
//! and never returned. The person is reached by notification first
//! ([`person`]), so nothing takes their screen unasked.
//!
//! Nothing here prints. The command line in `main.rs` is the only code that
//! writes to standard output or standard error.

pub mod app;
pub mod audit;
pub mod cli;
pub mod clip;
pub mod export;
pub mod exposure;
mod files;
pub mod fill;
pub mod hooks;
pub mod import;
pub mod item;
pub mod make;
pub mod mcp;
pub mod paths;
pub mod person;
pub mod request;
pub mod run;
pub mod scrub;
pub mod settings;
pub mod store;
pub mod tools;
pub mod typing;
pub mod wipe;
