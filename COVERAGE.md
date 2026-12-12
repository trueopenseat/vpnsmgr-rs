# Coverage of the official VPN Server Manager

What the official Windows manager (`vpnsmgr.exe`, `src/Cedar/SM.c`) offers, and
where it lives in this app. Two tests keep this honest:

- `pages::tests::every_rpc_is_covered` fails if any of the server's 133
  documented JSON-RPC methods, or the 7 undocumented ones the official manager
  uses (Tagged VLAN, licenses, `Debug`), is not used by the app. Only `Crash`
  is left out.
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
| Local bridges (incl. TAP mode), with the official warnings (VPN adapter as bridge target, promiscuous mode in a virtual machine, Intel/Broadcom tagged VLAN note) and the "bridging is not supported on this OS" notice | **Local bridges** (hub and adapter from pick lists), **Network adapters** |
| Tagged VLAN support on network adapters (Windows servers) | **Tagged VLAN**: list adapters, enable or disable VLAN pass-through |
| License keys and license status (builds that have licenses) | **Licenses**: add, delete, status (shown only when the server reports `b_support_license`) |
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
| Create new certificate tool | Sidebar → **Create certificate…** (self-signed or CA-signed; RSA 1024–4096 bits; PEM pair, PKCS#12, or written to a smart card) |
| Smart Card Manager and smart card selection | Sidebar → **Smart card manager…**: any PKCS#11 module (the official Windows driver list is recognised, plus OpenSC, SoftHSM and others); list, write certificate, write private key, export certificate, delete, change PIN |
| "Set up IPsec?" question once after connecting (flag kept on the server with the `Debug` call) | Same question, same server-side flag; **Set up IPsec** opens **IPsec / L2TP** |
| Install WinPcap when bridging needs it: refused when managing a remote server; on the server computer, run the installer, then restart the VPN Server service and check it with `Test` | **Local bridges** notice: remote servers get the official explanation; on localhost, **Install WinPcap…** runs the same installer the official manager runs, taken from the `hamcore.se2` of the SoftEther installation on this computer, then offers **Restart the VPN Server service…**, which waits until the restarted server answers. Without an installed `hamcore.se2`, **Download Npcap…** links to the maintained WinPcap-compatible driver instead |
| Icons and pictures throughout (server list, navigation, list rows, dialog banners) | The same artwork, with the official rules for row icons (online/offline hubs, denied users, cascade errors, access-list pass/discard…); one setting turns it off |
| About, update check and "don't remind me" | Sidebar → **About…**; the same update service and certificate pins as the official manager; a banner after connecting when the server has a newer build |

## Virtual hub

| Official | Here |
|---|---|
| Hub status | **Status** |
| Hub properties (online, password, max sessions, no-enum, type) | **Properties** |
| Users: create, edit, delete, info; password, certificate, signed certificate, RADIUS and NT authentication; expiry; policies; pick a group | **Users** (group from a pick list) |
| Groups: create, edit, delete, policies, member list | **Groups** (**Members** shows the group's users) |
| Access list: add, edit, delete, clone, priority, IPv4/IPv6, delay/jitter/loss, redirect, pick users/groups | **Access list** (user or group from a pick list; Duplicate, Move up/down, Save; Add now / Delete now apply at once) |
| Sessions: list, status, MAC/IP tables of a session, disconnect | **Sessions** (**MAC addresses**, **IP addresses**) |
| MAC and IP address tables | **MAC table**, **IP table** |
| SecureNAT: enable, disable, configuration, status, NAT table, DHCP leases | **SecureNAT**, **NAT table**, **DHCP leases** |
| Cascade connections: create, edit, delete, rename, online/offline, status; client certificate from files or PKCS#12 | **Cascades** |
| Log settings | **Log settings** |
| Hub log files | **Log files** (also for hub administrators) |
| RADIUS server | **RADIUS** |
| Trusted CA certificates | **Trusted CAs** |
| Certificate revocation list | **Revoked certificates** |
| Source IP access control | **IP access control** |
| Administration options, extended options | **Admin options**, **Extended options**, **Default options** |
| Hub message | **Message** |

## Left out on purpose

- **`Crash`.** A debug call that stops the server; the official manager never
  calls it either.

Things that are not in the official manager either: Windows service control,
starting `vpncmd`, a local VPN client, and a UI language switch (the official
manager follows the language of the installed build).

## Command line

`vpnsmgr-cli` is built from the same page catalog as the app's screens, so
every page, field and button above is also a command (`pages`, `show`,
`set`, `do`), plus Easy setup (`setup`) and raw calls (`call`). Left out:
the smart card manager and the stand-alone certificate tool; the page
actions that create, import or export certificates do work. The live tests
run the CLI against both CI servers.

## Android

The Android app shows the same pages, fields, buttons and dialogs as the
desktop app: the screen model in `crates/vpnsmgr-mobile` drives the same page
catalog and texts, and the Compose screens only draw it. Connecting (saved
servers, passwords, proxies, certificate trust, the IPsec question), the
dashboard and its commands, every server, virtual hub and layer 3 switch page,
Easy setup, the certificate tool (PEM and PKCS#12 files) and the update check
are all there. Saved passwords are kept encrypted with an Android Keystore key.

Left out on Android: the smart card manager and the certificate tool's
smart card output (phones have no PKCS#11 module for card readers), and the
WinPcap installer offer for Windows 7 or older servers (it only applies to a
manager on the same Windows computer).

## Tested how

- Android: unit tests of the screen model; a live test that drives it
  against the upstream server; and a Compose UI test that runs the app on an
  emulator in CI (`.github/workflows/android.yml`), connects to that server,
  creates a virtual hub and deletes it again.
- Smart cards: against SoftHSM 2 (a software PKCS#11 token) on Linux, in unit
  tests and in the app; results checked with OpenSC's `pkcs11-tool`. Physical
  cards use the same PKCS#11 calls through their vendor's module, but none was
  available for testing.
- Live servers, in CI (`.github/workflows/live.yml`): every page loads, saves
  its own values back unchanged and runs its actions against two servers:
  - the open-source SoftEther VPN Server built from source on Linux;
  - the official SoftEther VPN Server 4.44 for Windows, unpacked from its
    official installer (`scripts/softether-sfx.py`) and installed as a service
    on a Windows runner. There the test also checks local bridge support and
    the bridge page's notice, lists network adapters, creates and deletes a
    local bridge, and lists adapters on the Tagged VLAN page. Turning Tagged
    VLAN on or off needs an adapter whose driver supports it; the runner's
    Hyper-V adapter (netvsc) is reported as unsupported, so CI cannot do it.
    On a server with a supported adapter, `VPNSMGR_LIVE_VLAN_TOGGLE` runs it
    (it resets the adapter).
- WinPcap: the installer is read from the official 4.44 `hamcore.se2` (in CI,
  and from the admin tools archive), and from an archive written by SoftEther's
  own `HamcoreBuild`, compared byte for byte with the shipped
  `winpcap_installer.exe`. Running an installer out of an archive, waiting
  for it and reporting its failure is tested on Windows in CI, with Windows
  tools standing in for WinPcap's installer. The notice itself only appears on
  Windows 7 and older servers: from Windows 8 on, the official server installs
  its own SeLow driver whenever it needs one, even with
  `EnableSoftEtherKernelModeDriver` off (`IsEthSupported` and `SuInitEx` in
  SoftEther's source), and never asks for WinPcap. CI's Windows Server checks
  that it stays hidden there; the notice is tested with recorded answers.
- Licenses need a commercial (PacketiX) server; that screen and the WinPcap
  notice are tested with recorded answers.
- Differences between server editions found this way and handled: SoftEther
  VPN 4.x (the official Windows builds) names the DDNS proxy methods
  `Get/SetDDnsInternetSettng`; the client retries under that name when a
  server refuses the documented one. A 4.x server may also report the DDNS
  proxy capability without a DDNS client, so, as in the official manager, the
  proxy settings only show with Dynamic DNS.
