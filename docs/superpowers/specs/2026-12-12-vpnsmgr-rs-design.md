# vpnsmgr-rs — Design

*Date: 2026-12-12 · Status: draft for approval*

A cross-platform reimplementation, in Rust with gpui, of **SoftEther VPN Server
Manager** (`vpnsmgr`), the GUI used to administer `vpnserver` and `vpnbridge`.

## 1. Intent and why

Upstream `vpnsmgr` is Windows-only: it is ~20,900 lines of raw Win32 dialogs
(`src/Cedar/SM.c`) and is built only inside `if(WIN32)` in
`src/CMakeLists.txt`. Admins on Linux and macOS must use `vpncmd` or borrow a
Windows machine. vpnsmgr-rs gives them a native, fast, responsive GUI on all
three desktop platforms, distributed as one self-contained binary per platform.

## 2. Goals, non-goals, anti-goals

**Goals**
- Native app on Windows, Linux (Wayland + X11) and macOS; x64 and ARM64.
- Manage many saved servers; connect as server admin or as hub admin.
- Responsive: the UI thread never blocks on the network; live data refreshes
  automatically; layout adapts to window width.
- v1 feature set (section 6) covers day-to-day administration; v2 reaches
  parity with vpnsmgr.
- Binaries built by GitHub Actions and attached to each GitHub release.

**Non-goals**
- Managing SoftEther VPN *Client* (`vpncmgr`) — separate project.
- Servers older than 4.29 or with the JSON-RPC API disabled
  (`DisableJsonRpcWebApi true`). The app detects this and says so.
- Pixel-for-pixel copy of the Win32 UI. Feature parity, modern layout.
- Mobile platforms, web build.

**Anti-goals** (failure even if it "works")
- A frozen window while a slow server answers.
- Silently trusting any certificate, or storing admin passwords in plain text.
- Needing Qt/GTK/.NET or any runtime install to launch.

## 3. Constraints

- **API:** SoftEther JSON-RPC 2.0 over HTTPS: `POST https://<host>:<port>/api/`
  with headers `X-VPNADMIN-HUBNAME` (empty for server admin) and
  `X-VPNADMIN-PASSWORD`. ~150 methods (`Test`, `GetServerInfo`,
  `GetServerStatus`, `EnumHub`, `EnumUser`, …). Reference:
  `developer_tools/vpnserver-jsonrpc-clients/README.md` and the C# stubs in
  `developer_tools/vpnserver-jsonrpc-codegen/VpnServerRpc/`.
- **Certificates:** servers usually present self-signed certs. TLS must allow
  trust-on-first-use (show SHA-256 fingerprint, user accepts, fingerprint is
  pinned per server; a changed fingerprint shows a warning and blocks until
  re-accepted).
- **gpui:** `gpui-component` 0.13.x for widgets (table, input, tabs, dialog,
  sidebar), using the gpui it depends on (`gpui-pre =0.3.16`) rather than
  the separate `gpui` 0.3.0 crate, so only one gpui is in the build
  *(builder's call: the two crates' types don't mix)*. Requires a GPU backend (Metal /
  DirectX 11 / Vulkan); headless VMs or some RDP setups may not run it —
  documented in README, not worked around in v1.
- **Builds:** gpui cannot practically be cross-compiled; each target builds on
  a native GitHub runner. macOS binaries are unsigned (Gatekeeper warning
  documented) unless signing secrets are added later.
- **License:** Apache-2.0, matching upstream SoftEther.

## 4. Approaches considered

| Approach | Trade-off | Decision |
|---|---|---|
| JSON-RPC API over HTTPS | Plain HTTPS+JSON, fully documented, upstream ships typed stubs to generate from. Needs server ≥ 4.29 with API enabled. | **Chosen** (by user) |
| Native binary admin protocol (PACK over TLS, SHA-0 auth) | Works with all versions / API disabled, but needs porting the PACK format and auth handshake from C. | Rejected for v1; could be a later transport behind the same trait. |
| GUI toolkit: gpui | GPU-accelerated, very responsive, modern; younger ecosystem, needs GPU. | **Chosen** (by user) |
| GUI toolkit: egui / iced / Slint | More mature or simpler; user preferred gpui. | Rejected |

## 5. Architecture

Cargo workspace:

```
vpnsmgr-rs/
├─ crates/
│  ├─ softether-api/   # library: typed JSON-RPC client, no UI deps
│  │   ├─ src/client.rs      # Client{url, hub, password, tls}; async call<T>()
│  │   ├─ src/tls.rs         # rustls verifier with TOFU fingerprint pinning
│  │   ├─ src/error.rs       # transport / auth / rpc errors (server error codes)
│  │   └─ src/generated/     # types + methods generated from upstream C# stubs
│  └─ vpnsmgr/         # gpui application (binary name: vpnsmgr)
│      ├─ src/app.rs, src/state/, src/views/…
├─ tools/codegen/      # script that parses VPNServerRpc*.cs → Rust
└─ .github/workflows/  # ci.yml (check/test/clippy), release.yml (binaries)
```

- **softether-api**: `reqwest` (rustls) + `serde`. One async method per RPC,
  e.g. `client.enum_hub().await -> Result<VpnRpcEnumHub>`. Generated code is
  committed so builds don't need the upstream repo. Unit tests use recorded
  JSON request/response fixtures (from the upstream README examples) against a
  local mock HTTPS server.
- **vpnsmgr**: gpui app. Network calls run on gpui's background executor
  (`cx.background_spawn`) and results are applied to view state on the main
  thread; each panel has `Loading / Loaded / Error` state with spinner and
  retry. Auto-refresh timers (default 5 s for sessions/status, pausable)
  only run for the visible panel.
- **Persistence:** saved servers (host, port, mode, hub, pinned cert
  fingerprint) in a TOML file in the OS config dir (`directories` crate);
  passwords in the OS keychain (`keyring` crate), with a per-server
  "don't save password" option. If no keychain is available (common on
  minimal Linux desktops), the app asks for the password on each connect and
  says why; no plain-text or home-made vault *(builder's call)*.
- **Server type & cluster role:** after connecting, `GetServerInfo` decides
  the view. `vpnbridge` shows only what a bridge supports (its single
  `BRIDGE` hub, sessions, cascades); a cluster member shows its role on the
  dashboard and hides actions the server would refuse. Anything else the
  server refuses is shown as its own error message *(builder's call)*.

## 6. What the user sees

**Main window**: left sidebar = saved servers (add / edit / remove /
connect). Narrow windows collapse the sidebar to icons.

**Connect**: host, port (default 443), admin mode (server / hub + hub name),
password. First connect to an unknown cert shows the fingerprint dialog.
Wrong password, unreachable host, API disabled, and old server each get a
clear message.

**Server view (v1)**
- Dashboard: server info (version, build, OS), status (uptime, connections,
  traffic counters, memory), auto-refreshing.
- Virtual hubs: table (name, online/offline, type, users, sessions, traffic);
  create / edit (properties, password, max sessions) / delete / online-offline.
- Listeners: list ports, create / delete / enable / disable.
- Connections: list TCP connections to the server, disconnect.

**Hub view (v1)** — opened from the hub table; tabs:
- Users: list / create / edit (auth type: password, anonymous; group,
  expiry, policy basics) / delete.
- Groups: list / create / edit / delete.
- Sessions: live list, details, disconnect.
- Access lists: list / add / edit / delete / reorder.
- SecureNAT: enable/disable, virtual host / NAT / DHCP options, NAT and DHCP
  tables.
- Cascades: list / create / edit / delete / online / offline / status.
- MAC & IP tables: view, delete entries.

**v2 (parity)**: server certificate & cipher, keep-alive, syslog, L2TP /
IPsec / OpenVPN / SSTP settings, DDNS, VPN Azure, local bridge & tap,
clustering, hub log settings, CA certs, CRL, IP access control, admin
options, config get/set, user cert auth, user/group policies in full,
server password change, hub type (static/dynamic), license/status pages.

## 7. Release builds

Plan scope: the implementation plan covers v1 in full; codegen covers all
~150 methods from the start (it costs the same), so v2 is screens only.


`release.yml` on tag `v*`, matrix of native runners:

| Target | Runner |
|---|---|
| x86_64-pc-windows-msvc | windows-latest |
| aarch64-pc-windows-msvc | windows-11-arm |
| x86_64-unknown-linux-gnu | ubuntu-22.04 |
| aarch64-unknown-linux-gnu | ubuntu-22.04-arm |
| x86_64-apple-darwin | macos-13 (or macos-latest with target) |
| aarch64-apple-darwin | macos-latest |

Artifacts: `vpnsmgr-<ver>-<target>.zip` (Windows `.exe`), `.tar.gz`
(Linux, macOS `.app` bundle) plus SHA-256 sums, uploaded to the GitHub release.
Linux builds on 22.04 for a broad glibc baseline; the `.tar.gz` relies on
the Vulkan, Wayland/X11, xkbcommon and fontconfig libraries every desktop
already has (listed in the README). AppImage is a possible later addition
*(builder's call)*. `ci.yml` runs fmt, clippy,
tests on push/PR for all three OSes (x64).

## 8. Left to the builder

Exact gpui view decomposition, theme, icons, file layout inside crates,
codegen script language, default refresh intervals, table column choices,
mock-server crate choice.
