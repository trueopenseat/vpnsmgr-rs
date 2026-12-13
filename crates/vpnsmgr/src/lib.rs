//! SoftEther VPN Server Manager: the desktop app's views and artwork, on
//! top of `vpnsmgr-core`.

// The core's modules, under the paths the views have always used.
pub use vpnsmgr_core::{
    backup, certgen, checks, config, connect_flow, dashboard, format, hamcore, loadable, messages,
    ops, pages, runtime, secrets, server_form, session, setup, smartcard, spec, updates,
};

pub mod art;
pub mod ui;
