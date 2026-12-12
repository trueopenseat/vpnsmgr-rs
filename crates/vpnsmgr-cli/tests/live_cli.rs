//! The `vpnsmgr-cli` binary against a real SoftEther VPN Server: saved
//! servers, pages, settings, a hub with a user, the access list, a download,
//! Easy setup and raw calls, with and without --json.
//!
//! `VPNSMGR_LIVE_PASSWORD=<password> cargo test -p vpnsmgr-cli --test live_cli -- --ignored --nocapture`

use serde_json::Value;
use std::process::Command;

const HUB: &str = "LIVECLI";
const SETUP_HUB: &str = "LIVECLISETUP";

/// `--hub HUB` followed by `rest`.
fn with<'a>(rest: &[&'a str]) -> Vec<&'a str> {
    let mut v = vec!["--hub", HUB];
    v.extend_from_slice(rest);
    v
}

struct Cli {
    config: tempfile::TempDir,
    out: tempfile::TempDir,
}

impl Cli {
    fn new() -> Self {
        Cli {
            config: tempfile::tempdir().unwrap(),
            out: tempfile::tempdir().unwrap(),
        }
    }

    /// Runs the CLI against the saved server "live"; returns stdout, or
    /// stderr as the error.
    fn run(&self, args: &[&str]) -> Result<String, String> {
        let o = Command::new(env!("CARGO_BIN_EXE_vpnsmgr-cli"))
            .args(["-s", "live"])
            .args(args)
            .current_dir(self.out.path())
            .env("VPNSMGR_CONFIG", self.config.path().join("servers.toml"))
            .env(
                "VPNSMGR_PASSWORD",
                std::env::var("VPNSMGR_LIVE_PASSWORD").expect("VPNSMGR_LIVE_PASSWORD"),
            )
            .output()
            .unwrap();
        let (out, err) = (
            String::from_utf8_lossy(&o.stdout).into_owned(),
            String::from_utf8_lossy(&o.stderr).into_owned(),
        );
        println!("$ vpnsmgr-cli {}\n{out}{err}", args.join(" "));
        if o.status.success() {
            Ok(out)
        } else {
            Err(err)
        }
    }

    fn ok(&self, args: &[&str]) -> String {
        self.run(args)
            .unwrap_or_else(|e| panic!("vpnsmgr-cli {}: {e}", args.join(" ")))
    }

    fn json(&self, args: &[&str]) -> Value {
        let mut a = args.to_vec();
        a.push("--json");
        serde_json::from_str(&self.ok(&a)).unwrap()
    }
}

#[test]
#[ignore]
fn the_cli_manages_a_live_server() {
    let cli = Cli::new();
    let port = std::env::var("VPNSMGR_LIVE_PORT").unwrap_or_else(|_| "5555".into());
    cli.ok(&["servers", "add", "live", "127.0.0.1", "--port", &port]);
    assert!(cli.ok(&["servers"]).contains("127.0.0.1:"));

    // A new certificate is refused without a terminal, then trusted with --yes
    // and remembered.
    let e = cli.run(&["pages"]).unwrap_err();
    assert!(e.contains("SHA-256") && e.contains("--yes"), "{e}");
    let pages = cli.ok(&["--yes", "pages"]);
    assert!(pages.contains("listeners") && pages.contains("keep-alive"));
    assert!(cli.json(&["servers"])[0]["certificate"].is_string());

    // Lists and settings.
    assert!(
        cli.ok(&["show", "listeners"])
            .contains(&format!("TCP {port}"))
    );
    let before = cli.json(&["show", "keep-alive"])["KeepConnectInterval_u32"].clone();
    cli.ok(&["set", "keep-alive", "interval=77"]);
    assert_eq!(
        cli.json(&["show", "keep-alive"])["KeepConnectInterval_u32"],
        77
    );
    cli.ok(&["set", "keep-alive", &format!("interval={before}")]);
    let e = cli.run(&["set", "keep-alive", "interval=0"]).unwrap_err();
    assert!(e.contains("keepconnectinterval"), "{e}");

    // A hub with a user, edited, and an access list rule.
    for h in [HUB, SETUP_HUB] {
        let _ = cli.run(&["--yes", "do", "hubs", "delete", "--row", h]);
    }
    cli.ok(&["do", "hubs", "create", &format!("hubname={HUB}")]);
    let hubs = cli.json(&["show", "hubs"]);
    assert!(
        hubs.as_array()
            .unwrap()
            .iter()
            .any(|h| h["HubName_str"] == HUB)
    );
    cli.ok(&with(&[
        "do",
        "users",
        "create",
        "name=alice",
        "password=pw",
        "realname=Alice",
    ]));
    cli.ok(&with(&[
        "do",
        "users",
        "edit",
        "--row",
        "alice",
        "note=from cli",
    ]));
    let users = cli.json(&with(&["show", "users"]));
    assert_eq!(users[0]["Note_utf"], "from cli");
    cli.ok(&with(&[
        "do",
        "access-list",
        "add",
        "note=web",
        "protocol=tcp",
        "destportstart=80",
        "destportend=80",
    ]));
    assert!(cli.ok(&with(&["show", "access-list"])).contains("web"));
    cli.ok(&with(&[
        "--yes",
        "do",
        "access-list",
        "delete",
        "--row",
        "note=web",
    ]));
    assert!(!cli.ok(&with(&["show", "access-list"])).contains("web"));

    // Deleting asks first.
    let e = cli
        .run(&with(&["do", "users", "delete", "--row", "alice"]))
        .unwrap_err();
    assert!(e.contains("--yes"), "{e}");
    cli.ok(&with(&["--yes", "do", "users", "delete", "--row", "alice"]));

    // A download.
    cli.ok(&["do", "configuration-file", "save-to-file"]);
    let config = std::fs::read_to_string(cli.out.path().join("vpn_server.config")).unwrap();
    assert!(config.contains("declare root"));
    assert!(
        cli.run(&["do", "configuration-file", "save-to-file"])
            .is_err(),
        "no overwrite"
    );

    // Easy setup.
    cli.ok(&[
        "--yes",
        "setup",
        &format!("hub={SETUP_HUB}"),
        "user=bob",
        "password=pw",
    ]);
    assert!(
        cli.ok(&["--hub", SETUP_HUB, "show", "users"])
            .contains("bob")
    );

    // Raw calls.
    let info = cli.ok(&["call", "GetServerInfo"]);
    assert!(info.contains("ServerProductName_str"));

    for h in [HUB, SETUP_HUB] {
        cli.ok(&["--yes", "do", "hubs", "delete", "--row", h]);
    }
    cli.ok(&["--yes", "servers", "remove", "live"]);
    assert!(!cli.ok(&["servers"]).contains("live"));
}
