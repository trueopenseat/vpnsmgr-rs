//! Which update to look for on a connected server, and whether to tell.

use crate::config::Profiles;
use softether_api::update::{self, Update};

/// What the official manager checks a connected server's build under.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub family: String,
    pub software: String,
    pub build: u32,
}

impl Target {
    /// `None` when the server's family is unknown, as the official manager
    /// then skips the check.
    pub fn new(
        reported_family: &str,
        product: &str,
        build: u32,
        bridge: bool,
        host: &str,
    ) -> Option<Target> {
        Some(Target {
            family: update::family(reported_family, product)?,
            software: update::server_software(bridge, host),
            build,
        })
    }

    /// Key under which a dismissed build is remembered.
    pub fn key(&self) -> String {
        format!("{}/{}", self.family, self.software)
    }
}

/// Whether to show `found` for `t`: checks are on and the user has not
/// dismissed this build or a newer one.
pub fn should_tell(p: &Profiles, t: &Target, found: &Update) -> bool {
    p.check_updates
        && p.ignored_updates
            .get(&t.key())
            .is_none_or(|b| found.build > *b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(build: u32) -> Update {
        Update {
            date: "2026-01-01".into(),
            build,
            version: "5.03".into(),
            url: "https://example.com".into(),
        }
    }

    #[test]
    fn targets_follow_the_official_manager() {
        let t = Target::new(
            "",
            "SoftEther VPN Server (64 bit)",
            9821,
            false,
            "vpn.example.com",
        )
        .unwrap();
        assert_eq!(t.family, "softether");
        assert_eq!(t.software, "vpnserver@vpn.example.com");
        assert_eq!(t.key(), "softether/vpnserver@vpn.example.com");
        assert!(Target::new("", "Something else", 1, false, "h").is_none());
    }

    #[test]
    fn dismissed_builds_stay_quiet_until_a_newer_one() {
        let t = Target::new("softether", "", 9000, false, "h").unwrap();
        let mut p = Profiles::default();
        assert!(!p.check_updates, "checks are opt-in");
        assert!(!should_tell(&p, &t, &found(9100)));
        p.check_updates = true;
        assert!(should_tell(&p, &t, &found(9100)));
        p.ignored_updates.insert(t.key(), 9100);
        assert!(!should_tell(&p, &t, &found(9100)));
        assert!(should_tell(&p, &t, &found(9200)));
        p.check_updates = false;
        assert!(!should_tell(&p, &t, &found(9200)));
    }
}
