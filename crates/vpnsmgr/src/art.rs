//! The official manager's icons and pictures (SoftEther VPN, Apache 2.0; see
//! `assets/softether/NOTICE.md`), and where it shows them.

use crate::spec::{get_bool, get_u64};
use serde_json::Value;

macro_rules! art {
    ($($name:ident = $file:literal),* $(,)?) => {
        /// One embedded picture.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum Art { $($name),* }

        impl Art {
            pub const ALL: &[Art] = &[$(Art::$name),*];

            /// PNG bytes.
            pub fn png(self) -> &'static [u8] {
                match self {
                    $(Art::$name => include_bytes!(concat!("../assets/softether/", $file, ".png"))),*
                }
            }
        }
    };
}

art! {
    // Icons
    Azure = "azure", Bridge = "bridge", Cascade = "cascade",
    CascadeError = "cascadeoffline", CascadeOffline = "cascadeoffline2", Cert = "cert",
    CertX = "certx", Ddns = "ddns", Farm = "farm", Group = "group", GroupDeny = "groupdeny",
    Hub = "hub", HubOffline = "hub_offline", Ipsec = "ipsec", Information = "information",
    Internet = "internet", Key = "key", License = "license", Log = "log2", Machine = "machine",
    Nic = "nic", NicOffline = "nic_offline", OpenVpnIcon = "openvpn", Pass = "pass",
    PassDisable = "passdisable", Discard = "discard", DiscardDisable = "discarddisable",
    Protocol = "protocol", ProtocolX = "protocol2", ProtocolDhcp = "protocoldhcp",
    ProtocolOffline = "protocoloffline", Router = "router", Secure = "secure",
    ServerOnline = "server", ServerOffline = "server_offline", ServerCert = "servercert",
    SessionBridge = "sessionbridge", SessionMonitor = "sessionmonitor", Setup = "setup",
    SpecialListener = "speciallistener", Switch = "switch", SwitchOffline = "switchoffline",
    Tower = "tower", User = "user", UserAdmin = "useradmin", UserDeny = "userdeny",
    Vlan = "vlan", Vpn = "vpn", VpnServer = "vpnsvr", Warning = "warning", Dormant = "tray0",
    Memory = "memory", Display = "display", DateTime = "datetime", Link = "link2",
    // Pictures
    AboutBox = "aboutbox", AzureBanner = "azure", EtherIpBanner = "etherip",
    L2tpBanner = "l2tp", OpenVpnBanner = "openvpn", SstpBanner = "sstp",
    SpecialListenerBanner = "speciallistener", UpdateBanner = "update",
    VmBridge = "vmbridge", ServerFigure = "vpnserverfigure", VpnGateBanner = "vpngateen",
    ManagerLogo = "managerlogo", SecureBanner = "secure",
}

/// The icon beside a navigation entry, as on the official manager's buttons
/// and dialog titles.
pub fn page_icon(title: &str) -> Option<Art> {
    use Art::*;
    Some(match title {
        "Dashboard" => VpnServer,
        "Hubs" | "Properties" => Hub,
        "Listeners" | "Connections" | "TCP connections" | "IP table" | "NAT table"
        | "Routing table" => Protocol,
        "Encryption" | "Encryption and network" | "Trusted CAs" => ServerCert,
        "Keep-alive" | "IP access control" => Internet,
        "Syslog" | "Log files" | "Log settings" => Log,
        "Local bridges" => Bridge,
        "Network adapters" | "MAC table" | "Interfaces" => Nic,
        "Tagged VLAN" => Vlan,
        "Layer 3 switches" => Switch,
        "Clustering"
        | "Cluster members"
        | "Clustering configuration"
        | "Connection to cluster controller"
        | "Controller connection" => Farm,
        "IPsec / L2TP" => Ipsec,
        "EtherIP / L2TPv3" | "Configuration file" | "Default options" => Machine,
        "OpenVPN / SSTP" => OpenVpnIcon,
        "VPN over ICMP / DNS" => SpecialListener,
        "Dynamic DNS" => Ddns,
        "DDNS proxy" | "RADIUS" => Tower,
        "VPN Azure" => Azure,
        "VPN Gate" => Internet,
        "Capabilities" | "Status" | "Message" => Information,
        "Licenses" => License,
        "Users" => User,
        "Groups" => Group,
        "Access list" => Pass,
        "Sessions" => Vpn,
        "SecureNAT" => Router,
        "DHCP leases" => ProtocolDhcp,
        "Cascades" => Cascade,
        "Revoked certificates" => CertX,
        "Admin options" | "Extended options" => UserAdmin,
        _ => return None,
    })
}

/// Pictures the official manager shows on a page's dialog.
pub fn page_banners(title: &str) -> &'static [Art] {
    use Art::*;
    match title {
        "IPsec / L2TP" => &[L2tpBanner],
        "EtherIP / L2TPv3" => &[EtherIpBanner],
        "OpenVPN / SSTP" => &[OpenVpnBanner, SstpBanner],
        "VPN over ICMP / DNS" => &[SpecialListenerBanner],
        "VPN Azure" => &[AzureBanner],
        "VPN Gate" => &[VpnGateBanner],
        _ => &[],
    }
}

/// How a list chooses each row's icon, as the official manager does.
pub type RowIcon = fn(&Value) -> Art;

pub fn hub_row(r: &Value) -> Art {
    if get_bool(r, "Online_bool") {
        Art::Hub
    } else {
        Art::HubOffline
    }
}

pub fn listener_row(r: &Value) -> Art {
    if get_bool(r, "Errors_bool") {
        Art::ProtocolX
    } else if get_bool(r, "Enables_bool") {
        Art::Protocol
    } else {
        Art::ProtocolOffline
    }
}

pub fn user_row(r: &Value) -> Art {
    if get_bool(r, "DenyAccess_bool") {
        Art::UserDeny
    } else {
        Art::User
    }
}

pub fn group_row(r: &Value) -> Art {
    if get_bool(r, "DenyAccess_bool") {
        Art::GroupDeny
    } else {
        Art::Group
    }
}

pub fn session_row(r: &Value) -> Art {
    let b = |k| get_bool(r, k);
    let icon = if b("LinkMode_bool") {
        Art::Cascade
    } else if b("SecureNATMode_bool") {
        Art::Router
    } else if b("BridgeMode_bool") {
        Art::Bridge
    } else if b("Layer3Mode_bool") {
        Art::Switch
    } else if b("Client_BridgeMode_bool") {
        Art::SessionBridge
    } else if b("Client_MonitorMode_bool") {
        Art::SessionMonitor
    } else {
        Art::Vpn
    };
    if b("IsDormantEnabled_bool") && b("IsDormant_bool") {
        Art::Dormant
    } else {
        icon
    }
}

pub fn access_row(r: &Value) -> Art {
    match (get_bool(r, "Discard_bool"), get_bool(r, "Active_bool")) {
        (false, true) => Art::Pass,
        (false, false) => Art::PassDisable,
        (true, true) => Art::Discard,
        (true, false) => Art::DiscardDisable,
    }
}

pub fn cascade_row(r: &Value) -> Art {
    if !get_bool(r, "Online_bool") {
        Art::CascadeOffline
    } else if !get_bool(r, "Connected_bool") && get_u64(r, "LastError_u32") != 0 {
        Art::CascadeError
    } else {
        Art::Cascade
    }
}

pub fn bridge_row(r: &Value) -> Art {
    if get_bool(r, "TapMode_bool") {
        Art::Protocol
    } else if get_bool(r, "Active_bool") {
        Art::Nic
    } else {
        Art::NicOffline
    }
}

pub fn vlan_row(r: &Value) -> Art {
    if get_bool(r, "Enabled_bool") {
        Art::Nic
    } else {
        Art::NicOffline
    }
}

pub fn switch_row(r: &Value) -> Art {
    if get_bool(r, "Active_bool") {
        Art::Switch
    } else {
        Art::SwitchOffline
    }
}

pub fn farm_row(r: &Value) -> Art {
    if get_bool(r, "Controller_bool") {
        Art::Farm
    } else {
        Art::Tower
    }
}

pub fn cert_row(_: &Value) -> Art {
    Art::Cert
}
pub fn crl_row(_: &Value) -> Art {
    Art::CertX
}
pub fn log_row(_: &Value) -> Art {
    Art::Log
}
pub fn protocol_row(_: &Value) -> Art {
    Art::Protocol
}
pub fn nic_row(_: &Value) -> Art {
    Art::Nic
}
pub fn machine_row(_: &Value) -> Art {
    Art::Machine
}
pub fn internet_row(_: &Value) -> Art {
    Art::Internet
}
pub fn license_row(_: &Value) -> Art {
    Art::License
}
pub fn key_row(_: &Value) -> Art {
    Art::Key
}

/// The row icon for a list read with `method`, as the official manager's
/// list for the same data.
pub fn row_icon(method: &str) -> Option<RowIcon> {
    Some(match method {
        "EnumHub" => hub_row,
        "EnumListener" => listener_row,
        "EnumConnection" | "EnumL3Table" | "EnumIpTable" | "EnumNAT" => protocol_row,
        "EnumLocalBridge" => bridge_row,
        "EnumEthernet" | "EnumL3If" | "EnumMacTable" => nic_row,
        "EnumL3Switch" => switch_row,
        "EnumEtherIpId" => key_row,
        "EnumFarmMember" => farm_row,
        "EnumLogFile" => log_row,
        "EnumEthVLan" => vlan_row,
        "EnumLicenseKey" => license_row,
        "GetCaps" | "GetDefaultHubAdminOptions" | "GetHubAdminOptions" | "GetHubExtOptions" => {
            machine_row
        }
        "EnumUser" => user_row,
        "EnumGroup" => group_row,
        "EnumSession" => session_row,
        "EnumDHCP" => dhcp_row,
        "EnumLink" => cascade_row,
        "EnumCa" => cert_row,
        "EnumCrl" => crl_row,
        "EnumAccess" => access_row,
        "GetAcList" => internet_row,
        _ => return None,
    })
}

pub fn dhcp_row(_: &Value) -> Art {
    Art::ProtocolDhcp
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn every_list_and_page_has_an_icon() {
        use crate::pages::{hub_pages, l3_switch_pages, server_pages};
        use crate::session::ServerKind::*;
        use crate::spec::Page;
        let all = &|_: &str| true;
        let mut pages = l3_switch_pages();
        for kind in [Standalone, ClusterController, ClusterMember, Bridge] {
            pages.extend(server_pages(kind, false, all));
            pages.extend(hub_pages(kind, all));
        }
        let mut missing = vec![];
        for (title, page) in pages {
            if page_icon(title).is_none() {
                missing.push(format!("page {title}"));
            }
            let method = match &page {
                Page::List(p) => p.method,
                Page::Array(p) => p.get,
                _ => continue,
            };
            if row_icon(method).is_none() {
                missing.push(format!("rows of {title} ({method})"));
            }
        }
        missing.sort();
        missing.dedup();
        assert!(missing.is_empty(), "no icon for: {missing:?}");
    }

    #[test]
    fn every_picture_is_a_png() {
        for a in Art::ALL {
            assert_eq!(&a.png()[..8], b"\x89PNG\r\n\x1a\n", "{a:?}");
        }
    }

    #[test]
    fn rows_follow_the_official_rules() {
        assert_eq!(hub_row(&json!({"Online_bool": false})), Art::HubOffline);
        assert_eq!(
            access_row(&json!({"Discard_bool": true, "Active_bool": false})),
            Art::DiscardDisable
        );
        assert_eq!(
            cascade_row(&json!({"Online_bool": true, "Connected_bool": false, "LastError_u32": 1})),
            Art::CascadeError
        );
        assert_eq!(
            session_row(&json!({"SecureNATMode_bool": true})),
            Art::Router
        );
        assert_eq!(
            session_row(&json!({"Client_BridgeMode_bool": true})),
            Art::SessionBridge
        );
        assert_eq!(bridge_row(&json!({"TapMode_bool": true})), Art::Protocol);
        assert_eq!(user_row(&json!({"DenyAccess_bool": true})), Art::UserDeny);
    }
}
