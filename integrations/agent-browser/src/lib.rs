//! Agent Browser connects browser tools to Brave and Omarchy web apps.
//!
//! The extension in each browser profile does the work through
//! `chrome.debugger` (CDP). The browser starts this program as the
//! extension's native messaging host ([`host`]), which opens a unix socket per
//! profile. The MCP server ([`mcp`]) finds those sockets ([`client`]),
//! checks each tool call ([`tools`]), forwards it, and logs it ([`audit`]).
//! Nothing in the library prints: the binary's frontends do.

pub mod audit;
pub mod client;
pub mod extra;
pub mod frame;
pub mod host;
pub mod install;
pub mod local;
pub mod mcp;
pub mod paths;
pub mod status;
pub mod tools;
