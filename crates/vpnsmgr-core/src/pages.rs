//! Every server and hub screen, as data. See `spec.rs` for the vocabulary and
//! the test at the bottom for the check against the API schema.

use crate::spec::*;
use serde_json::{Value, json};
use std::rc::Rc;

// ----- choices -------------------------------------------------------------

pub const HUB_TYPES: &[(u32, &str)] = &[
    (0, "Standalone"),
    (1, "Cluster: static"),
    (2, "Cluster: dynamic"),
];
pub const USER_AUTH: &[(u32, &str)] = &[
    (0, "Anonymous"),
    (1, "Password"),
    (2, "Individual certificate"),
    (3, "Signed certificate"),
    (4, "RADIUS"),
    (5, "NT domain / Active Directory"),
];
pub const CLIENT_AUTH: &[(u32, &str)] = &[
    (0, "Anonymous"),
    (1, "Password (hashed)"),
    (2, "Password"),
    (3, "Client certificate"),
];
pub const PROXY: &[(u32, &str)] = &[
    (0, "Direct TCP/IP"),
    (1, "HTTP proxy"),
    (2, "SOCKS4 proxy"),
    (3, "SOCKS5 proxy"),
];
pub const CONNECTION_TYPES: &[(u32, &str)] = &[
    (0, "VPN client"),
    (1, "Initializing"),
    (2, "Login"),
    (3, "Additional connection"),
    (4, "Cluster RPC"),
    (5, "Admin RPC"),
    (6, "Hub enumeration"),
    (7, "Password change"),
    (8, "SSTP"),
    (9, "OpenVPN"),
];
pub const NAT_PROTOCOLS: &[(u32, &str)] = &[(0, "TCP"), (1, "UDP"), (2, "DNS"), (3, "ICMP")];
pub const NAT_TCP_STATE: &[(u32, &str)] = &[
    (0, "Connecting"),
    (1, "Sending reset"),
    (2, "Connected"),
    (3, "Established"),
    (4, "Waiting to disconnect"),
];
pub const LOG_SWITCH: &[(u32, &str)] = &[
    (0, "No switching"),
    (1, "Every second"),
    (2, "Every minute"),
    (3, "Every hour"),
    (4, "Every day"),
    (5, "Every month"),
];
pub const PACKET_LOG: &[(u32, &str)] = &[(0, "None"), (1, "Header only"), (2, "All payloads")];
pub const KEEPALIVE_PROTO: &[(u32, &str)] = &[(0, "TCP/IP"), (1, "UDP/IP")];
pub const SYSLOG: &[(u32, &str)] = &[
    (0, "Do not use syslog"),
    (1, "Server log"),
    (2, "Server and hub security logs"),
    (3, "Server, hub security and packet logs"),
];
pub const SERVER_TYPES: &[(u32, &str)] = &[
    (0, "Standalone server"),
    (1, "Cluster controller"),
    (2, "Cluster member server"),
];
pub const SESSION_STATUS: &[(u32, &str)] = &[
    (0, "Connecting"),
    (1, "Negotiating"),
    (2, "Authenticating"),
    (3, "Established"),
    (4, "Retrying"),
    (5, "Idle"),
];
pub const IP_PROTOCOLS: &[(u32, &str)] = &[
    (0, "All protocols"),
    (1, "ICMPv4"),
    (6, "TCP"),
    (17, "UDP"),
    (58, "ICMPv6"),
];
pub const PASS_DISCARD: &[(u32, &str)] = &[(0, "Pass"), (1, "Discard")];

// ----- helpers -------------------------------------------------------------

/// Puts `field` in place of the form's field with the same key.
fn replace_field(form: &mut Form, field: Field) {
    let slot = form
        .fields
        .iter_mut()
        .find(|f| f.key == field.key)
        .unwrap_or_else(|| panic!("no field {}", field.key));
    *slot = field;
}

fn form(title: &'static str, fields: Vec<Field>) -> Form {
    Form {
        title,
        fields,
        defaults: None,
        prepare: None,
        confirm: None,
    }
}

/// The server's default security policy (`GetDefaultPolicy` in Account.c).
pub fn default_policy() -> Value {
    json!({"policy:Access_bool": true, "policy:MaxConnection_u32": 32, "policy:TimeOut_u32": 20})
}

fn none() -> ParamsFn {
    params(|_, _| json!({}))
}

fn row_param(key: &'static str, row_key: &'static str) -> ParamsFn {
    params(move |_, row| json!({ key: get(row, row_key).clone() }))
}

fn fixed(v: Value) -> ParamsFn {
    params(move |_, _| v.clone())
}

fn list(title: &'static str, method: &'static str, p: ParamsFn, rows: &'static str) -> ListPage {
    ListPage {
        title,
        method,
        params: p,
        rows,
        columns: vec![],
        actions: vec![],
        live: false,
        keep: None,
        notice: None,
        description: None,
    }
}

fn settings(
    title: &'static str,
    get: &'static str,
    set: Option<&'static str>,
    p: ParamsFn,
) -> SettingsPage {
    SettingsPage {
        title,
        get,
        set,
        params: p,
        fields: vec![],
        description: None,
        actions: vec![],
        live: false,
        validate: None,
        confirm: None,
    }
}

fn traffic(prefix: &'static str) -> Column {
    let keys: Vec<&'static str> = match prefix {
        "Ex." => vec![
            "Ex.Recv.BroadcastBytes_u64",
            "Ex.Recv.UnicastBytes_u64",
            "Ex.Send.BroadcastBytes_u64",
            "Ex.Send.UnicastBytes_u64",
        ],
        _ => vec![
            "Recv.BroadcastBytes_u64",
            "Recv.UnicastBytes_u64",
            "Send.BroadcastBytes_u64",
            "Send.UnicastBytes_u64",
        ],
    };
    let k2 = keys.clone();
    Column::new("Transfer", 110., keys, move |r| {
        crate::format::bytes(k2.iter().map(|k| get_u64(r, k)).sum())
    })
}

fn mac_column(header: &'static str, key: &'static str) -> Column {
    Column::new(header, 150., vec![key], move |r| hex(&get_bin(r, key), "-"))
}

/// Security policy fields for users and groups.
pub fn policy_fields() -> Vec<Field> {
    vec![
        Field::section("Security policy"),
        Field::bool("UsePolicy_bool", "Set security policy"),
        Field::bool("policy:Access_bool", "Allow access"),
        Field::bool("policy:DHCPFilter_bool", "Filter DHCP packets (IPv4)"),
        Field::bool(
            "policy:DHCPNoServer_bool",
            "Disallow DHCP server operation (IPv4)",
        ),
        Field::bool(
            "policy:DHCPForce_bool",
            "Enforce DHCP-allocated IP addresses (IPv4)",
        ),
        Field::bool("policy:NoBridge_bool", "Deny bridge operation"),
        Field::bool("policy:NoRouting_bool", "Deny routing operation (IPv4)"),
        Field::bool("policy:CheckMac_bool", "Deny MAC address duplication"),
        Field::bool("policy:CheckIP_bool", "Deny IP address duplication (IPv4)"),
        Field::bool(
            "policy:ArpDhcpOnly_bool",
            "Deny non-ARP / non-DHCP / non-ICMPv6 broadcasts",
        ),
        Field::bool("policy:PrivacyFilter_bool", "Privacy filter mode"),
        Field::bool(
            "policy:NoServer_bool",
            "Deny operation as TCP/IP server (IPv4)",
        ),
        Field::bool(
            "policy:NoBroadcastLimiter_bool",
            "Unlimited number of broadcasts",
        ),
        Field::bool("policy:MonitorPort_bool", "Allow monitoring mode"),
        Field::uint(
            "policy:MaxConnection_u32",
            "Maximum number of TCP connections",
        ),
        Field::uint("policy:TimeOut_u32", "Time-out period (seconds)"),
        Field::uint("policy:MaxMac_u32", "Maximum number of MAC addresses"),
        Field::uint("policy:MaxIP_u32", "Maximum number of IP addresses (IPv4)"),
        Field::uint(
            "policy:MaxUpload_u32",
            "Upload bandwidth (bps, 0 = unlimited)",
        ),
        Field::uint(
            "policy:MaxDownload_u32",
            "Download bandwidth (bps, 0 = unlimited)",
        ),
        Field::bool("policy:FixPassword_bool", "Deny changing password"),
        Field::uint(
            "policy:MultiLogins_u32",
            "Maximum number of multiple logins",
        ),
        Field::bool("policy:NoQoS_bool", "Deny VoIP / QoS function"),
        Field::bool("policy:RSandRAFilter_bool", "Filter RS / RA packets (IPv6)"),
        Field::bool("policy:RAFilter_bool", "Filter RA packets (IPv6)"),
        Field::bool("policy:DHCPv6Filter_bool", "Filter DHCP packets (IPv6)"),
        Field::bool(
            "policy:DHCPv6NoServer_bool",
            "Disallow DHCP server operation (IPv6)",
        ),
        Field::bool("policy:NoRoutingV6_bool", "Deny routing operation (IPv6)"),
        Field::bool(
            "policy:CheckIPv6_bool",
            "Deny IP address duplication (IPv6)",
        ),
        Field::bool(
            "policy:NoServerV6_bool",
            "Deny operation as TCP/IP server (IPv6)",
        ),
        Field::uint(
            "policy:MaxIPv6_u32",
            "Maximum number of IP addresses (IPv6)",
        ),
        Field::bool(
            "policy:NoSavePassword_bool",
            "Disallow password save in VPN Client",
        ),
        Field::uint(
            "policy:AutoDisconnect_u32",
            "VPN Client automatic disconnect (seconds)",
        ),
        Field::bool("policy:FilterIPv4_bool", "Filter all IPv4 packets"),
        Field::bool("policy:FilterIPv6_bool", "Filter all IPv6 packets"),
        Field::bool("policy:FilterNonIP_bool", "Filter all non-IP packets"),
        Field::bool(
            "policy:NoIPv6DefaultRouterInRA_bool",
            "No default router on IPv6 RA",
        ),
        Field::bool(
            "policy:NoIPv6DefaultRouterInRAWhenIPv6_bool",
            "No default router on IPv6 RA (physical IPv6)",
        ),
        Field::uint("policy:VLanId_u32", "VLAN ID (IEEE 802.1Q)"),
    ]
}

/// Security policy fields a cascade connection supports.
pub fn cascade_policy_fields() -> Vec<Field> {
    vec![
        Field::section("Cascade security policy"),
        Field::bool("policy:DHCPFilter_bool", "Filter DHCP packets (IPv4)"),
        Field::bool(
            "policy:DHCPNoServer_bool",
            "Disallow DHCP server operation (IPv4)",
        ),
        Field::bool(
            "policy:DHCPForce_bool",
            "Enforce DHCP-allocated IP addresses (IPv4)",
        ),
        Field::bool("SecPol_CheckMac_bool", "Deny MAC address duplication"),
        Field::bool("SecPol_CheckIP_bool", "Deny IP address duplication (IPv4)"),
        Field::bool(
            "policy:ArpDhcpOnly_bool",
            "Deny non-ARP / non-DHCP / non-ICMPv6 broadcasts",
        ),
        Field::bool("policy:PrivacyFilter_bool", "Privacy filter mode"),
        Field::bool(
            "policy:NoServer_bool",
            "Deny operation as TCP/IP server (IPv4)",
        ),
        Field::bool(
            "policy:NoBroadcastLimiter_bool",
            "Unlimited number of broadcasts",
        ),
        Field::uint("policy:MaxMac_u32", "Maximum number of MAC addresses"),
        Field::uint("policy:MaxIP_u32", "Maximum number of IP addresses (IPv4)"),
        Field::uint(
            "policy:MaxUpload_u32",
            "Upload bandwidth (bps, 0 = unlimited)",
        ),
        Field::uint(
            "policy:MaxDownload_u32",
            "Download bandwidth (bps, 0 = unlimited)",
        ),
        Field::bool("policy:RSandRAFilter_bool", "Filter RS / RA packets (IPv6)"),
        Field::bool("SecPol_RAFilter_bool", "Filter RA packets (IPv6)"),
        Field::bool("policy:DHCPv6Filter_bool", "Filter DHCP packets (IPv6)"),
        Field::bool(
            "policy:DHCPv6NoServer_bool",
            "Disallow DHCP server operation (IPv6)",
        ),
        Field::bool(
            "SecPol_CheckIPv6_bool",
            "Deny IP address duplication (IPv6)",
        ),
        Field::bool(
            "policy:NoServerV6_bool",
            "Deny operation as TCP/IP server (IPv6)",
        ),
        Field::uint(
            "policy:MaxIPv6_u32",
            "Maximum number of IP addresses (IPv6)",
        ),
        Field::bool("policy:FilterIPv4_bool", "Filter all IPv4 packets"),
        Field::bool("policy:FilterIPv6_bool", "Filter all IPv6 packets"),
        Field::bool("policy:FilterNonIP_bool", "Filter all non-IP packets"),
        Field::bool(
            "policy:NoIPv6DefaultRouterInRA_bool",
            "No default router on IPv6 RA",
        ),
        Field::uint("policy:VLanId_u32", "VLAN ID (IEEE 802.1Q)"),
    ]
}

// ----- server pages --------------------------------------------------------

pub fn hubs(can_create_delete: bool, cluster_controller: bool) -> ListPage {
    let mut hub_form = vec![
        Field::text("HubName_str", "Virtual hub name")
            .required()
            .create_only(),
        Field::password("AdminPasswordPlainText_str", "Hub administrator password")
            .help("Leave empty to keep the current password."),
        Field::bool("Online_bool", "Online"),
        Field::uint("MaxSession_u32", "Maximum sessions (0 = unlimited)"),
        Field::bool("NoEnum_bool", "Hide this hub from anonymous enumeration"),
    ];
    if cluster_controller {
        hub_form.push(Field::choice("HubType_u32", "Type in cluster", HUB_TYPES));
    }
    let mut p = list("Virtual hubs", "EnumHub", none(), "HubList");
    p.live = true;
    p.columns = vec![
        Column::str("Name", "HubName_str", 160.),
        Column::yes_no("Status", "Online_bool", "Online", "Offline", 80.),
        Column::choice("Type", "HubType_u32", HUB_TYPES, 120.),
        Column::num("Users", "NumUsers_u32", 60.),
        Column::num("Groups", "NumGroups_u32", 60.),
        Column::num("Sessions", "NumSessions_u32", 70.),
        Column::num("MAC tables", "NumMacTables_u32", 80.),
        Column::num("IP tables", "NumIpTables_u32", 80.),
        Column::num("Logins", "NumLogin_u32", 60.),
        Column::date("Last login", "LastLoginTime_dt", 150.),
        Column::date("Last communication", "LastCommTime_dt", 150.),
        traffic("Ex."),
    ];
    p.actions.push(Action::Open {
        label: "Manage",
        target: Target::Hub,
    });
    if can_create_delete {
        p.actions.push(Action::Form {
            label: "Create",
            method: "CreateHub",
            form: form("Create virtual hub", {
                let mut f = hub_form.clone();
                f[1] = Field::password("AdminPasswordPlainText_str", "Hub administrator password");
                f
            }),
            base: fixed(json!({"Online_bool": true})),
            needs_row: false,
        });
    }
    p.actions.push(Action::Edit {
        label: "Properties",
        get: "GetHub",
        set: "SetHub",
        form: form("Virtual hub properties", hub_form),
        key: row_param("HubName_str", "HubName_str"),
    });
    p.actions.push(Action::Call {
        label: "Online",
        method: "SetHubOnline",
        params: params(|_, r| json!({"HubName_str": get(r, "HubName_str"), "Online_bool": true})),
        needs_row: true,
        confirm: None,
    });
    p.actions.push(Action::Call {
        label: "Offline",
        method: "SetHubOnline",
        params: params(|_, r| json!({"HubName_str": get(r, "HubName_str"), "Online_bool": false})),
        needs_row: true,
        confirm: Some("Take this virtual hub offline? Connected sessions will be disconnected."),
    });
    p.actions.push(Action::Details {
        label: "Status",
        method: "GetHubStatus",
        key: row_param("HubName_str", "HubName_str"),
        needs_row: true,
    });
    if can_create_delete {
        p.actions.push(Action::Delete {
            label: "Delete",
            method: "DeleteHub",
            key: row_param("HubName_str", "HubName_str"),
            confirm: "Delete this virtual hub and all its users, groups and settings?",
        });
    }
    p
}

pub fn listeners() -> ListPage {
    let mut p = list("Listeners", "EnumListener", none(), "ListenerList");
    p.live = true;
    p.columns = vec![
        Column::new("Port", 100., vec!["Ports_u32"], |r| {
            format!("TCP {}", get_u64(r, "Ports_u32"))
        }),
        Column::new("Status", 140., vec!["Enables_bool", "Errors_bool"], |r| {
            listener_status(get_bool(r, "Enables_bool"), get_bool(r, "Errors_bool")).into()
        }),
    ];
    p.actions = vec![
        Action::Form {
            label: "Create",
            method: "CreateListener",
            form: form(
                "Create listener",
                vec![Field::int("Port_u32", "TCP port", 1, 65535).required()],
            ),
            base: fixed(json!({"Enable_bool": true})),
            needs_row: false,
        },
        Action::Call {
            label: "Start",
            method: "EnableListener",
            params: params(|_, r| json!({"Port_u32": get(r, "Ports_u32"), "Enable_bool": true})),
            needs_row: true,
            confirm: None,
        },
        Action::Call {
            label: "Stop",
            method: "EnableListener",
            params: params(|_, r| json!({"Port_u32": get(r, "Ports_u32"), "Enable_bool": false})),
            needs_row: true,
            confirm: Some("Stop this listener? Connections on this port will be refused."),
        },
        Action::Delete {
            label: "Delete",
            method: "DeleteListener",
            key: row_param("Port_u32", "Ports_u32"),
            confirm: "Delete this listener?",
        },
    ];
    p
}

pub fn listener_status(enabled: bool, error: bool) -> &'static str {
    match (enabled, error) {
        (false, _) => "Stopped",
        (true, true) => "Error",
        (true, false) => "Listening",
    }
}

pub fn connections() -> ListPage {
    let mut p = list(
        "TCP connections",
        "EnumConnection",
        none(),
        "ConnectionList",
    );
    p.live = true;
    p.columns = vec![
        Column::str("Name", "Name_str", 160.),
        Column::new(
            "Source",
            200.,
            vec!["Hostname_str", "Ip_ip", "Port_u32"],
            |r| {
                let host = get_str(r, "Hostname_str");
                let ip = get_str(r, "Ip_ip");
                let shown = if host.is_empty() || host == ip {
                    ip
                } else {
                    format!("{host} ({ip})")
                };
                format!("{shown}:{}", get_u64(r, "Port_u32"))
            },
        ),
        Column::date("Connected", "ConnectedTime_dt", 150.),
        Column::choice("Type", "Type_u32", CONNECTION_TYPES, 140.),
    ];
    p.actions = vec![
        Action::Details {
            label: "Details",
            method: "GetConnectionInfo",
            key: row_param("Name_str", "Name_str"),
            needs_row: true,
        },
        Action::Delete {
            label: "Disconnect",
            method: "DisconnectConnection",
            key: row_param("Name_str", "Name_str"),
            confirm: "Disconnect this TCP connection?",
        },
    ];
    p
}

pub fn local_bridges() -> ListPage {
    let mut p = list(
        "Local bridges",
        "EnumLocalBridge",
        none(),
        "LocalBridgeList",
    );
    p.live = true;
    p.columns = vec![
        Column::str("Virtual hub", "HubNameLB_str", 160.),
        Column::str("Network adapter / tap device", "DeviceName_str", 260.),
        Column::new("Status", 140., vec!["Online_bool", "Active_bool"], |r| {
            match (get_bool(r, "Online_bool"), get_bool(r, "Active_bool")) {
                (false, _) => "Offline",
                (true, true) => "Operating",
                (true, false) => "Error",
            }
            .into()
        }),
        Column::yes_no("Tap device", "TapMode_bool", "Yes", "No", 90.),
    ];
    p.actions = vec![
        Action::Form {
            label: "Create",
            method: "AddLocalBridge",
            form: Form {
                confirm: Some(bridge_warnings),
                ..form(
                    "Create local bridge",
                    vec![
                        Field::text("HubNameLB_str", "Virtual hub")
                            .required()
                            .lookup(&[crate::spec::HUBS]),
                        Field::text("DeviceName_str", "Network adapter or new tap device name")
                            .required()
                            .lookup(&[crate::spec::ADAPTERS])
                            .help("Pick a network adapter, or name a new tap device."),
                        Field::bool("TapMode_bool", "Create a new tap device (Linux)"),
                    ],
                )
            },
            base: none(),
            needs_row: false,
        },
        Action::Delete {
            label: "Delete",
            method: "DeleteLocalBridge",
            key: params(
                |_, r| json!({"HubNameLB_str": get(r, "HubNameLB_str"), "DeviceName_str": get(r, "DeviceName_str")}),
            ),
            confirm: "Delete this local bridge?",
        },
        Action::Details {
            label: "Bridge support",
            method: "GetBridgeSupport",
            key: none(),
            needs_row: false,
        },
    ];
    p.notice = Some(crate::spec::Notice {
        method: "GetBridgeSupport",
        text: bridge_support_notice,
    });
    p
}

/// Why local bridges cannot work on this server, if they cannot.
fn bridge_support_notice(ctx: &Ctx, r: &Value) -> Option<crate::spec::NoticeView> {
    use crate::spec::NoticeView;
    if !get_bool(r, "IsBridgeSupportedOs_bool") {
        Some(NoticeView::text(
            "Local bridges are not supported on the operating system this server runs on. \
             See the VPN Server documentation for the systems that support them.",
        ))
    } else if !get_bool(r, "IsWinPcapNeeded_bool") {
        None
    } else if !ctx.local {
        // As the official manager: WinPcap goes on the server computer, by a
        // manager running there.
        Some(NoticeView::text(
            "Local bridges on this server need WinPcap, which is not installed on the server \
             computer. It can only be installed there: run this manager on the server \
             computer, connect to localhost, and open this page again.",
        ))
    } else {
        Some(NoticeView {
            text: "Local bridges on this server need WinPcap, which is not installed on this \
                   computer. Install it (this needs administrator rights), then restart the VPN \
                   Server service. Restarting disconnects every VPN session and this management \
                   session. Without the installer that comes with SoftEther, Npcap in \"WinPcap \
                   API-compatible mode\" works too."
                .into(),
            link: Some(("Download Npcap…", "https://npcap.com/#download")),
            restart: true,
            winpcap: true,
        })
    }
}

/// What the official manager tells you before it creates a local bridge.
fn bridge_warnings(ctx: &Ctx, v: &Value) -> Option<String> {
    let dev = get_str(v, "DeviceName_str");
    let tap = get_bool(v, "TapMode_bool");
    let mut parts = Vec::new();
    let lower = dev.to_lowercase();
    if !tap && ["vpn", "tap", "tun"].iter().any(|p| lower.contains(p)) {
        parts.push(format!(
            "You are bridging to \"{dev}\", which looks like a virtual network adapter. \
             A local bridge normally connects a virtual hub to a physical network adapter."
        ));
    }
    if ctx.in_vm {
        parts.push(
            "The server seems to run in a virtual machine (such as VMware or Hyper-V). \
             Many virtual machines block Promiscuous Mode (MAC address spoofing) on their \
             network adapters by default; allow it in the virtual machine's settings, or \
             the bridge will not work well."
                .into(),
        );
    }
    if !tap {
        parts.push(
            "Right after bridging to a physical network adapter, some adapters (known for \
             Intel and Broadcom) cannot talk TCP/IP to computers on the virtual network. \
             If that happens, restart the computer the server runs on."
                .into(),
        );
    }
    (!parts.is_empty()).then(|| parts.join("\n\n"))
}

pub fn ethernet_devices() -> ListPage {
    let mut p = list("Network adapters", "EnumEthernet", none(), "EthList");
    p.columns = vec![
        Column::str("Device name", "DeviceName_str", 260.),
        Column::str("Connection name", "NetworkConnectionName_utf", 300.),
    ];
    p
}

pub fn l3_switches() -> ListPage {
    let mut p = list("Layer 3 switches", "EnumL3Switch", none(), "L3SWList");
    p.live = true;
    p.columns = vec![
        Column::str("Name", "Name_str", 180.),
        Column::new("Status", 120., vec!["Active_bool", "Online_bool"], |r| {
            match (get_bool(r, "Active_bool"), get_bool(r, "Online_bool")) {
                (false, _) => "Stopped",
                (true, true) => "Running",
                (true, false) => "Starting",
            }
            .into()
        }),
        Column::num("Interfaces", "NumInterfaces_u32", 90.),
        Column::num("Routes", "NumTables_u32", 90.),
    ];
    let name = || row_param("Name_str", "Name_str");
    p.actions = vec![
        Action::Form {
            label: "Create",
            method: "AddL3Switch",
            form: form(
                "Create layer 3 switch",
                vec![Field::text("Name_str", "Name").required()],
            ),
            base: none(),
            needs_row: false,
        },
        Action::Open {
            label: "Edit",
            target: Target::L3Switch,
        },
        Action::Call {
            label: "Start",
            method: "StartL3Switch",
            params: name(),
            needs_row: true,
            confirm: None,
        },
        Action::Call {
            label: "Stop",
            method: "StopL3Switch",
            params: name(),
            needs_row: true,
            confirm: None,
        },
        Action::Delete {
            label: "Delete",
            method: "DelL3Switch",
            key: name(),
            confirm: "Delete this layer 3 switch?",
        },
    ];
    p
}

/// Interfaces of the layer 3 switch named in `ctx.hub`.
pub fn l3_interfaces() -> ListPage {
    let sw = || params(|ctx: &Ctx, _: &Value| json!({"Name_str": ctx.hub()}));
    let mut p = list("Virtual interfaces", "EnumL3If", sw(), "L3IFList");
    p.columns = vec![
        Column::str("Virtual hub", "HubName_str", 160.),
        Column::str("IP address", "IpAddress_ip", 140.),
        Column::str("Subnet mask", "SubnetMask_ip", 140.),
    ];
    p.actions = vec![
        Action::Form {
            label: "Add",
            method: "AddL3If",
            form: form(
                "Add virtual interface",
                vec![
                    Field::text("HubName_str", "Virtual hub")
                        .required()
                        .lookup(&[crate::spec::HUBS]),
                    Field::ipv4("IpAddress_ip", "IP address").required(),
                    Field::ipv4("SubnetMask_ip", "Subnet mask").required(),
                ],
            ),
            base: sw(),
            needs_row: false,
        },
        Action::Delete {
            label: "Delete",
            method: "DelL3If",
            key: params(
                |ctx, r| json!({"Name_str": ctx.hub(), "HubName_str": get(r, "HubName_str")}),
            ),
            confirm: "Delete this virtual interface?",
        },
    ];
    p
}

/// Routing table of the layer 3 switch named in `ctx.hub`.
pub fn l3_routes() -> ListPage {
    let sw = || params(|ctx: &Ctx, _: &Value| json!({"Name_str": ctx.hub()}));
    let mut p = list("Routing table", "EnumL3Table", sw(), "L3Table");
    p.columns = vec![
        Column::str("Network address", "NetworkAddress_ip", 140.),
        Column::str("Subnet mask", "SubnetMask_ip", 140.),
        Column::str("Gateway", "GatewayAddress_ip", 140.),
        Column::num("Metric", "Metric_u32", 80.),
    ];
    p.actions = vec![
        Action::Form {
            label: "Add",
            method: "AddL3Table",
            form: form(
                "Add routing table entry",
                vec![
                    Field::ipv4("NetworkAddress_ip", "Network address").required(),
                    Field::ipv4("SubnetMask_ip", "Subnet mask").required(),
                    Field::ipv4("GatewayAddress_ip", "Gateway address").required(),
                    Field::int("Metric_u32", "Metric", 1, u32::MAX as u64).required(),
                ],
            ),
            base: params(|ctx, _| json!({"Name_str": ctx.hub(), "Metric_u32": 1})),
            needs_row: false,
        },
        Action::Delete {
            label: "Delete",
            method: "DelL3Table",
            key: params(|ctx, r| {
                let mut v = r.clone();
                v["Name_str"] = json!(ctx.hub());
                v
            }),
            confirm: "Delete this route?",
        },
    ];
    p
}

pub fn etherip_ids() -> ListPage {
    let mut p = list(
        "EtherIP / L2TPv3 client settings",
        "EnumEtherIpId",
        none(),
        "Settings",
    );
    p.columns = vec![
        Column::str("ISAKMP phase 1 ID", "Id_str", 200.),
        Column::str("Virtual hub", "HubName_str", 160.),
        Column::str("User name", "UserName_str", 160.),
    ];
    p.actions = vec![
        Action::Form {
            label: "Add",
            method: "AddEtherIpId",
            form: form(
                "Add EtherIP / L2TPv3 client",
                vec![
                    Field::text("Id_str", "ISAKMP phase 1 ID").required(),
                    Field::text("HubName_str", "Virtual hub")
                        .required()
                        .lookup(&[crate::spec::HUBS]),
                    Field::text("UserName_str", "User name").required(),
                    Field::password("Password_str", "Password").required(),
                ],
            ),
            base: none(),
            needs_row: false,
        },
        // AddEtherIpId replaces an entry with the same ID, which is how the
        // official manager edits one.
        Action::Edit {
            label: "Edit",
            get: "GetEtherIpId",
            set: "AddEtherIpId",
            form: form(
                "EtherIP / L2TPv3 client",
                vec![
                    Field::text("Id_str", "ISAKMP phase 1 ID")
                        .required()
                        .create_only(),
                    Field::text("HubName_str", "Virtual hub")
                        .required()
                        .lookup(&[crate::spec::HUBS]),
                    Field::text("UserName_str", "User name").required(),
                    Field::password("Password_str", "Password").required(),
                ],
            ),
            key: row_param("Id_str", "Id_str"),
        },
        Action::Delete {
            label: "Delete",
            method: "DeleteEtherIpId",
            key: row_param("Id_str", "Id_str"),
            confirm: "Delete this EtherIP / L2TPv3 client setting?",
        },
    ];
    p
}

pub fn cluster_members() -> ListPage {
    let mut p = list(
        "Cluster members",
        "EnumFarmMember",
        none(),
        "FarmMemberList",
    );
    p.live = true;
    p.columns = vec![
        Column::yes_no("Role", "Controller_bool", "Controller", "Member", 100.),
        Column::str("Host name", "Hostname_str", 180.),
        Column::str("IP address", "Ip_ip", 130.),
        Column::date("Connected", "ConnectedTime_dt", 150.),
        Column::num("Points", "Point_u32", 70.),
        Column::num("Sessions", "NumSessions_u32", 70.),
        Column::num("TCP connections", "NumTcpConnections_u32", 110.),
        Column::num("Hubs", "NumHubs_u32", 60.),
        Column::num("Client licenses", "AssignedClientLicense_u32", 110.),
        Column::num("Bridge licenses", "AssignedBridgeLicense_u32", 110.),
    ];
    p.actions = vec![Action::Details {
        label: "Details",
        method: "GetFarmInfo",
        key: row_param("Id_u32", "Id_u32"),
        needs_row: true,
    }];
    p
}

pub fn log_files() -> ListPage {
    let mut p = list("Log files", "EnumLogFile", none(), "LogFiles");
    p.columns = vec![
        Column::str("File", "FilePath_str", 320.),
        Column::new("Size", 100., vec!["FileSize_u32"], |r| {
            crate::format::bytes(get_u64(r, "FileSize_u32"))
        }),
        Column::date("Updated", "UpdatedTime_dt", 150.),
        Column::str("Server", "ServerName_str", 160.),
    ];
    p.actions = vec![Action::SaveFile {
        label: "Download",
        method: "ReadLogFile",
        params: params(
            |_, r| json!({"ServerName_str": get(r, "ServerName_str"), "FilePath_str": get(r, "FilePath_str")}),
        ),
        needs_row: true,
        bin_key: "Buffer_bin",
        file_name: Rc::new(|r| {
            get_str(r, "FilePath_str")
                .rsplit(['/', '\\'])
                .next()
                .unwrap_or("log.txt")
                .to_string()
        }),
        chunked: true,
    }];
    p
}

/// Log files of one hub: its packet and security logs.
pub fn hub_log_files() -> ListPage {
    let mut p = log_files();
    p.keep = Some(|ctx, r| log_file_of_hub(&get_str(r, "FilePath_str"), ctx.hub()));
    p
}

/// Whether a log file path is in `hub`'s packet_log or security_log folder.
pub fn log_file_of_hub(path: &str, hub: &str) -> bool {
    let parts: Vec<&str> = path.split(['/', '\\']).collect();
    parts
        .windows(2)
        .any(|w| matches!(w[0], "packet_log" | "security_log") && w[1].eq_ignore_ascii_case(hub))
}

/// Windows servers: network adapters that pass VLAN-tagged frames to local
/// bridges once their driver is told to.
pub fn tagged_vlan() -> ListPage {
    let mut p = list("Tagged VLAN", "EnumEthVLan", none(), "Devices");
    p.keep = Some(|_, r| get_bool(r, "Support_bool"));
    p.description = Some(
        "Windows servers only: lets local bridges carry VLAN-tagged frames through the \
         network adapters listed here. Other servers answer that this is not supported.",
    );
    p.columns = vec![
        Column::str("Network adapter", "DeviceName_str", 260.),
        Column::str("Type", "DriverType_str", 110.),
        Column::str("Driver", "DriverName_str", 150.),
        Column::yes_no(
            "Tagged VLAN",
            "Enabled_bool",
            "Passed through",
            "Removed",
            130.,
        ),
        Column::str("GUID", "Guid_str", 260.),
        Column::str("Device instance ID", "DeviceInstanceId_str", 260.),
    ];
    let set = |on: bool| {
        if on {
            params(|_, r| json!({"StrValue_str": get(r, "DeviceName_str"), "IntValue_u32": 1}))
        } else {
            params(|_, r| json!({"StrValue_str": get(r, "DeviceName_str"), "IntValue_u32": 0}))
        }
    };
    p.actions = vec![
        Action::Call {
            label: "Enable",
            method: "SetEnableEthVLan",
            params: set(true),
            needs_row: true,
            confirm: Some(
                "Pass VLAN tags through this adapter? The server's operating system \
                 may need a restart, and the adapter's connections drop briefly.",
            ),
        },
        Action::Call {
            label: "Disable",
            method: "SetEnableEthVLan",
            params: set(false),
            needs_row: true,
            confirm: Some(
                "Stop passing VLAN tags through this adapter? The server's operating \
                 system may need a restart.",
            ),
        },
    ];
    p
}

const LICENSE_STATUS: &[(u32, &str)] = &[
    (0, "Valid"),
    (1, "Expired"),
    (2, "System ID mismatch"),
    (3, "Duplicate"),
    (4, "Needs another license"),
    (5, "Conflicts with another license"),
    (6, "Not used by this edition"),
    (7, "CPU type mismatch"),
];

/// License keys, on servers that use them (`b_support_license`).
pub fn licenses() -> ListPage {
    let mut p = list("Licenses", "EnumLicenseKey", none(), "LicenseKeyList");
    p.columns = vec![
        Column::num("No.", "Id_u32", 50.),
        Column::str("License key", "LicenseKey_str", 260.),
        Column::str("License", "LicenseName_str", 200.),
        Column::new("Status", 160., vec!["Status_u32"], |r| {
            let s = get_u64(r, "Status_u32") as u32;
            LICENSE_STATUS
                .iter()
                .find(|o| o.0 == s)
                .map_or(format!("Unknown ({s})"), |o| o.1.to_string())
        }),
        Column::new("Expires", 150., vec!["Expires_dt"], |r| {
            let d = get_str(r, "Expires_dt");
            if d.is_empty() || d.starts_with("1970-01-01") {
                "No expiration".into()
            } else {
                crate::format::dt(&softether_api::Dt(d))
            }
        }),
        Column::str("License ID", "LicenseId_str", 160.),
        Column::num("Product ID", "ProductId_u32", 90.),
        Column::num("System ID", "SystemId_u64", 150.),
        Column::num("Serial ID", "SerialId_u32", 90.),
    ];
    p.actions = vec![
        Action::Form {
            label: "Add license key",
            method: "AddLicenseKey",
            form: form(
                "Add a license key",
                vec![Field::text("StrValue_str", "License key").required()],
            ),
            base: none(),
            needs_row: false,
        },
        Action::Delete {
            label: "Delete",
            method: "DelLicenseKey",
            key: params(|_, r| json!({"IntValue_u32": get(r, "Id_u32")})),
            confirm: "Delete this license key from the server?",
        },
        Action::Details {
            label: "License status",
            method: "GetLicenseStatus",
            key: none(),
            needs_row: false,
        },
    ];
    p
}

pub fn capabilities() -> ListPage {
    let mut p = list("Server capabilities", "GetCaps", none(), "CapsList");
    p.columns = vec![
        Column::str("Name", "CapsName_str", 260.),
        Column::num("Value", "CapsValue_u32", 90.),
        Column::str("Description", "CapsDescrption_utf", 420.),
    ];
    p
}

pub fn cluster_settings() -> SettingsPage {
    let mut p = settings(
        "Clustering configuration",
        "GetFarmSetting",
        Some("SetFarmSetting"),
        none(),
    );
    p.description = Some(
        "Changing the server type disconnects all sessions and restarts the server's cluster function.",
    );
    p.fields = vec![
        Field::choice("ServerType_u32", "Server type", SERVER_TYPES),
        Field::uint("Weight_u32", "Performance standard ratio (default 100)"),
        Field::bool(
            "ControllerOnly_bool",
            "Controller functions only (no VPN sessions)",
        ),
        Field::section("Cluster member settings"),
        Field::ip("PublicIp_ip", "Public IP address (empty = automatic)"),
        Field::u32_list("Ports_u32", "Public port list"),
        Field::text("ControllerName_str", "Cluster controller host name or IP"),
        Field::int("ControllerPort_u32", "Cluster controller port", 0, 65535),
        Field::password("MemberPasswordPlaintext_str", "Cluster admin password")
            .help("Leave empty to keep the current password."),
    ];
    p
}

pub fn cluster_connection() -> SettingsPage {
    let mut p = settings(
        "Connection to cluster controller",
        "GetFarmConnectionStatus",
        None,
        none(),
    );
    p.live = true;
    p.fields = vec![
        Field::read_only("Ip_ip", "Controller IP address"),
        Field::read_only("Port_u32", "Controller port"),
        Field::read_only("Online_bool", "Connected"),
        Field::read_only("LastError_u32", "Last error"),
        Field::read_only("StartedTime_dt", "Started"),
        Field::read_only("FirstConnectedTime_dt", "First connected"),
        Field::read_only("CurrentConnectedTime_dt", "Connected since"),
        Field::read_only("NumTry_u32", "Connection attempts"),
        Field::read_only("NumConnected_u32", "Successful connections"),
        Field::read_only("NumFailed_u32", "Failed connections"),
    ];
    p
}

pub fn encryption() -> SettingsPage {
    let mut p = settings(
        "Encryption and network",
        "GetServerCipher",
        Some("SetServerCipher"),
        none(),
    );
    p.description = Some(
        "The cipher the server uses for VPN connections, e.g. AES128-SHA, AES256-SHA, ECDHE-RSA-AES256-GCM-SHA384, DHE-RSA-AES256-SHA.",
    );
    p.fields = vec![Field::text("String_str", "Encryption algorithm").required()];
    p.actions = vec![
        Action::Details {
            label: "View server certificate",
            method: "GetServerCert",
            key: none(),
            needs_row: false,
        },
        Action::SaveFile {
            label: "Export certificate…",
            method: "GetServerCert",
            params: none(),
            needs_row: false,
            bin_key: "Cert_bin",
            file_name: Rc::new(|_| "server.cer".into()),
            chunked: false,
        },
        Action::SaveFile {
            label: "Export private key…",
            method: "GetServerCert",
            params: none(),
            needs_row: false,
            bin_key: "Key_bin",
            file_name: Rc::new(|_| "server.key".into()),
            chunked: false,
        },
        Action::Export {
            label: "Export as PKCS#12…",
            method: "GetServerCert",
            params: none(),
            needs_row: false,
            form: Some(form(
                "Export server certificate as PKCS#12",
                vec![
                    Field::password("password", "Password").required()
                        .help("Protects the private key in the file."),
                ],
            )),
            build: |r, f| {
                let g = crate::certgen::Generated {
                    cert_der: get_bin(r, "Cert_bin"),
                    key_pkcs8_der: get_bin(r, "Key_bin"),
                };
                let der_key = crate::certgen::key_der(&g.key_pkcs8_der)?;
                let g = crate::certgen::Generated { key_pkcs8_der: der_key, ..g };
                Ok(vec![("server.p12".into(), g.pkcs12(&get_str(f, "password"), "server")?)])
            },
        },
        Action::Form {
            label: "Import certificate…",
            method: "SetServerCert",
            form: Form {
                prepare: Some(prepare_key_pair),
                ..form(
                    "Import server certificate and key",
                    vec![
                        Field::file("file", "Certificate or PKCS#12 file")
                            .required()
                            .help("X.509 in PEM or DER; a PEM file may hold the whole chain (e.g. fullchain.pem)."),
                        Field::file("key", "Private key")
                            .help("Not needed for PKCS#12, or when the key is in the certificate's PEM file."),
                        Field::password("password", "Password")
                            .help("For a PKCS#12 file or an encrypted key."),
                    ],
                )
            },
            base: none(),
            needs_row: false,
        },
        Action::Form {
            label: "Create new certificate…",
            method: "SetServerCert",
            form: Form {
                prepare: Some(|v| {
                    let g = crate::certgen::generate(&crate::certgen::request(v)?)?;
                    Ok(json!({"Cert_bin": b64_of(&g.cert_der), "Key_bin": b64_of(&g.key_pkcs8_der)}))
                }),
                defaults: Some(crate::certgen::defaults),
                ..form("Create and use a new server certificate", crate::certgen::request_fields())
            },
            base: params(|_, _| crate::certgen::defaults()),
            needs_row: false,
        },
        Action::Form {
            label: "Regenerate certificate…",
            method: "RegenerateServerCert",
            form: form(
                "Regenerate self-signed certificate",
                vec![Field::text("StrValue_str", "Common name (CN)").required()],
            ),
            base: none(),
            needs_row: false,
        },
    ];
    p
}

pub fn keep_alive() -> SettingsPage {
    let mut p = settings(
        "Keep-alive internet connection",
        "GetKeep",
        Some("SetKeep"),
        none(),
    );
    p.description = Some(
        "Sends packets to a host on the internet at an interval so idle connections through NAT or routers are not dropped.",
    );
    p.fields = vec![
        Field::bool("UseKeepConnect_bool", "Use keep-alive internet connection"),
        Field::text("KeepConnectHost_str", "Host name"),
        Field::int("KeepConnectPort_u32", "Port", 1, 65535),
        Field::choice("KeepConnectProtocol_u32", "Protocol", KEEPALIVE_PROTO),
        Field::int("KeepConnectInterval_u32", "Interval (seconds)", 5, 600),
    ];
    p
}

pub fn syslog() -> SettingsPage {
    let mut p = settings("Syslog", "GetSysLog", Some("SetSysLog"), none());
    p.fields = vec![
        Field::choice("SaveType_u32", "Send to syslog", SYSLOG),
        Field::text("Hostname_str", "Syslog server host name"),
        Field::int("Port_u32", "Port", 0, 65535),
    ];
    p
}

pub fn ipsec() -> SettingsPage {
    let mut p = settings(
        "IPsec / L2TP / EtherIP",
        "GetIPsecServices",
        Some("SetIPsecServices"),
        none(),
    );
    p.description = Some(
        "Lets iPhone, Android, Windows and macOS built-in VPN clients connect with L2TP over IPsec, and routers connect with EtherIP or L2TPv3 over IPsec.",
    );
    p.fields = vec![
        Field::bool("L2TP_IPsec_bool", "Enable L2TP over IPsec server"),
        Field::bool("L2TP_Raw_bool", "Enable raw L2TP server (no encryption)"),
        Field::bool(
            "EtherIP_IPsec_bool",
            "Enable EtherIP / L2TPv3 over IPsec server",
        ),
        Field::password("IPsec_Secret_str", "IPsec pre-shared key").help(
            "Leave empty to keep the current key. Up to 9 characters for best compatibility.",
        ),
        Field::text("L2TP_DefaultHub_str", "Default virtual hub for L2TP")
            .lookup(&[crate::spec::HUBS]),
    ];
    p
}

pub fn openvpn_sstp() -> SettingsPage {
    let mut p = settings(
        "OpenVPN / MS-SSTP",
        "GetOpenVpnSstpConfig",
        Some("SetOpenVpnSstpConfig"),
        none(),
    );
    p.fields = vec![
        Field::bool("EnableOpenVPN_bool", "Enable OpenVPN clone server"),
        Field::text("OpenVPNPortList_str", "OpenVPN UDP ports")
            .help("Separate ports with commas, e.g. 1194, 1195.")
            .optional(),
        Field::bool("EnableSSTP_bool", "Enable MS-SSTP VPN clone server"),
    ];
    p.actions = vec![Action::SaveFile {
        label: "Download OpenVPN sample config…",
        method: "MakeOpenVpnConfigFile",
        params: none(),
        needs_row: false,
        bin_key: "Buffer_bin",
        file_name: Rc::new(|_| "openvpn_config.zip".into()),
        chunked: false,
    }];
    p
}

pub fn ddns() -> SettingsPage {
    let mut p = settings("Dynamic DNS", "GetDDnsClientStatus", None, none());
    p.live = true;
    p.fields = vec![
        Field::read_only("CurrentHostName_str", "Host name"),
        Field::read_only("CurrentFqdn_str", "Full domain name"),
        Field::read_only("DnsSuffix_str", "DNS suffix"),
        Field::read_only("CurrentIPv4_str", "Global IPv4 address"),
        Field::read_only("CurrentIPv6_str", "Global IPv6 address"),
        Field::read_only("ErrStr_IPv4_utf", "IPv4 status"),
        Field::read_only("ErrStr_IPv6_utf", "IPv6 status"),
    ];
    p.actions = vec![Action::Form {
        label: "Change host name…",
        method: "ChangeDDnsClientHostname",
        form: form(
            "Change dynamic DNS host name",
            vec![Field::text("StrValue_str", "New host name").required()],
        ),
        base: none(),
        needs_row: false,
    }];
    p
}

pub fn ddns_proxy() -> SettingsPage {
    let mut p = settings(
        "Proxy for dynamic DNS and VPN Azure",
        "GetDDnsInternetSetting",
        Some("SetDDnsInternetSetting"),
        none(),
    );
    p.fields = vec![
        Field::choice("ProxyType_u32", "Connection method", PROXY),
        Field::text("ProxyHostName_str", "Proxy host name"),
        Field::int("ProxyPort_u32", "Proxy port", 0, 65535),
        Field::text("ProxyUsername_str", "Proxy user name"),
        Field::password("ProxyPassword_str", "Proxy password"),
    ];
    p
}

pub fn azure() -> SettingsPage {
    let mut p = settings(
        "VPN Azure",
        "GetAzureStatus",
        Some("SetAzureStatus"),
        none(),
    );
    p.live = true;
    p.description = Some(
        "VPN Azure is a free cloud relay so clients can reach this server even behind NAT or firewalls, using the dynamic DNS host name with the .vpnazure.net suffix.",
    );
    p.fields = vec![
        Field::bool("IsEnabled_bool", "Enable VPN Azure"),
        Field::read_only("IsConnected_bool", "Connected to VPN Azure cloud"),
    ];
    p
}

pub fn special_listeners() -> SettingsPage {
    let mut p = settings(
        "VPN over ICMP / DNS",
        "GetSpecialListener",
        Some("SetSpecialListener"),
        none(),
    );
    p.description = Some(
        "Accept VPN connections tunnelled in ICMP echo or DNS packets, for networks that block everything else.",
    );
    p.fields = vec![
        Field::bool("VpnOverIcmpListener_bool", "Enable VPN over ICMP"),
        Field::bool("VpnOverDnsListener_bool", "Enable VPN over DNS (UDP 53)"),
    ];
    p
}

pub fn vgs() -> SettingsPage {
    let mut p = settings(
        "VPN Gate service",
        "GetVgsConfig",
        Some("SetVgsConfig"),
        none(),
    );
    p.description = Some("Only builds with the VPN Gate academic experiment support this page.");
    p.fields = vec![
        Field::bool("IsEnabled_bool", "Act as a VPN Gate public relay server"),
        Field::text("Message_utf", "Message"),
        Field::text("Owner_utf", "Owner"),
        Field::text("Abuse_utf", "Abuse contact"),
        Field::bool("NoLog_bool", "Do not keep logs"),
        Field::bool("LogPermanent_bool", "Keep logs permanently"),
        Field::bool("EnableL2TP_bool", "Enable L2TP"),
    ];
    p
}

pub fn config_file() -> SettingsPage {
    let mut p = settings("Configuration file", "GetConfig", Some("SetConfig"), none());
    p.description = Some(
        "The server's vpn_server.config. Saving replaces the whole configuration and restarts the server.",
    );
    p.confirm = Some(
        "Replace the server's whole configuration with this text? The server restarts and every VPN session is disconnected.",
    );
    p.fields = vec![
        Field::read_only("FileName_str", "File"),
        Field::text_bin("FileData_bin", "Contents"),
    ];
    p.actions = vec![
        Action::SaveFile {
            label: "Save to file…",
            method: "GetConfig",
            params: none(),
            needs_row: false,
            bin_key: "FileData_bin",
            file_name: Rc::new(|_| "vpn_server.config".into()),
            chunked: false,
        },
        Action::Form {
            label: "Load from file…",
            method: "SetConfig",
            form: Form {
                confirm: Some(|_, _| {
                    Some(
                        "Replace the server's whole configuration with this file? The server restarts and every VPN session is disconnected.".into(),
                    )
                }),
                ..form(
                    "Load configuration from a file",
                    vec![
                        Field::file("FileData_bin", "Configuration file")
                            .required()
                            .help("Replaces the whole configuration and restarts the server."),
                    ],
                )
            },
            base: none(),
            needs_row: false,
        },
    ];
    p
}

fn b64_of(b: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(b)
}

/// Import form values → `SetServerCert` / key pair parameters.
pub fn prepare_key_pair(v: &Value) -> Result<Value, String> {
    let k = crate::certgen::load_key_pair(
        &get_bin(v, "file"),
        &get_bin(v, "key"),
        &get_str(v, "password"),
    )?;
    let mut out = json!({"Cert_bin": b64_of(&k.cert), "Key_bin": b64_of(&k.key)});
    if !k.chain.is_empty() {
        out["Chain_bin"] = json!(k.chain.iter().map(|c| b64_of(c)).collect::<Vec<_>>());
    }
    Ok(out)
}

/// Server-wide commands that are not tied to a page.
pub fn server_commands() -> Vec<Action> {
    vec![
        Action::Form {
            label: "Change admin password…",
            method: "SetServerPassword",
            form: form(
                "Change server administrator password",
                vec![Field::password("PlainTextPassword_str", "New password").required()],
            ),
            base: none(),
            needs_row: false,
        },
        Action::Call {
            label: "Save configuration now",
            method: "Flush",
            params: none(),
            needs_row: false,
            confirm: None,
        },
        Action::Form {
            label: "Reboot server…",
            method: "RebootServer",
            form: Form {
                confirm: Some(|_, v| {
                    Some(if get_u64(v, "IntValue_u32") == 1 {
                        "Reset the server to factory defaults? Every virtual hub, user and setting is deleted, and the server restarts."
                    } else {
                        "Restart the VPN server? Every VPN session is disconnected."
                    }.into())
                }),
                ..form(
                "Reboot VPN server",
                vec![Field::choice(
                    "IntValue_u32",
                    "Configuration",
                    &[
                        (0, "Keep the current configuration"),
                        (1, "Reset to factory defaults"),
                    ],
                )
                .help("A factory reset deletes every virtual hub, user and setting on this server.")],
            )
            },
            base: none(),
            needs_row: false,
        },
    ]
}

// ----- hub pages -----------------------------------------------------------

/// The hub's own properties, also for hub administrators (who have no hub list).
pub fn hub_properties() -> SettingsPage {
    let mut p = settings("Properties", "GetHub", Some("SetHub"), hub_only());
    p.fields = vec![
        Field::read_only("HubName_str", "Virtual hub"),
        Field::password("AdminPasswordPlainText_str", "Hub administrator password")
            .help("Leave empty to keep the current password."),
        Field::bool("Online_bool", "Online"),
        Field::uint("MaxSession_u32", "Maximum sessions (0 = unlimited)"),
        Field::bool("NoEnum_bool", "Hide this hub from anonymous enumeration"),
    ];
    p
}

pub fn hub_status() -> SettingsPage {
    let mut p = settings("Hub status", "GetHubStatus", None, hub_only());
    p.live = true;
    p.fields = vec![
        Field::read_only("HubName_str", "Virtual hub"),
        Field::read_only("Online_bool", "Online"),
        Field::read_only("NumSessions_u32", "Sessions"),
        Field::read_only("NumSessionsClient_u32", "Client sessions"),
        Field::read_only("NumSessionsBridge_u32", "Bridge sessions"),
        Field::read_only("NumAccessLists_u32", "Access lists"),
        Field::read_only("NumUsers_u32", "Users"),
        Field::read_only("NumGroups_u32", "Groups"),
        Field::read_only("NumMacTables_u32", "MAC tables"),
        Field::read_only("NumIpTables_u32", "IP tables"),
        Field::read_only("SecureNATEnabled_bool", "SecureNAT"),
        Field::read_only("NumLogin_u32", "Logins"),
        Field::read_only("LastLoginTime_dt", "Last login"),
        Field::read_only("LastCommTime_dt", "Last communication"),
        Field::read_only("CreatedTime_dt", "Created"),
        Field::read_only("Recv.UnicastBytes_u64", "Received unicast bytes"),
        Field::read_only("Recv.BroadcastBytes_u64", "Received broadcast bytes"),
        Field::read_only("Send.UnicastBytes_u64", "Sent unicast bytes"),
        Field::read_only("Send.BroadcastBytes_u64", "Sent broadcast bytes"),
    ];
    p
}

fn user_form(title: &'static str) -> Form {
    let mut f = vec![
        Field::text("Name_str", "User name")
            .required()
            .create_only(),
        Field::text("Realname_utf", "Full name"),
        Field::text("Note_utf", "Note"),
        Field::text("GroupName_str", "Group name")
            .lookup(&[crate::spec::GROUPS])
            .help("Empty for no group."),
        Field::date("ExpireTime_dt", "Expires (UTC)"),
        Field::section("Authentication"),
        Field::choice("AuthType_u32", "Authentication type", USER_AUTH),
        Field::password("Auth_Password_str", "Password (password authentication)")
            .help("Leave empty to keep the current password."),
        Field::file(
            "UserX_bin",
            "User certificate (individual certificate authentication)",
        ),
        Field::text(
            "CommonName_utf",
            "Limit common name (signed certificate authentication)",
        ),
        Field::hex(
            "Serial_bin",
            "Limit serial number (signed certificate authentication)",
        ),
        Field::text(
            "RadiusUsername_utf",
            "User name on the RADIUS server (empty = same)",
        ),
        Field::text(
            "NtUsername_utf",
            "User name on the NT domain (empty = same)",
        ),
    ];
    f.extend(policy_fields());
    Form {
        defaults: Some(default_policy),
        ..form(title, f)
    }
}

pub fn users() -> ListPage {
    let mut p = list("Users", "EnumUser", hub_only(), "UserList");
    p.columns = vec![
        Column::str("User name", "Name_str", 140.),
        Column::str("Full name", "Realname_utf", 140.),
        Column::str("Group", "GroupName_str", 110.),
        Column::str("Note", "Note_utf", 140.),
        Column::choice("Authentication", "AuthType_u32", USER_AUTH, 150.),
        Column::num("Logins", "NumLogin_u32", 60.),
        Column::date("Last login", "LastLoginTime_dt", 150.),
        Column::new(
            "Expires",
            150.,
            vec!["IsExpiresFilled_bool", "Expires_dt"],
            |r| {
                if get_bool(r, "IsExpiresFilled_bool") {
                    crate::format::dt(&softether_api::Dt(get_str(r, "Expires_dt")))
                } else {
                    "Never".into()
                }
            },
        ),
        Column::yes_no("Access", "DenyAccess_bool", "Denied", "Allowed", 70.),
        traffic("Ex."),
    ];
    p.actions = vec![
        Action::Form {
            label: "Create",
            method: "CreateUser",
            form: {
                let mut f = user_form("Create user");
                replace_field(
                    &mut f,
                    Field::password("Auth_Password_str", "Password (password authentication)"),
                );
                f
            },
            base: params(|ctx, _| {
                ctx.hub_params(json!({"AuthType_u32": 1, "policy:Access_bool": true}))
            }),
            needs_row: false,
        },
        Action::Edit {
            label: "Edit",
            get: "GetUser",
            set: "SetUser",
            form: user_form("User properties"),
            key: key_param("Name_str", "Name_str"),
        },
        Action::Details {
            label: "Info",
            method: "GetUser",
            key: key_param("Name_str", "Name_str"),
            needs_row: true,
        },
        Action::Delete {
            label: "Delete",
            method: "DeleteUser",
            key: key_param("Name_str", "Name_str"),
            confirm: "Delete this user?",
        },
    ];
    p
}

fn group_form(title: &'static str) -> Form {
    let mut f = vec![
        Field::text("Name_str", "Group name")
            .required()
            .create_only(),
        Field::text("Realname_utf", "Full name"),
        Field::text("Note_utf", "Note"),
    ];
    f.extend(policy_fields());
    Form {
        defaults: Some(default_policy),
        ..form(title, f)
    }
}

pub fn groups() -> ListPage {
    let mut p = list("Groups", "EnumGroup", hub_only(), "GroupList");
    p.columns = vec![
        Column::str("Group name", "Name_str", 160.),
        Column::str("Full name", "Realname_utf", 160.),
        Column::str("Note", "Note_utf", 200.),
        Column::num("Users", "NumUsers_u32", 70.),
        Column::yes_no("Access", "DenyAccess_bool", "Denied", "Allowed", 80.),
    ];
    p.actions = vec![
        Action::Form {
            label: "Create",
            method: "CreateGroup",
            form: group_form("Create group"),
            base: params(|ctx, _| ctx.hub_params(json!({"policy:Access_bool": true}))),
            needs_row: false,
        },
        Action::Edit {
            label: "Edit",
            get: "GetGroup",
            set: "SetGroup",
            form: group_form("Group properties"),
            key: key_param("Name_str", "Name_str"),
        },
        Action::Delete {
            label: "Delete",
            method: "DeleteGroup",
            key: key_param("Name_str", "Name_str"),
            confirm: "Delete this group? Its users stay, without a group.",
        },
    ];
    p.actions.push(Action::Related {
        label: "Members",
        method: "EnumUser",
        params: hub_only(),
        rows: "UserList",
        columns: || users().columns,
        keep: |group, user| get_str(user, "GroupName_str") == get_str(group, "Name_str"),
        title: |g| format!("Members of {}", get_str(g, "Name_str")),
    });
    p
}

pub fn sessions() -> ListPage {
    let mut p = list("Sessions", "EnumSession", hub_only(), "SessionList");
    p.live = true;
    p.columns = vec![
        Column::str("Session name", "Name_str", 190.),
        Column::new(
            "Location",
            110.,
            vec!["RemoteSession_bool", "RemoteHostname_str"],
            |r| {
                if get_bool(r, "RemoteSession_bool") {
                    get_str(r, "RemoteHostname_str")
                } else {
                    "Local".into()
                }
            },
        ),
        Column::str("User", "Username_str", 110.),
        Column::new("Source", 180., vec!["Hostname_str", "ClientIP_ip"], |r| {
            let h = get_str(r, "Hostname_str");
            let ip = get_str(r, "ClientIP_ip");
            if h.is_empty() || h == ip {
                ip
            } else {
                format!("{h} ({ip})")
            }
        }),
        Column::new(
            "TCP",
            70.,
            vec!["CurrentNumTcp_u32", "MaxNumTcp_u32"],
            |r| {
                format!(
                    "{} / {}",
                    get_u64(r, "CurrentNumTcp_u32"),
                    get_u64(r, "MaxNumTcp_u32")
                )
            },
        ),
        Column::bytes("Transfer", "PacketSize_u64", 100.),
        Column::num("Packets", "PacketNum_u64", 90.),
        Column::new(
            "Kind",
            120.,
            vec![
                "LinkMode_bool",
                "SecureNATMode_bool",
                "BridgeMode_bool",
                "Layer3Mode_bool",
                "Client_MonitorMode_bool",
            ],
            |r| session_kind(r).into(),
        ),
        Column::date("Connected", "CreatedTime_dt", 150.),
    ];
    p.actions = vec![
        Action::Details {
            label: "Details",
            method: "GetSessionStatus",
            key: key_param("Name_str", "Name_str"),
            needs_row: true,
        },
        Action::Delete {
            label: "Disconnect",
            method: "DeleteSession",
            key: key_param("Name_str", "Name_str"),
            confirm: "Disconnect this session?",
        },
    ];
    p.actions.extend(session_related());
    p
}

pub fn session_kind(r: &Value) -> &'static str {
    if get_bool(r, "LinkMode_bool") {
        "Cascade"
    } else if get_bool(r, "SecureNATMode_bool") {
        "SecureNAT"
    } else if get_bool(r, "BridgeMode_bool") {
        "Local bridge"
    } else if get_bool(r, "Layer3Mode_bool") {
        "Layer 3 switch"
    } else if get_bool(r, "Client_MonitorMode_bool") {
        "Monitoring"
    } else {
        "Client"
    }
}

fn same_session(session: &Value, item: &Value) -> bool {
    get_str(item, "SessionName_str") == get_str(session, "Name_str")
}

fn session_related() -> Vec<Action> {
    vec![
        Action::Related {
            label: "MAC addresses",
            method: "EnumMacTable",
            params: hub_only(),
            rows: "MacTable",
            columns: || mac_table().columns,
            keep: same_session,
            title: |r| format!("MAC addresses of {}", get_str(r, "Name_str")),
        },
        Action::Related {
            label: "IP addresses",
            method: "EnumIpTable",
            params: hub_only(),
            rows: "IpTable",
            columns: || ip_table().columns,
            keep: same_session,
            title: |r| format!("IP addresses of {}", get_str(r, "Name_str")),
        },
    ]
}

pub fn mac_table() -> ListPage {
    let mut p = list("MAC address table", "EnumMacTable", hub_only(), "MacTable");
    p.live = true;
    p.columns = vec![
        Column::str("Session", "SessionName_str", 190.),
        mac_column("MAC address", "MacAddress_bin"),
        Column::num("VLAN", "VlanId_u32", 60.),
        Column::date("Created", "CreatedTime_dt", 150.),
        Column::date("Updated", "UpdatedTime_dt", 150.),
        Column::new(
            "Location",
            120.,
            vec!["RemoteItem_bool", "RemoteHostname_str"],
            |r| {
                if get_bool(r, "RemoteItem_bool") {
                    get_str(r, "RemoteHostname_str")
                } else {
                    "Local".into()
                }
            },
        ),
    ];
    p.actions = vec![Action::Delete {
        label: "Delete",
        method: "DeleteMacTable",
        key: key_param("Key_u32", "Key_u32"),
        confirm: "Delete this MAC address table entry?",
    }];
    p
}

pub fn ip_table() -> ListPage {
    let mut p = list("IP address table", "EnumIpTable", hub_only(), "IpTable");
    p.live = true;
    p.columns = vec![
        Column::str("Session", "SessionName_str", 190.),
        Column::new(
            "IP address",
            170.,
            vec!["IpAddress_ip", "DhcpAllocated_bool"],
            |r| {
                let ip = get_str(r, "IpAddress_ip");
                if get_bool(r, "DhcpAllocated_bool") {
                    format!("{ip} (DHCP)")
                } else {
                    ip
                }
            },
        ),
        Column::date("Created", "CreatedTime_dt", 150.),
        Column::date("Updated", "UpdatedTime_dt", 150.),
        Column::new(
            "Location",
            120.,
            vec!["RemoteItem_bool", "RemoteHostname_str"],
            |r| {
                if get_bool(r, "RemoteItem_bool") {
                    get_str(r, "RemoteHostname_str")
                } else {
                    "Local".into()
                }
            },
        ),
    ];
    p.actions = vec![Action::Delete {
        label: "Delete",
        method: "DeleteIpTable",
        key: key_param("Key_u32", "Key_u32"),
        confirm: "Delete this IP address table entry?",
    }];
    p
}

fn access_form(title: &'static str) -> Form {
    form(
        title,
        vec![
            Field::text("Note_utf", "Note"),
            Field::bool("Active_bool", "Enabled"),
            Field::choice("Discard_bool", "Action", PASS_DISCARD),
            Field::uint("Priority_u32", "Priority (lower runs first)"),
            Field::choice("Protocol_u32", "Protocol", IP_PROTOCOLS),
            Field::bool("IsIPv6_bool", "IPv6 rule"),
            Field::section("Source"),
            Field::ipv4("SrcIpAddress_ip", "IPv4 address"),
            Field::ipv4("SrcSubnetMask_ip", "IPv4 subnet mask (0.0.0.0 = any)"),
            Field::ipv6_bin("SrcIpAddress6_bin", "IPv6 address"),
            Field::ipv6_bin("SrcSubnetMask6_bin", "IPv6 subnet mask"),
            Field::int("SrcPortStart_u32", "Port from (0 = any)", 0, 65535),
            Field::int("SrcPortEnd_u32", "Port to", 0, 65535),
            Field::text("SrcUsername_str", "User or group name")
                .lookup(&[crate::spec::USERS, crate::spec::GROUPS]),
            Field::bool("CheckSrcMac_bool", "Match MAC address"),
            Field::mac("SrcMacAddress_bin", "MAC address"),
            Field::mac("SrcMacMask_bin", "MAC mask"),
            Field::section("Destination"),
            Field::ipv4("DestIpAddress_ip", "IPv4 address"),
            Field::ipv4("DestSubnetMask_ip", "IPv4 subnet mask (0.0.0.0 = any)"),
            Field::ipv6_bin("DestIpAddress6_bin", "IPv6 address"),
            Field::ipv6_bin("DestSubnetMask6_bin", "IPv6 subnet mask"),
            Field::int("DestPortStart_u32", "Port from (0 = any)", 0, 65535),
            Field::int("DestPortEnd_u32", "Port to", 0, 65535),
            Field::text("DestUsername_str", "User or group name")
                .lookup(&[crate::spec::USERS, crate::spec::GROUPS]),
            Field::bool("CheckDstMac_bool", "Match MAC address"),
            Field::mac("DstMacAddress_bin", "MAC address"),
            Field::mac("DstMacMask_bin", "MAC mask"),
            Field::section("Advanced"),
            Field::bool("CheckTcpState_bool", "Match TCP connection state"),
            Field::bool("Established_bool", "Established connections only"),
            Field::int("Delay_u32", "Delay (ms, simulation)", 0, 10000),
            Field::int("Jitter_u32", "Jitter (%, simulation)", 0, 100),
            Field::int("Loss_u32", "Packet loss (%, simulation)", 0, 100),
            Field::text("RedirectUrl_str", "HTTP redirect URL"),
        ],
    )
}

pub fn access_list() -> ArrayPage {
    ArrayPage {
        title: "Access list",
        get: "EnumAccess",
        set: "SetAccessList",
        params: hub_only(),
        array: "AccessList",
        columns: vec![
            Column::num("Priority", "Priority_u32", 70.),
            Column::yes_no("Action", "Discard_bool", "Discard", "Pass", 70.),
            Column::yes_no("State", "Active_bool", "Enabled", "Disabled", 80.),
            Column::str("Note", "Note_utf", 160.),
            Column::new(
                "Rule",
                420.,
                vec![
                    "Protocol_u32",
                    "IsIPv6_bool",
                    "SrcIpAddress_ip",
                    "DestIpAddress_ip",
                ],
                access_summary,
            ),
        ],
        item_form: access_form("Access list rule"),
        new_item: json!({
            "Active_bool": true, "Priority_u32": 1000,
            "SrcIpAddress_ip": "0.0.0.0", "SrcSubnetMask_ip": "0.0.0.0",
            "DestIpAddress_ip": "0.0.0.0", "DestSubnetMask_ip": "0.0.0.0",
            "SrcPortEnd_u32": 0, "DestPortEnd_u32": 0
        }),
        can_add_delete: true,
        priority_key: Some("Priority_u32"),
        description: Some(
            "Rules are checked in priority order; the first match decides. Changes take effect when you press Save.",
        ),
        add_now: Some(("AddAccess", "AccessListSingle")),
        delete_now: Some(("DeleteAccess", "Id_u32")),
    }
}

/// One-line description of an access list rule.
pub fn access_summary(r: &Value) -> String {
    let proto = choice_label(IP_PROTOCOLS, get_u64(r, "Protocol_u32") as u32);
    let side = |ip: &str, mask: &str, ip6: &str, mask6: &str, ps: &str, pe: &str, user: &str| {
        let mut parts = vec![];
        if get_bool(r, "IsIPv6_bool") {
            let a = ipv6_text(&get_bin(r, ip6));
            if !a.is_empty() {
                parts.push(format!("{a}/{}", ipv6_text(&get_bin(r, mask6))));
            }
        } else {
            let m = get_str(r, mask);
            if !m.is_empty() && m != "0.0.0.0" {
                parts.push(format!("{}/{m}", get_str(r, ip)));
            }
        }
        let (s, e) = (get_u64(r, ps), get_u64(r, pe));
        if s != 0 {
            parts.push(if e > s {
                format!("port {s}-{e}")
            } else {
                format!("port {s}")
            });
        }
        let u = get_str(r, user);
        if !u.is_empty() {
            parts.push(format!("user {u}"));
        }
        if parts.is_empty() {
            "any".to_string()
        } else {
            parts.join(" ")
        }
    };
    format!(
        "{proto}: {} → {}",
        side(
            "SrcIpAddress_ip",
            "SrcSubnetMask_ip",
            "SrcIpAddress6_bin",
            "SrcSubnetMask6_bin",
            "SrcPortStart_u32",
            "SrcPortEnd_u32",
            "SrcUsername_str"
        ),
        side(
            "DestIpAddress_ip",
            "DestSubnetMask_ip",
            "DestIpAddress6_bin",
            "DestSubnetMask6_bin",
            "DestPortStart_u32",
            "DestPortEnd_u32",
            "DestUsername_str"
        ),
    )
}

pub fn securenat() -> SettingsPage {
    let p = params(|ctx: &Ctx, _: &Value| json!({"RpcHubName_str": ctx.hub()}));
    let mut s = settings(
        "SecureNAT",
        "GetSecureNATOption",
        Some("SetSecureNATOption"),
        p,
    );
    s.description = Some(
        "SecureNAT gives the hub a virtual NAT router and DHCP server, so clients get addresses and internet access without a bridge.",
    );
    s.fields = vec![
        Field::section("Virtual host"),
        Field::mac("MacAddress_bin", "MAC address"),
        Field::ipv4("Ip_ip", "IP address").required(),
        Field::ipv4("Mask_ip", "Subnet mask").required(),
        Field::section("Virtual NAT"),
        Field::bool("UseNat_bool", "Use virtual NAT"),
        Field::int("Mtu_u32", "MTU", 64, 1500),
        Field::int("NatTcpTimeout_u32", "TCP session timeout (seconds)", 1, u32::MAX as u64),
        Field::int("NatUdpTimeout_u32", "UDP session timeout (seconds)", 1, u32::MAX as u64),
        Field::bool("SaveLog_bool", "Save NAT and DHCP logs"),
        Field::section("Virtual DHCP server"),
        Field::bool("UseDhcp_bool", "Use virtual DHCP server"),
        Field::ipv4("DhcpLeaseIPStart_ip", "Lease range start"),
        Field::ipv4("DhcpLeaseIPEnd_ip", "Lease range end"),
        Field::ipv4("DhcpSubnetMask_ip", "Subnet mask"),
        Field::uint("DhcpExpireTimeSpan_u32", "Lease time (seconds)"),
        Field::ipv4("DhcpGatewayAddress_ip", "Default gateway"),
        Field::ipv4("DhcpDnsServerAddress_ip", "DNS server 1"),
        Field::ipv4("DhcpDnsServerAddress2_ip", "DNS server 2"),
        Field::text("DhcpDomainName_str", "Domain name"),
        Field::bool("ApplyDhcpPushRoutes_bool", "Push static routes"),
        Field::text("DhcpPushRoutes_str", "Static routes")
            .help("network/mask/gateway, separated by commas, e.g. 192.168.5.0/255.255.255.0/192.168.4.254"),
    ];
    s.actions = vec![
        Action::Call {
            label: "Enable SecureNAT",
            method: "EnableSecureNAT",
            params: hub_only(),
            needs_row: false,
            confirm: Some(
                "Enable SecureNAT? If this hub is bridged to a real network that already has a DHCP server, addresses may conflict.",
            ),
        },
        Action::Call {
            label: "Disable SecureNAT",
            method: "DisableSecureNAT",
            params: hub_only(),
            needs_row: false,
            confirm: None,
        },
        Action::Details {
            label: "SecureNAT status",
            method: "GetSecureNATStatus",
            key: hub_only(),
            needs_row: false,
        },
    ];
    s
}

/// Rejects a DHCP range whose start is after its end.
pub fn validate_securenat(obj: &Value) -> Option<&'static str> {
    let ip = |k: &str| {
        get_str(obj, k)
            .parse::<std::net::Ipv4Addr>()
            .ok()
            .map(u32::from)
    };
    match (ip("DhcpLeaseIPStart_ip"), ip("DhcpLeaseIPEnd_ip")) {
        (Some(s), Some(e)) if s > e => Some("The DHCP lease range must start before it ends."),
        _ => None,
    }
}

pub fn nat_table() -> ListPage {
    let mut p = list("Virtual NAT table", "EnumNAT", hub_only(), "NatTable");
    p.live = true;
    p.columns = vec![
        Column::choice("Protocol", "Protocol_u32", NAT_PROTOCOLS, 70.),
        Column::new(
            "Source",
            190.,
            vec!["SrcIp_ip", "SrcHost_str", "SrcPort_u32"],
            |r| {
                format!(
                    "{}:{}",
                    host_or_ip(r, "SrcHost_str", "SrcIp_ip"),
                    get_u64(r, "SrcPort_u32")
                )
            },
        ),
        Column::new(
            "Destination",
            190.,
            vec!["DestIp_ip", "DestHost_str", "DestPort_u32"],
            |r| {
                format!(
                    "{}:{}",
                    host_or_ip(r, "DestHost_str", "DestIp_ip"),
                    get_u64(r, "DestPort_u32")
                )
            },
        ),
        Column::date("Created", "CreatedTime_dt", 150.),
        Column::date("Last communication", "LastCommTime_dt", 150.),
        Column::bytes("Sent", "SendSize_u64", 90.),
        Column::bytes("Received", "RecvSize_u64", 90.),
        Column::choice("TCP state", "TcpStatus_u32", NAT_TCP_STATE, 120.),
    ];
    p
}

fn host_or_ip(r: &Value, host: &str, ip: &str) -> String {
    let h = get_str(r, host);
    if h.is_empty() { get_str(r, ip) } else { h }
}

pub fn dhcp_table() -> ListPage {
    let mut p = list("Virtual DHCP leases", "EnumDHCP", hub_only(), "DhcpTable");
    p.live = true;
    p.columns = vec![
        Column::str("IP address", "IpAddress_ip", 130.),
        mac_column("MAC address", "MacAddress_bin"),
        Column::str("Host name", "Hostname_str", 160.),
        Column::date("Leased", "LeasedTime_dt", 150.),
        Column::date("Expires", "ExpireTime_dt", 150.),
    ];
    p
}

fn link_form(title: &'static str) -> Form {
    let mut f = vec![
        Field::text("AccountName_utf", "Setting name")
            .required()
            .create_only(),
        Field::text("Hostname_str", "Destination server host name").required(),
        Field::int("Port_u32", "Port", 1, 65535).required(),
        Field::text("HubName_str", "Destination virtual hub").required(),
        Field::section("Authentication"),
        Field::choice("AuthType_u32", "Authentication type", CLIENT_AUTH),
        Field::text("Username_str", "User name"),
        Field::password("PlainPassword_str", "Password")
            .help("Leave empty to keep the current password."),
        Field::file(
            "ClientX_bin",
            "Client certificate (certificate authentication)",
        ),
        Field::file(
            "ClientK_bin",
            "Client private key (certificate authentication)",
        ),
        Field::file("ClientP12", "…or both from a PKCS#12 file")
            .help("A .p12 or .pfx file; replaces the certificate and key above."),
        Field::password("ClientP12Password", "PKCS#12 password"),
        Field::section("Server certificate"),
        Field::bool("CheckServerCert_bool", "Verify the server certificate"),
        Field::file("ServerCert_bin", "Trusted server certificate"),
        Field::section("Proxy"),
        Field::choice("ProxyType_u32", "Connection method", PROXY),
        Field::text("ProxyName_str", "Proxy host name"),
        Field::int("ProxyPort_u32", "Proxy port", 0, 65535),
        Field::text("ProxyUsername_str", "Proxy user name"),
        Field::password("ProxyPassword_str", "Proxy password"),
        Field::section("Advanced"),
        Field::int("MaxConnection_u32", "Number of TCP connections", 1, 32),
        Field::uint(
            "AdditionalConnectionInterval_u32",
            "Interval between connections (seconds)",
        ),
        Field::uint(
            "ConnectionDisconnectSpan_u32",
            "Connection lifetime (seconds, 0 = unlimited)",
        ),
        Field::bool("HalfConnection_bool", "Half-duplex mode"),
        Field::bool("UseEncrypt_bool", "Encrypt VPN session (SSL)"),
        Field::bool("UseCompress_bool", "Compress data"),
        Field::bool("DisableQoS_bool", "Disable VoIP / QoS function"),
        Field::bool("NoTls1_bool", "Do not use TLS 1.0"),
        Field::bool("NoUdpAcceleration_bool", "Do not use UDP acceleration"),
    ];
    f.extend(cascade_policy_fields());
    let mut f = form(title, f);
    f.prepare = Some(prepare_link_cert);
    f
}

fn cascade_new_form() -> Form {
    let mut f = link_form("New cascade connection");
    replace_field(&mut f, Field::password("PlainPassword_str", "Password"));
    f
}

/// Splits a cascade's PKCS#12 file, if one was chosen, into its client
/// certificate and key.
fn prepare_link_cert(v: &Value) -> Result<Value, String> {
    let mut out = v.clone();
    let p12 = get_bin(v, "ClientP12");
    let password = get_str(v, "ClientP12Password");
    if let Some(m) = out.as_object_mut() {
        m.remove("ClientP12");
        m.remove("ClientP12Password");
    }
    if !p12.is_empty() {
        let k = crate::certgen::load_key_pair(&p12, &[], &password)?;
        out["ClientX_bin"] = json!(b64_of(&k.cert));
        out["ClientK_bin"] = json!(b64_of(&k.key));
    }
    Ok(out)
}

pub fn cascades() -> ListPage {
    let link_key = || {
        params(
            |ctx: &Ctx, r: &Value| json!({"HubName_str": ctx.hub(), "AccountName_utf": get(r, "AccountName_utf")}),
        )
    };
    let link_key_ex = || {
        params(
            |ctx: &Ctx, r: &Value| json!({"HubName_Ex_str": ctx.hub(), "AccountName_utf": get(r, "AccountName_utf")}),
        )
    };
    let mut p = list("Cascade connections", "EnumLink", hub_only(), "LinkList");
    p.live = true;
    p.columns = vec![
        Column::str("Setting name", "AccountName_utf", 160.),
        Column::new(
            "Status",
            160.,
            vec!["Online_bool", "Connected_bool", "LastError_u32"],
            |r| {
                cascade_status(
                    get_bool(r, "Online_bool"),
                    get_bool(r, "Connected_bool"),
                    get_u64(r, "LastError_u32"),
                )
            },
        ),
        Column::str("Destination server", "Hostname_str", 180.),
        Column::str("Destination hub", "TargetHubName_str", 130.),
        Column::date("Connected", "ConnectedTime_dt", 150.),
    ];
    p.actions = vec![
        Action::Form {
            label: "New",
            method: "CreateLink",
            form: cascade_new_form(),
            base: params(|ctx, _| {
                json!({
                    "HubName_Ex_str": ctx.hub(), "Port_u32": 443, "AuthType_u32": 2,
                    "MaxConnection_u32": 1, "UseEncrypt_bool": true,
                    "AdditionalConnectionInterval_u32": 1
                })
            }),
            needs_row: false,
        },
        Action::Edit {
            label: "Edit",
            get: "GetLink",
            set: "SetLink",
            form: link_form("Cascade connection"),
            key: link_key_ex(),
        },
        Action::Call {
            label: "Online",
            method: "SetLinkOnline",
            params: link_key(),
            needs_row: true,
            confirm: None,
        },
        Action::Call {
            label: "Offline",
            method: "SetLinkOffline",
            params: link_key(),
            needs_row: true,
            confirm: None,
        },
        Action::Details {
            label: "Status",
            method: "GetLinkStatus",
            key: link_key_ex(),
            needs_row: true,
        },
        Action::Form {
            label: "Rename",
            method: "RenameLink",
            form: form(
                "Rename cascade connection",
                vec![Field::text("NewAccountName_utf", "New name").required()],
            ),
            base: params(
                |ctx, r| json!({"HubName_str": ctx.hub(), "OldAccountName_utf": get(r, "AccountName_utf"), "NewAccountName_utf": get(r, "AccountName_utf")}),
            ),
            needs_row: true,
        },
        Action::Delete {
            label: "Delete",
            method: "DeleteLink",
            key: link_key(),
            confirm: "Delete this cascade connection?",
        },
    ];
    p
}

pub fn cascade_status(online: bool, connected: bool, last_error: u64) -> String {
    match (online, connected, last_error) {
        (false, _, _) => "Offline".into(),
        (true, true, _) => "Online (connected)".into(),
        (true, false, 0) => "Online (connecting)".into(),
        (true, false, e) => format!("Error {e}"),
    }
}

pub fn hub_log() -> SettingsPage {
    let mut p = settings("Log settings", "GetHubLog", Some("SetHubLog"), hub_only());
    p.fields = vec![
        Field::bool("SaveSecurityLog_bool", "Save security log"),
        Field::choice(
            "SecurityLogSwitchType_u32",
            "Security log file switch",
            LOG_SWITCH,
        ),
        Field::bool("SavePacketLog_bool", "Save packet log"),
        Field::choice(
            "PacketLogSwitchType_u32",
            "Packet log file switch",
            LOG_SWITCH,
        ),
        Field::section("Packets to log"),
        Field::choice("PacketLogConfig_u32[0]", "TCP connection log", PACKET_LOG),
        Field::choice("PacketLogConfig_u32[1]", "TCP packet log", PACKET_LOG),
        Field::choice("PacketLogConfig_u32[2]", "DHCP packet log", PACKET_LOG),
        Field::choice("PacketLogConfig_u32[3]", "UDP packet log", PACKET_LOG),
        Field::choice("PacketLogConfig_u32[4]", "ICMP packet log", PACKET_LOG),
        Field::choice("PacketLogConfig_u32[5]", "IP packet log", PACKET_LOG),
        Field::choice("PacketLogConfig_u32[6]", "ARP packet log", PACKET_LOG),
        Field::choice("PacketLogConfig_u32[7]", "Ethernet packet log", PACKET_LOG),
    ];
    p
}

pub fn radius() -> SettingsPage {
    let mut p = settings(
        "RADIUS server",
        "GetHubRadius",
        Some("SetHubRadius"),
        hub_only(),
    );
    p.description = Some("Used to authenticate users whose authentication type is RADIUS.");
    p.fields = vec![
        Field::text("RadiusServerName_str", "RADIUS server host name or IP")
            .help("Several servers can be separated by commas or semicolons."),
        Field::int("RadiusPort_u32", "Port", 0, 65535),
        Field::password("RadiusSecret_str", "Shared secret")
            .help("Leave empty to keep the current secret."),
        Field::int("RadiusRetryInterval_u32", "Retry interval (ms)", 0, 10000)
            .help("0 uses the default (500 ms)."),
    ];
    p
}

pub fn trusted_cas() -> ListPage {
    let mut p = list("Trusted CA certificates", "EnumCa", hub_only(), "CAList");
    p.columns = vec![
        Column::str("Issued to", "SubjectName_utf", 220.),
        Column::str("Issued by", "IssuerName_utf", 220.),
        Column::date("Expires", "Expires_dt", 150.),
    ];
    p.actions = vec![
        Action::Form {
            label: "Add",
            method: "AddCa",
            form: form(
                "Add trusted CA certificate",
                vec![Field::file("Cert_bin", "Certificate (X.509)").required()],
            ),
            base: hub_only(),
            needs_row: false,
        },
        Action::Details {
            label: "View",
            method: "GetCa",
            key: key_param("Key_u32", "Key_u32"),
            needs_row: true,
        },
        Action::SaveFile {
            label: "Export…",
            method: "GetCa",
            params: key_param("Key_u32", "Key_u32"),
            needs_row: true,
            bin_key: "Cert_bin",
            file_name: Rc::new(|_| "ca.cer".into()),
            chunked: false,
        },
        Action::Delete {
            label: "Delete",
            method: "DeleteCa",
            key: key_param("Key_u32", "Key_u32"),
            confirm: "Remove this certificate from the trusted list?",
        },
    ];
    p
}

fn crl_form(title: &'static str) -> Form {
    form(
        title,
        vec![
            Field::text("CommonName_utf", "Common name (CN)"),
            Field::text("Organization_utf", "Organization (O)"),
            Field::text("Unit_utf", "Organization unit (OU)"),
            Field::text("Country_utf", "Country (C)"),
            Field::text("State_utf", "State (ST)"),
            Field::text("Local_utf", "Locality (L)"),
            Field::hex("Serial_bin", "Serial number"),
            Field::hex("DigestMD5_bin", "MD5 digest"),
            Field::hex("DigestSHA1_bin", "SHA-1 digest"),
        ],
    )
}

pub fn crl() -> ListPage {
    let mut p = list("Revoked certificates", "EnumCrl", hub_only(), "CRLList");
    p.columns = vec![Column::str("Revoked certificate", "CrlInfo_utf", 520.)];
    p.actions = vec![
        Action::Form {
            label: "Add",
            method: "AddCrl",
            form: crl_form("Add revoked certificate"),
            base: hub_only(),
            needs_row: false,
        },
        Action::Edit {
            label: "Edit",
            get: "GetCrl",
            set: "SetCrl",
            form: crl_form("Revoked certificate"),
            key: key_param("Key_u32", "Key_u32"),
        },
        Action::Delete {
            label: "Delete",
            method: "DelCrl",
            key: key_param("Key_u32", "Key_u32"),
            confirm: "Delete this entry from the revocation list?",
        },
    ];
    p
}

pub fn ip_access_control() -> ArrayPage {
    ArrayPage {
        title: "Source IP access control",
        get: "GetAcList",
        set: "SetAcList",
        params: hub_only(),
        array: "ACList",
        columns: vec![
            Column::num("Priority", "Priority_u32", 70.),
            Column::yes_no("Action", "Deny_bool", "Deny", "Allow", 70.),
            Column::new(
                "Source",
                300.,
                vec!["IpAddress_ip", "SubnetMask_ip", "Masked_bool"],
                |r| {
                    if get_bool(r, "Masked_bool") {
                        format!(
                            "{}/{}",
                            get_str(r, "IpAddress_ip"),
                            get_str(r, "SubnetMask_ip")
                        )
                    } else {
                        get_str(r, "IpAddress_ip")
                    }
                },
            ),
        ],
        item_form: form(
            "Source IP rule",
            vec![
                Field::uint("Priority_u32", "Priority"),
                Field::choice("Deny_bool", "Action", &[(0, "Allow"), (1, "Deny")]),
                Field::ip("IpAddress_ip", "IP address").required(),
                Field::bool("Masked_bool", "Network (use subnet mask)"),
                Field::ip("SubnetMask_ip", "Subnet mask"),
            ],
        ),
        new_item: json!({"Priority_u32": 1000, "IpAddress_ip": "", "SubnetMask_ip": "255.255.255.255"}),
        can_add_delete: true,
        priority_key: Some("Priority_u32"),
        description: Some(
            "Allow or deny client connections by source IP address. Changes take effect when you press Save.",
        ),
        add_now: None,
        delete_now: None,
    }
}

fn option_page(
    title: &'static str,
    get: &'static str,
    set: &'static str,
    description: &'static str,
) -> ArrayPage {
    ArrayPage {
        title,
        get,
        set,
        params: hub_only(),
        array: "AdminOptionList",
        columns: vec![
            Column::str("Option", "Name_str", 260.),
            Column::num("Value", "Value_u32", 90.),
            Column::str("Description", "Descrption_utf", 420.),
        ],
        item_form: form(
            "Option",
            vec![
                Field::read_only("Name_str", "Option"),
                Field::read_only("Descrption_utf", "Description"),
                Field::uint("Value_u32", "Value"),
            ],
        ),
        new_item: json!({}),
        can_add_delete: false,
        priority_key: None,
        description: Some(description),
        add_now: None,
        delete_now: None,
    }
}

pub fn hub_admin_options() -> ArrayPage {
    option_page(
        "Hub administration options",
        "GetHubAdminOptions",
        "SetHubAdminOptions",
        "Limits on what the hub administrator may do. Changes take effect when you press Save.",
    )
}

pub fn hub_ext_options() -> ArrayPage {
    option_page(
        "Hub extended options",
        "GetHubExtOptions",
        "SetHubExtOptions",
        "Advanced behaviour of this virtual hub. Changes take effect when you press Save.",
    )
}

pub fn default_admin_options() -> ListPage {
    let mut p = list(
        "Default administration options",
        "GetDefaultHubAdminOptions",
        hub_only(),
        "AdminOptionList",
    );
    p.columns = vec![
        Column::str("Option", "Name_str", 260.),
        Column::num("Default", "Value_u32", 90.),
        Column::str("Description", "Descrption_utf", 420.),
    ];
    p
}

pub fn hub_message() -> SettingsPage {
    let mut p = settings(
        "Message to clients",
        "GetHubMsg",
        Some("SetHubMsg"),
        hub_only(),
    );
    p.description = Some("Shown to VPN Client users when they connect to this hub.");
    p.fields = vec![Field::text_bin("Msg_bin", "Message")];
    p
}

/// Capability names (from `GetCaps`) that enable a page, as the official
/// manager uses them. `vpnsmgr_vgs` is set when `GetVgsConfig` works.
pub type HasCap<'a> = &'a dyn Fn(&str) -> bool;

/// All pages of the server view, in navigation order, for this server.
pub fn server_pages(
    kind: crate::session::ServerKind,
    hub_admin: bool,
    has: HasCap,
) -> Vec<(&'static str, Page)> {
    use crate::session::ServerKind::*;
    let ccd = crate::session::can_create_delete_hubs(kind, hub_admin);
    let mut v: Vec<(&'static str, Page)> = vec![];
    if kind != Bridge && !hub_admin {
        v.push(("Hubs", Page::List(hubs(ccd, kind == ClusterController))));
    }
    if hub_admin {
        return v;
    }
    let mut add = |cap: Option<&str>, name: &'static str, page: Page| {
        if cap.is_none_or(has) {
            v.push((name, page));
        }
    };
    add(None, "Listeners", Page::List(listeners()));
    add(None, "Connections", Page::List(connections()));
    add(None, "Encryption", Page::Settings(encryption()));
    add(None, "Keep-alive", Page::Settings(keep_alive()));
    add(Some("b_support_syslog"), "Syslog", Page::Settings(syslog()));
    add(
        Some("b_local_bridge"),
        "Local bridges",
        Page::List(local_bridges()),
    );
    add(
        Some("b_local_bridge"),
        "Network adapters",
        Page::List(ethernet_devices()),
    );
    add(
        Some("b_support_license"),
        "Licenses",
        Page::List(licenses()),
    );
    add(
        Some("b_support_eth_vlan"),
        "Tagged VLAN",
        Page::List(tagged_vlan()),
    );
    if kind != Bridge {
        add(
            Some("b_support_layer3"),
            "Layer 3 switches",
            Page::List(l3_switches()),
        );
        add(
            Some("b_support_cluster"),
            "Clustering",
            Page::Settings(cluster_settings()),
        );
    }
    if kind == ClusterController {
        add(None, "Cluster members", Page::List(cluster_members()));
    }
    if kind == ClusterMember {
        add(
            None,
            "Controller connection",
            Page::Settings(cluster_connection()),
        );
    }
    if kind != Bridge {
        add(
            Some("b_support_ipsec"),
            "IPsec / L2TP",
            Page::Settings(ipsec()),
        );
        add(
            Some("b_support_ipsec"),
            "EtherIP / L2TPv3",
            Page::List(etherip_ids()),
        );
        add(
            Some("b_support_openvpn"),
            "OpenVPN / SSTP",
            Page::Settings(openvpn_sstp()),
        );
        add(
            Some("b_support_special_listener"),
            "VPN over ICMP / DNS",
            Page::Settings(special_listeners()),
        );
    }
    add(
        Some("b_support_ddns"),
        "Dynamic DNS",
        Page::Settings(ddns()),
    );
    // As the official manager, whose proxy button is in the DDNS dialog.
    if has("b_support_ddns") {
        add(
            Some("b_support_ddns_proxy"),
            "DDNS proxy",
            Page::Settings(ddns_proxy()),
        );
    }
    if kind != Bridge {
        add(
            Some("b_support_azure"),
            "VPN Azure",
            Page::Settings(azure()),
        );
    }
    add(
        Some("b_support_read_log"),
        "Log files",
        Page::List(log_files()),
    );
    add(
        Some("b_support_config_rw"),
        "Configuration file",
        Page::Settings(config_file()),
    );
    add(None, "Capabilities", Page::List(capabilities()));
    add(Some("vpnsmgr_vgs"), "VPN Gate", Page::Settings(vgs()));
    v
}

/// All pages of a hub, in navigation order.
pub fn hub_pages(kind: crate::session::ServerKind, has: HasCap) -> Vec<(&'static str, Page)> {
    use crate::session::{Page as P, page_visible};
    let show = |p: P| page_visible(kind, false, p);
    let mut v: Vec<(&'static str, Page)> = vec![];
    let mut add = |ok: bool, cap: Option<&str>, name: &'static str, page: Page| {
        if ok && cap.is_none_or(has) {
            v.push((name, page));
        }
    };
    add(true, None, "Status", Page::Settings(hub_status()));
    add(true, None, "Properties", Page::Settings(hub_properties()));
    add(show(P::Users), None, "Users", Page::List(users()));
    add(show(P::Groups), None, "Groups", Page::List(groups()));
    add(
        show(P::AccessList),
        None,
        "Access list",
        Page::Array(access_list()),
    );
    add(true, None, "Sessions", Page::List(sessions()));
    add(true, None, "MAC table", Page::List(mac_table()));
    add(true, None, "IP table", Page::List(ip_table()));
    add(
        true,
        Some("b_support_securenat"),
        "SecureNAT",
        Page::Settings(securenat()),
    );
    add(
        true,
        Some("b_support_securenat"),
        "NAT table",
        Page::List(nat_table()),
    );
    add(
        true,
        Some("b_support_securenat"),
        "DHCP leases",
        Page::List(dhcp_table()),
    );
    add(
        true,
        Some("b_support_cascade"),
        "Cascades",
        Page::List(cascades()),
    );
    add(true, None, "Log settings", Page::Settings(hub_log()));
    add(true, None, "Log files", Page::List(hub_log_files()));
    add(
        show(P::Users),
        Some("b_support_radius"),
        "RADIUS",
        Page::Settings(radius()),
    );
    add(
        show(P::Users),
        None,
        "Trusted CAs",
        Page::List(trusted_cas()),
    );
    add(
        show(P::Users),
        Some("b_support_crl"),
        "Revoked certificates",
        Page::List(crl()),
    );
    add(
        true,
        Some("b_support_ac"),
        "IP access control",
        Page::Array(ip_access_control()),
    );
    add(
        true,
        Some("b_support_hub_admin_option"),
        "Admin options",
        Page::Array(hub_admin_options()),
    );
    add(
        true,
        Some("b_support_hub_ext_options"),
        "Extended options",
        Page::Array(hub_ext_options()),
    );
    add(
        true,
        Some("b_support_hub_admin_option"),
        "Default options",
        Page::List(default_admin_options()),
    );
    add(
        true,
        Some("b_support_msg"),
        "Message",
        Page::Settings(hub_message()),
    );
    v
}

/// Pages of a layer 3 switch.
pub fn l3_switch_pages() -> Vec<(&'static str, Page)> {
    vec![
        ("Interfaces", Page::List(l3_interfaces())),
        ("Routing table", Page::List(l3_routes())),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::ServerKind;
    use softether_api::schema::{MethodSchema, TypeSchema};
    use std::collections::BTreeSet;

    fn strip(key: &str) -> &str {
        key.split('[').next().unwrap()
    }

    fn type_of(name: &str) -> &'static TypeSchema {
        TypeSchema::find(name).unwrap_or_else(|| panic!("no type {name}"))
    }

    fn method(name: &str) -> &'static MethodSchema {
        MethodSchema::find(name).unwrap_or_else(|| panic!("no RPC method {name}"))
    }

    fn param_type(m: &str) -> &'static TypeSchema {
        let ms = method(m);
        type_of(ms.param.unwrap_or(ms.result))
    }

    fn check_keys(what: &str, t: &TypeSchema, keys: impl IntoIterator<Item = String>) {
        for k in keys {
            if k.is_empty() {
                continue;
            }
            assert!(
                t.field(strip(&k)).is_some(),
                "{what}: {} has no field {k}",
                t.name
            );
        }
    }

    /// The item type of the array field `array` in `t`.
    fn item_type(t: &TypeSchema, array: &str) -> &'static TypeSchema {
        let f = t
            .field(array)
            .unwrap_or_else(|| panic!("{} has no field {array}", t.name));
        let inner =
            f.ty.strip_prefix("Vec<")
                .and_then(|s| s.strip_suffix('>'))
                .expect("array field");
        type_of(inner)
    }

    /// A row with every field of `t` set to a default.
    fn sample(t: &TypeSchema) -> Value {
        let mut m = serde_json::Map::new();
        for f in t.fields {
            m.insert(f.json.into(), json!(0));
        }
        Value::Object(m)
    }

    fn ctx() -> Ctx {
        Ctx {
            hub: Some("HUB".into()),
            ..Default::default()
        }
    }

    fn keys_of(v: &Value) -> Vec<String> {
        v.as_object()
            .map(|o| o.keys().cloned().collect())
            .unwrap_or_default()
    }

    /// The form's API keys. A form with `prepare` may also have its own
    /// keys, without a type suffix, which `prepare` turns into API keys.
    fn api_keys(form: &Form) -> Vec<String> {
        form.fields
            .iter()
            .map(|f| f.key.to_string())
            .filter(|k| {
                form.prepare.is_none()
                    || [
                        "_u32", "_u64", "_str", "_utf", "_bool", "_ip", "_dt", "_bin",
                    ]
                    .iter()
                    .any(|s| k.ends_with(s))
            })
            .collect()
    }

    fn check_action(page: &str, a: &Action, row: &Value, used: &mut BTreeSet<&'static str>) {
        used.extend(a.methods());
        let what = format!("{page} / {}", a.label());
        match a {
            Action::Form {
                method: m,
                form,
                base,
                ..
            } => {
                check_keys(&what, param_type(m), api_keys(form));
                if form.prepare.is_none() {
                    check_keys(&what, param_type(m), keys_of(&base(&ctx(), row)));
                }
            }
            Action::Export {
                method: m, params, ..
            } => {
                check_keys(&what, param_type(m), keys_of(&params(&ctx(), row)));
            }
            Action::Edit {
                get,
                set,
                form,
                key,
                ..
            } => {
                check_keys(&what, param_type(get), keys_of(&key(&ctx(), row)));
                check_keys(&what, type_of(method(get).result), api_keys(form));
                assert_eq!(
                    method(get).result,
                    param_type(set).name,
                    "{what}: get/set types differ"
                );
            }
            Action::Delete { method: m, key, .. } | Action::Details { method: m, key, .. } => {
                check_keys(&what, param_type(m), keys_of(&key(&ctx(), row)));
            }
            Action::Call {
                method: m, params, ..
            } => {
                check_keys(&what, param_type(m), keys_of(&params(&ctx(), row)));
            }
            Action::SaveFile {
                method: m,
                params,
                bin_key,
                ..
            } => {
                check_keys(&what, param_type(m), keys_of(&params(&ctx(), row)));
                let f = type_of(method(m).result).field(bin_key).expect("bin field");
                assert_eq!(f.ty, "Bin", "{what}");
            }
            Action::Open { .. } => {}
            Action::Related {
                method: m,
                params,
                rows,
                columns,
                keep,
                title,
                ..
            } => {
                check_keys(&what, param_type(m), keys_of(&params(&ctx(), row)));
                let ms = method(m);
                let item = item_type(type_of(ms.result), rows);
                for c in columns() {
                    check_keys(&what, item, c.keys.iter().map(|k| k.to_string()));
                }
                let _ = keep(row, &sample(item));
                let _ = title(row);
            }
        }
    }

    fn check_page(name: &str, page: &Page, used: &mut BTreeSet<&'static str>) {
        match page {
            Page::List(p) => {
                used.insert(p.method);
                let ms = method(p.method);
                check_keys(
                    name,
                    param_type(p.method),
                    keys_of(&(p.params)(&ctx(), &Value::Null)),
                );
                let item = item_type(type_of(ms.result), p.rows);
                for c in &p.columns {
                    check_keys(name, item, c.keys.iter().map(|k| k.to_string()));
                }
                let row = sample(item);
                for c in &p.columns {
                    let _ = (c.cell)(&row);
                }
                for a in &p.actions {
                    check_action(name, a, &row, used);
                }
            }
            Page::Settings(p) => {
                used.insert(p.get);
                let result = type_of(method(p.get).result);
                check_keys(
                    name,
                    param_type(p.get),
                    keys_of(&(p.params)(&ctx(), &Value::Null)),
                );
                check_keys(name, result, p.fields.iter().map(|f| f.key.to_string()));
                if let Some(set) = p.set {
                    used.insert(set);
                    assert_eq!(
                        result.name,
                        param_type(set).name,
                        "{name}: get/set types differ"
                    );
                }
                for a in &p.actions {
                    check_action(name, a, &Value::Null, used);
                }
            }
            Page::Array(p) => {
                used.insert(p.get);
                used.insert(p.set);
                let t = type_of(method(p.get).result);
                assert_eq!(t.name, param_type(p.set).name, "{name}");
                check_keys(
                    name,
                    param_type(p.get),
                    keys_of(&(p.params)(&ctx(), &Value::Null)),
                );
                let item = item_type(t, p.array);
                for c in &p.columns {
                    check_keys(name, item, c.keys.iter().map(|k| k.to_string()));
                }
                check_keys(
                    name,
                    item,
                    p.item_form.fields.iter().map(|f| f.key.to_string()),
                );
                check_keys(name, item, keys_of(&p.new_item));
                if let Some(k) = p.priority_key {
                    check_keys(name, item, [k.to_string()]);
                }
                if let Some((m, arr)) = p.add_now {
                    used.insert(m);
                    let pt = param_type(m);
                    check_keys(name, pt, ["HubName_str".to_string()]);
                    assert_eq!(item_type(pt, arr).name, item.name, "{name}: {m} item type");
                }
                if let Some((m, id)) = p.delete_now {
                    used.insert(m);
                    check_keys(
                        name,
                        param_type(m),
                        ["HubName_str".to_string(), id.to_string()],
                    );
                    check_keys(name, item, [id.to_string()]);
                }
            }
        }
    }

    fn all_pages() -> Vec<(&'static str, Page)> {
        let mut v = vec![];
        for kind in [
            ServerKind::Standalone,
            ServerKind::ClusterController,
            ServerKind::ClusterMember,
            ServerKind::Bridge,
        ] {
            v.extend(server_pages(kind, false, &|_| true));
            v.extend(hub_pages(kind, &|_| true));
        }
        v.extend(l3_switch_pages());
        v
    }

    #[test]
    fn every_page_matches_the_api_schema() {
        let mut used = BTreeSet::new();
        for (name, page) in all_pages() {
            check_page(name, &page, &mut used);
        }
        for a in server_commands() {
            check_action("server commands", &a, &Value::Null, &mut used);
        }
    }

    /// Full parity: every RPC the server offers is reachable from some screen,
    /// except the two debug calls. `GetServerInfo`, `GetServerStatus` and
    /// `GetAdminMsg` are shown on the dashboard.
    #[test]
    fn cascade_certificate_from_pkcs12() {
        let g = crate::certgen::generate(&crate::certgen::Request {
            common_name: "client".into(),
            days: 30,
            bits: 2048,
            ..Default::default()
        })
        .unwrap();
        let p12 = g.pkcs12("pw", "client").unwrap();
        for f in [&link_form("x"), &cascade_new_form()] {
            let prepare = f.prepare.expect("cascade forms read PKCS#12");
            let v = json!({"AccountName_utf": "c", "ClientP12": b64_of(&p12), "ClientP12Password": "pw"});
            let out = prepare(&v).unwrap();
            assert_eq!(out["ClientX_bin"], json!(b64_of(&g.cert_der)));
            assert!(!get_bin(&out, "ClientK_bin").is_empty());
            assert!(out.get("ClientP12").is_none() && out.get("ClientP12Password").is_none());
            assert_eq!(out["AccountName_utf"], json!("c"));
            // No file: the request goes as it is, without the extra keys.
            let plain = json!({"AccountName_utf": "c", "ClientX_bin": "AAAA", "ClientP12": ""});
            assert_eq!(
                prepare(&plain).unwrap(),
                json!({"AccountName_utf": "c", "ClientX_bin": "AAAA"})
            );
            let wrong = json!({"ClientP12": b64_of(&p12), "ClientP12Password": "no"});
            assert!(prepare(&wrong).is_err());
        }
    }

    #[test]
    fn tagged_vlan_lists_supported_adapters_and_switches_them() {
        let p = tagged_vlan();
        let keep = p.keep.unwrap();
        assert!(keep(&ctx(), &json!({"Support_bool": true})));
        assert!(!keep(&ctx(), &json!({"Support_bool": false})));
        let row = json!({"DeviceName_str": "Intel(R) PRO/1000"});
        let calls: Vec<Value> = p
            .actions
            .iter()
            .map(|a| match a {
                Action::Call { params, .. } => params(&ctx(), &row),
                _ => panic!(),
            })
            .collect();
        assert_eq!(
            calls,
            [
                json!({"StrValue_str": "Intel(R) PRO/1000", "IntValue_u32": 1}),
                json!({"StrValue_str": "Intel(R) PRO/1000", "IntValue_u32": 0})
            ]
        );
        let has = |c: &str| c == "b_support_eth_vlan";
        let names: Vec<_> = server_pages(ServerKind::Standalone, false, &has)
            .into_iter()
            .map(|p| p.0)
            .collect();
        assert!(names.contains(&"Tagged VLAN"));
        let none = |_: &str| false;
        assert!(
            !server_pages(ServerKind::Standalone, false, &none)
                .iter()
                .any(|p| p.0 == "Tagged VLAN")
        );
    }

    #[test]
    fn local_bridge_creation_warns_like_the_official_manager() {
        let p = local_bridges();
        let Action::Form { form, .. } = &p.actions[0] else {
            panic!()
        };
        let ask = form.confirm.expect("creating a bridge explains first");
        let plain = Ctx::default();
        let vm = Ctx {
            in_vm: true,
            ..Default::default()
        };
        let nic = json!({"DeviceName_str": "eth0", "TapMode_bool": false});
        let q = ask(&plain, &nic).unwrap();
        assert!(q.contains("Intel") && !q.contains("virtual machine"), "{q}");
        let q = ask(&vm, &nic).unwrap();
        assert!(
            q.contains("virtual machine") && q.contains("Promiscuous"),
            "{q}"
        );
        for dev in ["tap_soft", "vpn_x", "tun0"] {
            let q = ask(
                &plain,
                &json!({"DeviceName_str": dev, "TapMode_bool": false}),
            )
            .unwrap();
            assert!(
                q.contains(dev) && q.contains("virtual network adapter"),
                "{q}"
            );
        }
        let new_tap = json!({"DeviceName_str": "soft", "TapMode_bool": true});
        assert!(ask(&plain, &new_tap).is_none());
        assert!(ask(&vm, &new_tap).unwrap().contains("virtual machine"));

        let lookup = |k: &str| form.fields.iter().find(|f| f.key == k).unwrap().lookup;
        assert_eq!(lookup("HubNameLB_str"), &[crate::spec::HUBS][..]);
        assert_eq!(lookup("DeviceName_str"), &[crate::spec::ADAPTERS][..]);
    }

    #[test]
    fn bridge_page_says_when_bridging_cannot_work() {
        let n = local_bridges().notice.expect("bridge page checks support");
        assert_eq!(n.method, "GetBridgeSupport");
        let remote = Ctx::default();
        let local = Ctx {
            local: true,
            ..Default::default()
        };
        let ok = json!({"IsBridgeSupportedOs_bool": true, "IsWinPcapNeeded_bool": false});
        assert!((n.text)(&remote, &ok).is_none());
        let unsupported = json!({"IsBridgeSupportedOs_bool": false});
        let u = (n.text)(&remote, &unsupported).unwrap();
        assert!(u.text.contains("operating system"));
        assert!(u.link.is_none() && !u.restart);
        let pcap = json!({"IsBridgeSupportedOs_bool": true, "IsWinPcapNeeded_bool": true});
        // Remote: as the official manager, it can only be installed on the
        // server computer itself.
        let r = (n.text)(&remote, &pcap).unwrap();
        assert!(r.text.contains("WinPcap") && r.text.contains("server computer"));
        assert!(r.link.is_none() && !r.restart);
        // Local: offer the installer and the service restart.
        let l = (n.text)(&local, &pcap).unwrap();
        assert!(l.link.is_some() && l.restart && l.winpcap);
        assert!(!r.winpcap);
    }

    #[test]
    fn licenses_follow_the_server() {
        let has = |c: &str| c == "b_support_license";
        let pages = server_pages(ServerKind::Standalone, false, &has);
        assert!(pages.iter().any(|p| p.0 == "Licenses"));
        let none = |_: &str| false;
        assert!(
            !server_pages(ServerKind::Standalone, false, &none)
                .iter()
                .any(|p| p.0 == "Licenses")
        );
        let p = licenses();
        let status = &p.columns[3];
        assert_eq!((status.cell)(&json!({"Status_u32": 1})), "Expired");
        assert_eq!(
            (p.columns[4].cell)(&json!({"Expires_dt": "1970-01-01T09:00:00.000Z"})),
            "No expiration"
        );
        let Action::Delete { key, .. } = &p.actions[1] else {
            panic!()
        };
        assert_eq!(
            key(&ctx(), &json!({"Id_u32": 7})),
            json!({"IntValue_u32": 7})
        );
    }

    #[test]
    fn name_fields_offer_a_pick_list() {
        let user = user_form("x");
        let g = user
            .fields
            .iter()
            .find(|f| f.key == "GroupName_str")
            .unwrap();
        assert_eq!(g.lookup, &[crate::spec::GROUPS][..]);
        let rule = access_form("x");
        for key in ["SrcUsername_str", "DestUsername_str"] {
            let f = rule.fields.iter().find(|f| f.key == key).unwrap();
            assert_eq!(
                f.lookup,
                &[crate::spec::USERS, crate::spec::GROUPS][..],
                "{key}"
            );
        }
    }

    #[test]
    fn create_forms_ask_for_a_password() {
        for (a, key) in [
            (&users().actions[0], "Auth_Password_str"),
            (&cascades().actions[0], "PlainPassword_str"),
        ] {
            let Action::Form { form: f, .. } = a else {
                panic!()
            };
            let field = f.fields.iter().find(|x| x.key == key).expect(key);
            assert_eq!(field.kind, FieldKind::Password, "{key}");
        }
    }

    #[test]
    fn destructive_saves_ask_first() {
        let reboot = server_commands()
            .into_iter()
            .find(|a| a.label() == "Reboot server…")
            .unwrap();
        let Action::Form { form: f, .. } = reboot else {
            panic!()
        };
        let ask = f.confirm.expect("reboot asks");
        assert!(
            ask(&Ctx::default(), &json!({"IntValue_u32": 1}))
                .unwrap()
                .contains("factory")
        );
        assert!(ask(&Ctx::default(), &json!({"IntValue_u32": 0})).is_some());
        let cfg = config_file();
        assert!(cfg.confirm.is_some());
        let load = cfg
            .actions
            .iter()
            .find(|a| a.label() == "Load from file…")
            .unwrap();
        let Action::Form { form: f, .. } = load else {
            panic!()
        };
        assert!(
            f.confirm
                .is_some_and(|c| c(&Ctx::default(), &json!({})).is_some())
        );
    }

    #[test]
    fn hub_log_files_are_that_hubs_logs() {
        assert!(log_file_of_hub("packet_log/VPN/pkt_20261212.log", "vpn"));
        assert!(log_file_of_hub(
            "security_log\\VPN\\sec_20261212.log",
            "VPN"
        ));
        assert!(!log_file_of_hub("packet_log/VPN2/pkt_20261212.log", "VPN"));
        assert!(!log_file_of_hub("server_log/vpn_20261212.log", "VPN"));
    }

    #[test]
    fn related_rows_belong_to_the_selection() {
        let Action::Related { keep, rows, .. } = &session_related()[0] else {
            panic!()
        };
        let r = json!({ *rows: [
            {"SessionName_str": "SID-A", "VlanId_u32": 1},
            {"SessionName_str": "SID-B", "VlanId_u32": 2},
        ]});
        let got = crate::spec::related_rows(&r, rows, &json!({"Name_str": "SID-B"}), *keep);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0]["VlanId_u32"], 2);
    }

    #[test]
    fn every_rpc_is_covered() {
        let mut used: BTreeSet<&'static str> = BTreeSet::new();
        for (name, page) in all_pages() {
            check_page(name, &page, &mut used);
        }
        for a in server_commands() {
            check_action("server commands", &a, &Value::Null, &mut used);
        }
        used.extend(["GetServerInfo", "GetServerStatus", "GetAdminMsg"]);
        used.extend(crate::checks::METHODS);
        let missing: Vec<&str> = softether_api::supplement::all_methods()
            .map(|m| m.name)
            // The official manager never calls Crash either.
            .filter(|m| !used.contains(m) && *m != "Crash")
            .collect();
        assert!(missing.is_empty(), "RPCs without a screen: {missing:?}");
    }

    #[test]
    fn bridge_has_no_hub_list_and_hub_admin_has_no_server_pages() {
        let names = |v: Vec<(&'static str, Page)>| v.into_iter().map(|p| p.0).collect::<Vec<_>>();
        let all = &|_: &str| true;
        assert!(!names(server_pages(ServerKind::Bridge, false, all)).contains(&"Hubs"));
        assert!(names(server_pages(ServerKind::Standalone, true, all)).is_empty());
        assert!(!names(hub_pages(ServerKind::ClusterMember, all)).contains(&"Users"));
        assert!(names(hub_pages(ServerKind::Standalone, all)).contains(&"Users"));
    }

    #[test]
    fn pages_follow_capabilities() {
        let names = |v: Vec<(&'static str, Page)>| v.into_iter().map(|p| p.0).collect::<Vec<_>>();
        let none = &|_: &str| false;
        let s = names(server_pages(ServerKind::Standalone, false, none));
        assert_eq!(
            s,
            [
                "Hubs",
                "Listeners",
                "Connections",
                "Encryption",
                "Keep-alive",
                "Capabilities"
            ]
        );
        let h = names(hub_pages(ServerKind::Standalone, none));
        assert!(!h.contains(&"SecureNAT") && !h.contains(&"Cascades") && h.contains(&"Users"));
        let vgs = &|c: &str| c == "vpnsmgr_vgs";
        assert!(names(server_pages(ServerKind::Standalone, false, vgs)).contains(&"VPN Gate"));
        // The official manager's proxy button is inside the DDNS dialog: a
        // server without a DDNS client (b_support_ddns off) refuses both.
        let proxy_only = &|c: &str| c == "b_support_ddns_proxy";
        assert!(
            !names(server_pages(ServerKind::Standalone, false, proxy_only)).contains(&"DDNS proxy")
        );
        let both = &|c: &str| c.starts_with("b_support_ddns");
        assert!(names(server_pages(ServerKind::Standalone, false, both)).contains(&"DDNS proxy"));
    }

    #[test]
    fn listener_and_cascade_status_text() {
        assert_eq!(listener_status(true, false), "Listening");
        assert_eq!(listener_status(true, true), "Error");
        assert_eq!(listener_status(false, true), "Stopped");
        assert_eq!(cascade_status(false, false, 0), "Offline");
        assert_eq!(cascade_status(true, true, 0), "Online (connected)");
        assert_eq!(cascade_status(true, false, 0), "Online (connecting)");
        assert_eq!(cascade_status(true, false, 3), "Error 3");
    }

    #[test]
    fn access_summary_text() {
        let r = json!({"Protocol_u32": 6, "SrcIpAddress_ip": "10.0.0.0", "SrcSubnetMask_ip": "255.0.0.0",
            "DestIpAddress_ip": "0.0.0.0", "DestSubnetMask_ip": "0.0.0.0", "DestPortStart_u32": 80, "DestPortEnd_u32": 80});
        assert_eq!(access_summary(&r), "TCP: 10.0.0.0/255.0.0.0 → port 80");
    }

    #[test]
    fn securenat_range_validation() {
        assert!(
            validate_securenat(
                &json!({"DhcpLeaseIPStart_ip":"192.168.30.200","DhcpLeaseIPEnd_ip":"192.168.30.10"})
            )
            .is_some()
        );
        assert!(
            validate_securenat(
                &json!({"DhcpLeaseIPStart_ip":"192.168.30.10","DhcpLeaseIPEnd_ip":"192.168.30.200"})
            )
            .is_none()
        );
    }

    #[test]
    fn user_edit_starts_from_the_default_policy() {
        let Action::Edit { form, .. } = &users().actions[1] else {
            panic!()
        };
        let v = form.with_defaults(json!({"Name_str": "a", "policy:MaxConnection_u32": 5}));
        assert_eq!(v["policy:Access_bool"], true);
        assert_eq!(v["policy:TimeOut_u32"], 20);
        assert_eq!(v["policy:MaxConnection_u32"], 5, "server values win");
    }

    #[test]
    fn session_kind_text() {
        assert_eq!(session_kind(&json!({"LinkMode_bool": true})), "Cascade");
        assert_eq!(session_kind(&json!({})), "Client");
    }
}
