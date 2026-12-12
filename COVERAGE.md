# Coverage of the official VPN Server Manager

What the official Windows manager (`vpnsmgr.exe`, `src/Cedar/SM.c`) offers, and
where it lives in this app. Two tests keep this honest:

- `pages::tests::every_rpc_is_covered` fails if any of the server's 133
  JSON-RPC methods is unreachable from a screen. Only the two debug calls,
  `Test` and `Crash`, are left out.
- `tests/live_pages.rs` runs against a real `vpnserver`. It loads every
  screen, checks that each field and column is in the server's answer, saves
  each settings page and list unchanged, and runs every details, download and
  export action. `tests/live_setup.rs` covers Easy setup, generated
  certificates, and certificate import and export.

## Connecting

| Official | Here |
|---|---|
| Connection settings list (add, edit, delete, connect) | Sidebar: **New…**, **Edit…**, **Delete**, double-click to connect |
| Server or virtual hub administrator login | Server dialog: *Log in as a virtual hub administrator* |
| Save password | *Remember the password in the system keychain* (OS keychain, not a file) |
| Direct, HTTP proxy, SOCKS proxy | Server dialog → *Proxy*: direct, HTTP, SOCKS4, SOCKS5, with optional login |
| Server certificate warning | Fingerprint shown on first connect and pinned; a changed certificate is reported |

## Server

| Official | Here |
|---|---|
| Server status, server information | **Dashboard** (auto-refreshing) |
| Easy setup (remote access, site-to-site center or edge, VPN Bridge) | **Dashboard → Easy setup…** |
| Change administrator password | **Dashboard → Change admin password…** |
| Reboot server / reset configuration | **Dashboard → Reboot server…** (with the factory-reset choice) |
| Virtual hub list: create, properties, delete, online/offline, status, manage | **Hubs** |
| Listener list: create, delete, start, stop | **Listeners** |
| TCP connections: list, details, disconnect | **Connections** |
| Encryption: cipher, certificate view, export, import, regenerate | **Encryption**: also export as PKCS#12, import of a PKCS#12 file or full chain, and creation of a new certificate with a full subject |
| Keep-alive | **Keep-alive** |
| Syslog | **Syslog** |
| Local bridges (incl. TAP mode) | **Local bridges**, **Network adapters** |
| Layer 3 switches, interfaces, routing table, start/stop | **Layer 3 switches** → open a switch |
| Clustering configuration and members | **Clustering** (controller pages appear on cluster controllers) |
| IPsec / L2TP / EtherIP / L2TPv3 | **IPsec / L2TP**, **EtherIP / L2TPv3** |
| OpenVPN / MS-SSTP, sample configuration download | **OpenVPN / SSTP** |
| VPN over ICMP / DNS | **VPN over ICMP / DNS** |
| Dynamic DNS, DDNS proxy | **Dynamic DNS**, **DDNS proxy** |
| VPN Azure | **VPN Azure** |
| VPN Gate (on builds that have it) | **VPN Gate** (shown only when the server answers `GetVgsConfig`) |
| Log files list and download | **Log files** (any size, read in blocks) |
| Configuration file view, save, load and edit | **Configuration file** (save to and load from a file) |
| Server capabilities | **Capabilities** |
| Create new certificate tool | Sidebar → **Create certificate…** (self-signed or CA-signed; PEM pair or PKCS#12) |

## Virtual hub

| Official | Here |
|---|---|
| Hub status | **Status** |
| Hub properties (online, password, max sessions, no-enum, type) | **Properties** |
| Users: create, edit, delete, info; password, certificate, signed certificate, RADIUS and NT authentication; expiry; policies | **Users** |
| Groups: create, edit, delete, policies, member list | **Groups** (**Members** shows the group's users) |
| Access list: add, edit, delete, clone, priority, IPv4/IPv6, delay/jitter/loss, redirect | **Access list** (Duplicate, Move up/down, Save; Add now / Delete now apply at once) |
| Sessions: list, status, MAC/IP tables of a session, disconnect | **Sessions** (**MAC addresses**, **IP addresses**) |
| MAC and IP address tables | **MAC table**, **IP table** |
| SecureNAT: enable, disable, configuration, status, NAT table, DHCP leases | **SecureNAT**, **NAT table**, **DHCP leases** |
| Cascade connections: create, edit, delete, rename, online/offline, status | **Cascades** |
| Log settings | **Log settings** |
| Hub log files | **Log files** (also for hub administrators) |
| RADIUS server | **RADIUS** |
| Trusted CA certificates | **Trusted CAs** |
| Certificate revocation list | **Revoked certificates** |
| Source IP access control | **IP access control** |
| Administration options, extended options | **Admin options**, **Extended options**, **Default options** |
| Hub message | **Message** |

## Left out on purpose

- **Windows-only parts.** Out: Windows service control, starting `vpncmd`,
  the local VPN client, smart cards (PKCS#11), the UI language switch, the
  update check, the VLAN and VM bridge helpers.
- **Smaller conveniences.** Picking users or groups from a list inside the
  access-rule and user forms is not offered; you type the names and the
  server checks them. A cascade's client certificate is loaded as a
  certificate file plus a key file, not from PKCS#12.
- **Weak keys.** The certificate tool offers RSA 2048, 3072 and 4096 bits.
  The official tool also offers 1024 and 1536.
