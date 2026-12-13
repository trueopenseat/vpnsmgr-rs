//! `vpnsmgr-cli`: SoftEther VPN Server Manager on the command line. Its page
//! commands come from the same catalog as the desktop app's screens.

mod commands;
mod connect;
mod names;
mod table;

use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(
    name = "vpnsmgr-cli",
    version,
    about = "SoftEther VPN Server Manager on the command line",
    long_about = "SoftEther VPN Server Manager on the command line.\n\n\
        Every screen of the desktop app is a PAGE here: `pages` lists them, `show` reads \
        one, `set` changes a settings page and `do` runs a page's buttons. Names are the \
        app's, in any case, with spaces or dashes (\"Local bridges\", local-bridges).\n\n\
        Independent implementation; not related to the University of Tsukuba or the \
        SoftEther VPN Project."
)]
pub struct Cli {
    /// A server saved in the app (by name).
    #[arg(short, long, global = true, conflicts_with = "host")]
    pub server: Option<String>,
    /// Connect to this host instead of a saved server.
    #[arg(long, global = true)]
    pub host: Option<String>,
    /// Port with --host.
    #[arg(long, global = true, default_value_t = 443)]
    pub port: u16,
    /// Log in as this virtual hub's administrator with --host.
    #[arg(long, global = true)]
    pub login_hub: Option<String>,
    /// Work on this virtual hub's pages.
    #[arg(long, global = true, conflicts_with = "l3")]
    pub hub: Option<String>,
    /// Work on this layer-3 switch's pages.
    #[arg(long, global = true)]
    pub l3: Option<String>,
    /// Print the server's JSON instead of tables.
    #[arg(long, global = true)]
    pub json: bool,
    /// Answer yes to every question (deletes, restarts, new certificates).
    #[arg(short, long, global = true)]
    pub yes: bool,
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand, Debug)]
pub enum Command {
    /// The servers saved in the app (shared with it).
    Servers {
        #[command(subcommand)]
        action: Option<ServersCmd>,
    },
    /// The pages of the server, of --hub HUB or of --l3 SWITCH.
    Pages,
    /// A page's fields, or an action's (what `set` and `do` accept).
    Fields {
        page: String,
        action: Option<String>,
    },
    /// Read a page: its rows, settings or items.
    Show { page: String },
    /// Change fields of a settings page and save it.
    Set {
        page: String,
        /// FIELD=VALUE; `@path` reads a file.
        #[arg(required = true)]
        values: Vec<String>,
    },
    /// Run one of a page's actions (its buttons).
    Do {
        page: String,
        action: String,
        /// The row to act on: the first column's text, or KEY=VALUE.
        #[arg(long)]
        row: Option<String>,
        /// Where to save files (a file for downloads, a folder for exports).
        #[arg(long)]
        out: Option<std::path::PathBuf>,
        /// FIELD=VALUE; `@path` reads a file.
        values: Vec<String>,
    },
    /// Easy setup: FIELD=VALUE for its fields (see `fields setup`).
    Setup { values: Vec<String> },
    /// Call a JSON-RPC method directly.
    Call {
        method: String,
        /// Parameters as JSON (default `{}`).
        params: Option<String>,
    },
}

#[derive(Subcommand, Debug)]
pub enum ServersCmd {
    /// List the saved servers.
    List,
    /// Save a server. With --save-password, the password (VPNSMGR_PASSWORD or
    /// a prompt) goes to the system keychain, as in the app.
    Add {
        name: String,
        host: String,
        #[arg(long, default_value_t = 443)]
        port: u16,
        /// Log in as this virtual hub's administrator.
        #[arg(long)]
        login_hub: Option<String>,
        #[arg(long)]
        save_password: bool,
    },
    /// Remove a saved server and its saved passwords.
    Remove { name: String },
    /// Save every server and its saved passwords to a file (as the app's
    /// "Export servers"). The file password comes from
    /// VPNSMGR_FILE_PASSWORD or a prompt.
    Export {
        file: PathBuf,
        /// Write the passwords unencrypted.
        #[arg(long)]
        no_file_password: bool,
    },
    /// Add the servers in a file made by `servers export` or the app.
    Import { file: PathBuf },
}

fn main() {
    let cli = Cli::parse();
    let rt = vpnsmgr_core::runtime::Runtime::new().expect("start the network runtime");
    let handle = rt.handle();
    let code = match handle.block_on(commands::run(&cli, handle.clone())) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("vpnsmgr-cli: {e}");
            1
        }
    };
    drop(rt);
    std::process::exit(code);
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn arguments_are_consistent() {
        Cli::command().debug_assert();
    }

    #[test]
    fn global_options_go_anywhere() {
        let c = Cli::parse_from([
            "vpnsmgr-cli",
            "show",
            "users",
            "--hub",
            "VPN",
            "-s",
            "home",
            "--json",
        ]);
        assert_eq!(c.hub.as_deref(), Some("VPN"));
        assert_eq!(c.server.as_deref(), Some("home"));
        assert!(c.json);
        let c = Cli::parse_from([
            "vpnsmgr-cli",
            "do",
            "users",
            "create",
            "name=alice",
            "--row",
            "x",
        ]);
        let Command::Do { values, row, .. } = c.command else {
            panic!()
        };
        assert_eq!(values, ["name=alice"]);
        assert_eq!(row.as_deref(), Some("x"));
    }
}
