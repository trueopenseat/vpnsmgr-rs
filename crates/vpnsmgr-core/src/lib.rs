//! SoftEther VPN Server Manager without the window: every screen of the
//! manager as data (the page catalog), the logic that loads and saves them,
//! Easy setup, certificates, smart cards and the saved server list. The
//! desktop app (`vpnsmgr`) and the command-line tool (`vpnsmgr-cli`) share it.

pub mod backup;
pub mod certgen;
pub mod checks;
pub mod config;
pub mod connect_flow;
pub mod dashboard;
pub mod format;
pub mod hamcore;
pub mod loadable;
pub mod messages;
pub mod ops;
pub mod pages;
pub mod runtime;
pub mod secrets;
pub mod server_form;
pub mod session;
pub mod setup;
#[cfg(feature = "smartcard")]
pub mod smartcard;
pub mod spec;
pub mod updates;
