# vpnsmgr-rs v1 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A cross-platform (Windows/Linux/macOS, x64+ARM64) SoftEther VPN Server Manager in Rust + gpui, talking to `vpnserver`/`vpnbridge` through the JSON-RPC API, with v1 screens and release binaries.

**Architecture:** Cargo workspace with three members: `softether-api` (typed async JSON-RPC client, TLS trust-on-first-use, generated types for all methods; no UI deps), `vpnsmgr` (gpui app: plain-Rust state/logic modules that are unit-tested headless, plus thin gpui views), and `codegen` (dev tool that turns upstream's C# stubs into Rust). Network I/O runs on a tokio runtime owned by the API client; gpui tasks await it, so the UI thread never blocks.

**Tech Stack:** Rust 1.97 (edition 2024), `gpui-component` 0.13 + `gpui-pre` =0.3.16 (crate name `gpui`), `reqwest` 0.12 (rustls), `rustls` 0.23, `tokio`, `serde`/`serde_json`, `base64`, `sha2`, `toml`, `directories`, `keyring` 3, `thiserror`; dev: `axum` + `axum-server` (rustls) + `rcgen` for mock HTTPS servers.

**Spec:** `docs/superpowers/specs/2026-12-12-vpnsmgr-rs-design.md`

## Global Constraints

- API: `POST https://<host>:<port>/api/`, JSON-RPC 2.0, headers `X-VPNADMIN-HUBNAME` (empty string = server admin) and `X-VPNADMIN-PASSWORD`.
- Supported servers: ≥ 4.29 with JSON-RPC enabled; anything else gets a clear message, not a crash.
- Default port 443. Certificates: trust-on-first-use with SHA-256 fingerprint pinned per server; a changed fingerprint blocks until re-accepted.
- Never store admin passwords in plain text; keychain via `keyring`, or ask each connect if no keychain.
- The UI thread never awaits network I/O; every panel has Loading / Loaded / Error states with retry.
- Auto-refresh default 5 s, only for the visible panel, pausable.
- Use only the gpui pulled in by `gpui-component` (`gpui-pre =0.3.16`); do not add crates.io `gpui` 0.3.0.
- No Qt/GTK/.NET runtime; one binary per platform. Linux build baseline: ubuntu-22.04.
- License Apache-2.0. Binary name `vpnsmgr`. Config dir via `directories::ProjectDirs::from("org", "trueopenseat", "vpnsmgr")`.
- Commit messages end with the session's Co-Authored-By / Claude-Session trailers.

## Review Focus

1. **Wrong password / API disabled / plain-HTTP port / old server** → each yields its own human message; the server's 401 is an HTML page, not JSON, and must not surface as a "JSON parse error". (Task 3, Task 5)
2. **Server certificate changes after first trust** (server reinstalled, MITM) → connection is refused with a warning showing old and new fingerprints; never silently re-pinned. (Task 3, Task 6)
3. **Get→Set round-trip loses fields** (e.g. editing a hub or user drops values the UI does not show, or dates/bin fields the server sent) → unknown/unshown fields are sent back unchanged; date strings are preserved verbatim. (Task 2, Task 8)
4. **Unknown enum values or extra/missing JSON fields from newer/older servers** → deserialize without error (enums are `u32` newtypes, all structs `#[serde(default)]`, unknown fields ignored). (Task 2)
5. **Slow or dead server while the user clicks around** → spinner on the affected panel, other panels and the sidebar stay usable; switching away cancels the refresh timer; closing a server view drops its in-flight results without panics. (Task 4, Task 6)

---

## File Structure

```
Cargo.toml                         # [workspace], shared deps, edition 2024
rust-toolchain.toml                # channel = "1.97"
LICENSE, README.md
.github/workflows/ci.yml           # fmt, clippy, test on ubuntu/windows/macos
.github/workflows/live.yml         # integration tests against real vpnserver
.github/workflows/release.yml      # tagged builds, 6 targets
scripts/linux-deps.sh              # apt packages needed to build gpui on Linux
scripts/live-server.sh             # build+start upstream vpnserver for live tests
scripts/package.sh                 # archive + sha256 per target (macOS .app bundle)
tools/codegen/                     # bin crate `codegen`
  src/main.rs                      # CLI: codegen <VpnServerRpc dir> <out dir>
  src/parse.rs                     # C# → model (classes, enums, methods)
  src/emit.rs                      # model → Rust source
  tests/fixtures/*.cs              # small C# snippets
crates/softether-api/
  src/lib.rs                       # re-exports
  src/client.rs                    # ClientConfig, Client, call()
  src/tls.rs                       # PinningVerifier, fingerprint()
  src/error.rs                     # ApiError
  src/values.rs                    # Dt, Bin
  src/generated/types.rs           # GENERATED, committed
  src/generated/methods.rs         # GENERATED, committed
  tests/fixtures/*.json            # request/response examples from upstream README
  tests/roundtrip.rs, tests/client.rs, tests/live.rs
crates/vpnsmgr/
  src/main.rs                      # gpui Application bootstrap
  src/runtime.rs                   # tokio runtime owner
  src/config.rs                    # ServerProfile, Profiles (TOML)
  src/secrets.rs                   # SecretStore trait, KeyringStore, MemoryStore
  src/session.rs                   # connect(), ServerKind, Capabilities
  src/messages.rs                  # ApiError → user text
  src/loadable.rs                  # Loadable<T>, RefreshPolicy
  src/format.rs                    # bytes, durations, dates for display
  src/views/{app_window,sidebar,server_dialog,trust_dialog,connect}.rs
  src/views/server/{mod,dashboard,hubs,hub_dialog,listeners,connections}.rs
  src/views/hub/{mod,users,user_dialog,groups,sessions,access_list,securenat,cascades,tables}.rs
  src/views/widgets.rs             # panel(): loading/error/retry wrapper, toolbar
docs/superpowers/{specs,plans}/
```

Rule for every view task: put data shaping (rows, validation, request building) in plain functions next to the view (`fn rows(..)`, `fn build_request(..)`) and unit-test those; the gpui `Render` impl only lays out. Views reach the API only through `Session` (Task 5) and `cx.spawn` + `Loadable` (Task 4).

---

### Task 1: Workspace scaffold, Linux deps, CI

**Files:**
- Create: `Cargo.toml`, `rust-toolchain.toml`, `LICENSE` (Apache-2.0 text), `README.md` (stub: what it is, build steps, Linux runtime libs, GPU requirement, macOS Gatekeeper note), `.gitignore` (`/target`), `scripts/linux-deps.sh`, `.github/workflows/ci.yml`
- Create: `crates/softether-api/{Cargo.toml,src/lib.rs}`, `crates/vpnsmgr/{Cargo.toml,src/main.rs}`, `tools/codegen/{Cargo.toml,src/main.rs}`

**Interfaces:**
- Produces: workspace members `softether-api` (lib), `vpnsmgr` (bin), `codegen` (bin, `publish = false`).

- [ ] **Step 1:** `scripts/linux-deps.sh` installs: `libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libvulkan-dev libfontconfig1-dev libfreetype-dev libx11-xcb-dev libxcb1-dev libssl-dev pkg-config clang cmake` (`apt-get install -y`, idempotent). Run it here.
- [ ] **Step 2:** `crates/vpnsmgr/src/main.rs` opens a gpui window titled "SoftEther VPN Server Manager" containing `gpui_component::Root` wrapping a placeholder view with text "vpnsmgr". Call `gpui_component::init(cx)` first.
- [ ] **Step 3:** Run `cargo build --workspace` → succeeds. Run `cargo test --workspace` → 0 tests, success. Run `cargo clippy --workspace -- -D warnings` → clean.
- [ ] **Step 4:** `ci.yml`: on push/PR; matrix `ubuntu-22.04`, `windows-latest`, `macos-latest`; steps: checkout, `dtolnay/rust-toolchain`, `Swatinem/rust-cache`, Linux deps script on ubuntu, `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.
- [ ] **Step 5:** Commit `Scaffold workspace and CI`; push; confirm the CI run is green on all three OSes (`gh run list` / `gh run view`). Fix until green.

### Task 2: Code generator and generated API types

**Files:**
- Create: `tools/codegen/src/{parse.rs,emit.rs}`, `tools/codegen/tests/fixtures/{enum.cs,class.cs,methods.cs}`, `tools/codegen/tests/codegen.rs`
- Create: `crates/softether-api/src/values.rs`, `crates/softether-api/src/generated/{mod.rs,types.rs,methods.rs}`, `crates/softether-api/tests/fixtures/*.json`, `crates/softether-api/tests/roundtrip.rs`

**Interfaces:**
- Consumes: upstream `developer_tools/vpnserver-jsonrpc-codegen/VpnServerRpc/VPNServerRpc{,Types}.cs` (pinned upstream commit recorded in a header comment of each generated file).
- Produces:
  - `pub struct Dt(pub String)` — `#[serde(transparent)]`, `Default` = `""`; `fn to_datetime(&self) -> Option<chrono::NaiveDateTime>` accepting `%Y-%m-%dT%H:%M:%S%.f` with optional trailing `Z`.
  - `pub struct Bin(pub Vec<u8>)` — serializes as standard base64 string.
  - For each C# enum `VpnRpcX`: `pub struct X(pub u32)` (drop `VpnRpc`/`Vpn` prefix), `#[serde(transparent)]`, `Default`, `Copy`, `Eq`, plus `pub const VARIANT_NAME: X` per variant (SCREAMING_SNAKE) and `fn name(self) -> Option<&'static str>`.
  - For each C# class `VpnRpcX`: `pub struct X` (prefix dropped) with `#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]` and `#[serde(default)]`; fields snake_case of the JSON name with type suffix removed (`HubName_str`→`hub_name`, `Ex.Recv.BroadcastBytes_u64`→`ex_recv_broadcast_bytes`, `HubList`→`hub_list`), each with `#[serde(rename = "<exact JSON name>")]`. JSON name = `[JsonProperty("...")]` if present else the C# field name. If two fields of a struct map to the same Rust name, keep the suffix on both (`name_str`, `name_utf`).
  - Type map: `uint`→`u32`, `ulong`→`u64`, `bool`→`bool`, `string`→`String`, `DateTime`→`Dt`, `byte[]`→`Bin`, `uint[]`→`Vec<u32>`, `T[]`→`Vec<T>`, enum→its newtype.
  - `methods.rs`: for each `public async Task<R> NameAsync(P t) => CallAsync<R>("Method", t)`: `impl Client { pub async fn <snake_name>(&self, req: &P) -> Result<R, ApiError> { self.call("Method", req).await } }` with the C# `<summary>` as doc comment (minus "(Async mode). "). Parameterless C# methods (`public async Task<R> NameAsync() => await CallAsync<R>("Method", new R())`, e.g. `GetCaps`) generate `pub async fn <snake_name>(&self) -> Result<R, ApiError>` sending `R::default()`. Snake-casing treats acronym runs as one word: `GetSecureNATOption`→`get_secure_nat_option`, `EnumDHCP`→`enum_dhcp`, `DeleteIpTable`→`delete_ip_table`. Type names drop the `VpnRpc` or `Vpn` prefix: `VpnVhOption`→`VhOption`, `VpnCapslist`→`Capslist`, `VpnAccess`→`Access`.

- [ ] **Step 1: Write failing parser tests** in `tools/codegen/tests/codegen.rs`:
  `parses_enum` (fixture `VpnRpcHubType { Standalone = 0, FarmStatic = 1, FarmDynamic = 2 }` → 3 variants with values), `parses_class_with_json_property` (field `[JsonProperty("Recv.BroadcastBytes_u64")] public ulong Recv_BroadcastBytes_u64;` → json name `Recv.BroadcastBytes_u64`, rust name `recv_broadcast_bytes`, type `u64`), `parses_array_field` (`public VpnRpcEnumHubItem[] HubList;` → `Vec<EnumHubItem>`, `hub_list`), `parses_method` (`EnumHubAsync` → method `EnumHub`, rust `enum_hub`, in/out `EnumHub`), `parses_parameterless_method` (`GetCapsAsync()` → no param, out `Capslist`), `snake_case_acronyms` (`GetSecureNATOption`→`get_secure_nat_option`, `EnumDHCP`→`enum_dhcp`), `suffix_kept_on_collision`.
- [ ] **Step 2:** `cargo test -p codegen` → fails (not implemented).
- [ ] **Step 3:** Implement `parse::parse_types(src: &str) -> Model`, `parse::parse_methods(src: &str) -> Vec<Method>`, `emit::emit_types(&Model) -> String`, `emit::emit_methods(&[Method]) -> String`, `main` writing `types.rs`/`methods.rs` and running `rustfmt` on them. Line-oriented regex parsing (`regex` crate) is sufficient; doc comments become `///`.
- [ ] **Step 4:** `cargo test -p codegen` → pass.
- [ ] **Step 5:** Run `cargo run -p codegen -- <upstream VpnServerRpc dir> crates/softether-api/src/generated`; expect 136 methods, 102 structs, 16 enums. `cargo build -p softether-api` → compiles (needs Task 3's `Client::call` signature: add a stub `call` returning `unimplemented!()` here if Task 3 not done; Task 3 replaces it).
- [ ] **Step 6: Round-trip tests** in `tests/roundtrip.rs` using fixtures copied from upstream README output blocks (`EnumHub`, `GetServerInfo`, `GetServerStatus`, `GetUser`, `GetSecureNATOption`, `EnumSession`):
  - `enum_hub_decodes`: `hub_list.len() == 3`, `hub_list[0].hub_name == "hubname"`, `hub_list[0].hub_type == HubType::STANDALONE`, `ex_recv_broadcast_bytes == 0`.
  - `fixtures_roundtrip_exactly`: for each fixture, `serde_json::to_value(from_value::<T>(v)) == v` (proves no field lost, dates verbatim).
  - `unknown_enum_value_ok`: `HubType_u32: 99` decodes to `HubType(99)`, `name() == None`.
  - `extra_and_missing_fields_ok`: `{"HubName_str":"x","Future_u32":1}` decodes as `EnumHubItem` with defaults.
  - `dt_parses`: `Dt("2024-08-01T12:24:36.123".into()).to_datetime()` is `Some`; `Dt("".into())` is `None`.
  - `bin_base64`: `"SGVsbG8gV29ybGQ="` ↔ `b"Hello World"`.
- [ ] **Step 7:** `cargo test -p softether-api` → pass. Commit `Generate typed SoftEther JSON-RPC API`.

### Task 3: API client, errors, TLS trust-on-first-use

**Files:**
- Create: `crates/softether-api/src/{client.rs,tls.rs,error.rs}`, `crates/softether-api/tests/client.rs`
- Modify: `crates/softether-api/src/lib.rs`

**Interfaces:**
- Produces:
  - `pub struct ClientConfig { pub host: String, pub port: u16, pub hub: Option<String>, pub password: String, pub pinned_fingerprint: Option<String>, pub timeout: Duration /* default 15 s */ }`
  - `pub struct Client` (`Clone`, cheap: `Arc` inside). `Client::new(cfg: ClientConfig, rt: tokio::runtime::Handle) -> Result<Client, ApiError>`; `pub async fn call<P: Serialize, R: DeserializeOwned>(&self, method: &str, params: &P) -> Result<R, ApiError>` — performs the request via `rt.spawn(..)` and awaits the `JoinHandle`, so it can be awaited from any executor (gpui's included).
  - `pub fn fingerprint(der: &[u8]) -> String` — SHA-256, uppercase hex pairs joined by `:`.
  - `pub enum ApiError { UntrustedCertificate { fingerprint: String }, CertificateChanged { pinned: String, presented: String }, AuthFailed, ApiUnavailable { status: u16 }, Rpc { code: i64, message: String }, Timeout, Connect(String), Protocol(String) }` (`thiserror`, `Clone`).
- Behaviour:
  - Request body `{"jsonrpc":"2.0","id":"<n>","method":M,"params":P}`; headers `X-VPNADMIN-HUBNAME` = hub or `""`, `X-VPNADMIN-PASSWORD`, `Content-Type: application/json`.
  - HTTP 401 → `AuthFailed`. Any non-JSON body or HTTP 403/404/5xx without a JSON-RPC envelope → `ApiUnavailable{status}`. JSON `error` object → `Rpc{code,message}`. Elapsed timeout → `Timeout`. Connect refused/DNS → `Connect`. TLS alert/handshake failure on plain-HTTP port → `Connect` with message.
  - TLS: custom `rustls::client::danger::ServerCertVerifier`: compute fingerprint of end-entity cert; if `pinned_fingerprint` is `None` → reject and report `UntrustedCertificate{fingerprint}`; if pinned ≠ presented → `CertificateChanged`; if equal → accept. Signature verification delegates to `rustls::crypto::verify_tls12_signature`/`verify_tls13_signature` with the ring provider. The verifier records the presented fingerprint in an `Arc<Mutex<Option<String>>>` so the reqwest error can be mapped to the right variant. Hostname is not checked (pinning replaces it).

- [ ] **Step 1: Write failing tests** in `tests/client.rs` with a helper `mock_server(handler) -> (port, fingerprint)` (axum + axum-server rustls, cert from `rcgen` for `localhost`):
  - `untrusted_cert_reports_fingerprint` → `Err(UntrustedCertificate{fingerprint})` equal to helper's fingerprint.
  - `pinned_cert_succeeds_and_sends_headers` → handler asserts headers (`X-VPNADMIN-HUBNAME` = `""`, password = `"secret"`) and method `"Test"`; returns `{"jsonrpc":"2.0","id":"1","result":{"IntValue_u32":0,"StrValue_str":"7"}}`; `client.test(&Test{int_value:7,..})` returns `str_value == "7"`.
  - `hub_admin_header` → hub `Some("HUB1")` sends `X-VPNADMIN-HUBNAME: HUB1`.
  - `changed_cert_blocks` → pinned `"AA:BB"` → `CertificateChanged{pinned:"AA:BB", presented}`.
  - `http_401_html_is_auth_failed` → status 401 + HTML body → `AuthFailed`.
  - `html_200_is_api_unavailable` → 200 + `<html>` → `ApiUnavailable{status:200}`.
  - `rpc_error_mapped` → `{"jsonrpc":"2.0","id":"1","error":{"code":12,"message":"Access denied"}}` → `Rpc{code:12,..}`.
  - `timeout_mapped` → handler sleeps 2 s, timeout 300 ms → `Timeout`.
  - `connection_refused_mapped` → unused port → `Connect(_)`.
  - `fingerprint_format` → `fingerprint(b"abc")` = `"BA:78:16:BF:8F:01:CF:EA:41:41:40:DE:5D:AE:22:23:B0:03:61:A3:96:17:7A:9C:B4:10:FF:61:F2:00:15:AD"`.
- [ ] **Step 2:** `cargo test -p softether-api --test client` → fails.
- [ ] **Step 3:** Implement `client.rs`, `tls.rs`, `error.rs` per Interfaces.
- [ ] **Step 4:** `cargo test -p softether-api` → all pass.
- [ ] **Step 5: Live test** `tests/live.rs` (`#[ignore]`, reads `VPNSMGR_LIVE_HOST/PORT/PASSWORD`): connects with TOFU (first call captures fingerprint, second pins it), then `get_server_info` (non-empty `server_product_name`), `enum_hub` (contains `DEFAULT`), `create_hub`/`delete_hub` of `LIVETEST`, `get_caps`. `scripts/live-server.sh`: clones upstream at the pinned commit, builds `vpnserver` + `vpncmd` (per `src/BUILD_UNIX.md`), starts it, sets password via `vpncmd localhost:443 /SERVER /CMD ServerPasswordSet <pw>`. Run it here and `cargo test -p softether-api --test live -- --ignored` → pass. Add `.github/workflows/live.yml` (ubuntu, runs the script + live tests on push to main and PRs).
- [ ] **Step 6:** Commit `API client with TLS pinning and error mapping`.

### Task 4: App core — runtime, profiles, secrets, Loadable, formatting

**Files:**
- Create: `crates/vpnsmgr/src/{runtime.rs,config.rs,secrets.rs,loadable.rs,format.rs}` (each with `#[cfg(test)] mod tests`)

**Interfaces:**
- Produces:
  - `runtime::Runtime` — owns a multi-thread tokio runtime (2 workers); `fn handle(&self) -> tokio::runtime::Handle`; stored as a gpui `Global`.
  - `config::ServerProfile { id: Uuid, name: String, host: String, port: u16 /*443*/, hub: Option<String>, save_password: bool /*true*/, pinned_fingerprint: Option<String> }`; `config::Profiles { servers: Vec<ServerProfile> }` with `load(path: &Path) -> Result<Profiles>` (missing file → empty), `save(&self, path: &Path) -> Result<()>` (write temp + rename), `default_path() -> PathBuf` (`config_dir()/servers.toml`), `upsert(ServerProfile)`, `remove(Uuid)`.
  - `secrets::SecretStore` trait: `get(&self, id: Uuid) -> Result<Option<String>, SecretError>`, `set(&self, id: Uuid, pw: &str) -> Result<(), SecretError>`, `delete(&self, id: Uuid) -> Result<(), SecretError>`; `SecretError::Unavailable(String)`; `KeyringStore` (service `"vpnsmgr"`, account = id) and `MemoryStore` (tests and no-keychain fallback).
  - `loadable::Loadable<T> { Idle, Loading { previous: Option<T> }, Loaded(T), Failed { error: String, previous: Option<T> } }` with `start(&mut self)`, `finish(&mut self, Result<T, String>)`, `value(&self) -> Option<&T>`, `is_loading()`. `loadable::RefreshPolicy { interval: Duration /*5 s*/, paused: bool }` with `fn should_refresh(&self, last: Instant, now: Instant, visible: bool, loading: bool) -> bool`.
  - `format::bytes(u64) -> String` (`0 B`, `1.5 KiB`, `12.3 MiB`, base 1024, one decimal above B), `format::duration(Duration) -> String` (`3d 4h 5m`, `5m 2s`, `42s`), `format::dt(&Dt) -> String` (`YYYY-MM-DD HH:MM:SS` or `—` when empty/unparseable).

- [ ] **Step 1: Failing tests:** `profiles_roundtrip_toml` (save → load equal; file contains no `password` key), `missing_file_is_empty`, `upsert_replaces_by_id`, `memory_store_set_get_delete`, `loadable_keeps_previous_while_reloading` (Loaded(1) → start → `value()==Some(&1)` and `is_loading()`), `loadable_failure_keeps_previous`, `refresh_only_when_visible_and_idle` (not visible → false; loading → false; paused → false; elapsed ≥ 5 s → true), `bytes_format` (`0`→`0 B`, `1536`→`1.5 KiB`, `12_900_000`→`12.3 MiB`), `duration_format`, `dt_format_empty_is_dash`.
- [ ] **Step 2:** `cargo test -p vpnsmgr` → fails.
- [ ] **Step 3:** Implement per Interfaces.
- [ ] **Step 4:** `cargo test -p vpnsmgr` → pass. Commit `App core: profiles, secrets, loadable state`.

### Task 5: Session — connect flow, server kind, capabilities, user messages

**Files:**
- Create: `crates/vpnsmgr/src/{session.rs,messages.rs}`

**Interfaces:**
- Consumes: `softether_api::{Client, ClientConfig, ApiError}`, generated `get_server_info`, `get_caps`, `get_server_status`; `config::ServerProfile`.
- Produces:
  - `session::ServerKind { Standalone, ClusterController, ClusterMember, Bridge }` — `Bridge` if caps `b_bridge` = 1, else from `server_type` (`STANDALONE`/`FARM_CONTROLLER`/`FARM_MEMBER`).
  - `session::Capabilities(HashMap<String, u32>)` built from `Capslist` (`caps_name` → `caps_value`), with `fn has(&self, name: &str) -> bool` (value ≠ 0).
  - `session::Session { pub profile: ServerProfile, pub client: Client, pub info: ServerInfo, pub caps: Capabilities, pub kind: ServerKind }` (`Clone`).
  - `session::connect(profile: &ServerProfile, password: &str, rt: Handle) -> Result<Session, ApiError>`: builds client (pinned fingerprint from profile), calls `get_server_info` then `get_caps` (in that order).
  - `session::Page` enum: `Dashboard, Hubs, Listeners, Connections` and hub tabs `Users, Groups, Sessions, AccessList, SecureNat, Cascades, Tables`; `fn page_visible(kind: ServerKind, hub_admin: bool, page: Page) -> bool` — Bridge: only `Dashboard`, `Sessions`, `Cascades`, `SecureNat` (hub fixed to `BRIDGE`); ClusterMember: hides `Users`, `Groups`, `AccessList` (controller manages them) and hub create/delete; hub-admin login: hides `Listeners`, `Connections`, `Hubs` create/delete and opens straight into its hub.
  - `messages::user_message(&ApiError) -> String`, exact copy:
    - `AuthFailed` → "The password is wrong, or this account is not allowed to administer the server."
    - `ApiUnavailable{..}` → "This server didn't answer as a SoftEther JSON-RPC API. It may be older than 4.29, have the JSON-RPC API disabled (DisableJsonRpcWebApi), or this port may belong to another service."
    - `Connect(e)` → "Couldn't connect: {e}"
    - `Timeout` → "The server didn't respond in time."
    - `Rpc{code,message}` → "{message} (error {code})"
    - `UntrustedCertificate`/`CertificateChanged` → handled by the trust dialog; fallback text "The server's certificate is not trusted."
    - `Protocol(e)` → "Unexpected response from server: {e}"

- [ ] **Step 1: Failing tests** (reuse Task 3's mock server helper by moving it to `softether-api` behind a `test-util` feature, `pub mod test_util`): `connect_detects_bridge` (caps list with `b_bridge`=1 → `Bridge`), `connect_detects_cluster_member` (`ServerType_u32: 2` → `ClusterMember`), `connect_auth_failed` (401 → `Err(AuthFailed)`), `page_visibility_table` (asserts each rule above), `messages_exact_copy` (each variant → exact string).
- [ ] **Step 2:** Run → fail. **Step 3:** Implement. **Step 4:** Run → pass.
- [ ] **Step 5:** Commit `Session connect flow and page rules`.

### Task 6: App shell — window, sidebar, server dialog, trust dialog, connect

**Files:**
- Create: `crates/vpnsmgr/src/views/{mod.rs,app_window.rs,sidebar.rs,server_dialog.rs,trust_dialog.rs,connect.rs,widgets.rs}`
- Modify: `crates/vpnsmgr/src/main.rs`

**Interfaces:**
- Consumes: Tasks 4–5.
- Produces:
  - `AppWindow` (root view): sidebar + content area. Holds `Profiles`, `Arc<dyn SecretStore>`, `Option<Entity<ServerView>>` (ServerView from Task 7; until then a placeholder showing server name/version/kind).
  - `widgets::panel<T>(loadable: &Loadable<T>, on_retry, render_loaded) -> impl IntoElement` — spinner when `Loading` without previous, content + small spinner when reloading, error text + "Retry" button when `Failed`.
  - `widgets::toolbar(...)` row of buttons with optional disabled state.
- Behaviour:
  - Sidebar lists profiles (name, `host:port`, hub badge); buttons Add / Edit / Delete (confirm dialog) / Connect; double-click connects. Below 720 px window width the sidebar collapses to a 56 px icon rail (toggle button).
  - Server dialog fields: Name (default = host), Host (required), Port (1–65535, default 443), Admin mode (Server / Hub), Hub name (required in Hub mode), Password (masked), "Save password" checkbox. Validation messages under fields; pure fn `validate(&ServerForm) -> Result<ServerProfile, Vec<(Field, &'static str)>>`.
  - Connect: password from `SecretStore` if saved, else prompt dialog. If the store returns `Unavailable`, prompt and show once: "No system keychain is available, so the password can't be saved. You'll be asked for it each time." Connect runs via `cx.spawn` (await `session::connect`), button shows spinner; sidebar stays interactive; a second click while connecting is ignored.
  - On `UntrustedCertificate{fingerprint}` → trust dialog: "First connection to {host}:{port}. Check that this certificate fingerprint matches the server's (SHA-256):" + fingerprint (monospace, copy button) + [Trust and connect] [Cancel]. Trust → save fingerprint into profile, persist, retry connect.
  - On `CertificateChanged{pinned,presented}` → warning dialog (red): "The server's certificate has changed since you last connected. This happens when the server was reinstalled or its certificate replaced — or when someone is intercepting the connection." showing both fingerprints; buttons [Cancel] (default) and [Trust new certificate].
  - Other errors → notification with `messages::user_message`.
  - Saving a profile with `save_password` stores the password via `SecretStore`; deleting a profile deletes its secret.

- [ ] **Step 1: Failing tests:** `validate_requires_host`, `validate_port_range` (`0` and `70000` rejected), `validate_hub_required_in_hub_mode`, `validate_defaults_name_to_host`, `retry_after_trust_pins_fingerprint` (pure fn `apply_trust(&mut ServerProfile, fingerprint)` sets `pinned_fingerprint`), `changed_cert_does_not_auto_repin` (state machine `ConnectFlow` in `connect.rs`: event `CertificateChanged` → state `ConfirmChangedCert`, profile unchanged until `TrustNew` event).
- [ ] **Step 2:** Run → fail. **Step 3:** Implement views and pure fns. **Step 4:** Run → pass; `cargo clippy` clean.
- [ ] **Step 5: Manual check** (Linux here under `xvfb-run` with Mesa lavapipe Vulkan: `apt-get install -y xvfb mesa-vulkan-drivers`): launch, add a profile pointing at the live server from Task 3, connect, accept fingerprint, see placeholder with version; take a screenshot for the user. Wrong password shows the exact message.
- [ ] **Step 6:** Commit `App shell: servers, trust, connect`.

### Task 7: Server view — dashboard, listeners, connections

**Files:**
- Create: `crates/vpnsmgr/src/views/server/{mod.rs,dashboard.rs,listeners.rs,connections.rs}`

**Interfaces:**
- Consumes: `Session`, `Loadable`, `RefreshPolicy`, `widgets::panel`, `page_visible`.
- Produces: `ServerView` (entity) with left nav of visible `Page`s; `ServerView::new(session, window, cx)`; `fn open_hub(&mut self, hub: String, cx)` (used by Task 8/9). One refresh timer per `ServerView` driven by `RefreshPolicy` for the current page only (gpui `cx.spawn` loop with `Timer::after(1s)` tick calling `should_refresh`). Dropping the view ends the loop (weak entity upgrade fails → break).
- Dashboard: info card (product name, version string, build, OS, server kind), status card (uptime from `start_time`/`current_time`, sessions total/client/bridge, hubs, users, groups, MAC/IP table counts, total send/recv bytes, memory used/total if non-zero), auto-refresh. Pure fn `dashboard_rows(&ServerInfo, &ServerStatus) -> Vec<(&'static str, String)>`.
- Listeners: table Port / Status (Listening, Error, Stopped from `enable` + `error`) ; Create (port dialog 1–65535), Delete (confirm), Enable/Disable (`enable_listener`). Pure fn `listener_rows(&ListenerList) -> Vec<ListenerRow>`.
- Connections: table Name / Remote host:port / Connected at / Type; Disconnect (confirm, `disconnect_connection`); auto-refresh. Pure fn `connection_rows`.

- [ ] **Step 1: Failing tests:** `dashboard_rows_formats_uptime_and_bytes` (fixture GetServerStatus/GetServerInfo → contains `("Uptime", ..)`, bytes formatted), `listener_status_text` (enable=true,error=false → "Listening"; enable=true,error=true → "Error"; enable=false → "Stopped"), `connection_rows_sorted_by_time`.
- [ ] **Step 2:** Run → fail. **Step 3:** Implement. **Step 4:** Run → pass.
- [ ] **Step 5: Manual check** against live server (xvfb): dashboard updates every 5 s; create listener 8443, disable, delete; screenshot.
- [ ] **Step 6:** Commit `Server view: dashboard, listeners, connections`.

### Task 8: Virtual hubs page

**Files:**
- Create: `crates/vpnsmgr/src/views/server/{hubs.rs,hub_dialog.rs}`

**Interfaces:**
- Consumes: `ServerView::open_hub`.
- Produces: hubs table Name / Status (Online/Offline) / Type / Users / Groups / Sessions / MAC / IP / Logins / Last login / Last comm / Traffic(sum of `ex_*_bytes`); toolbar Create / Properties / Delete / Online / Offline / Manage (→ `open_hub`; double-click too). Create/Delete/Type hidden per `page_visible` rules and caps.
- Hub dialog (create & edit): Name (create only; 1–255, no spaces? — server validates; show server error), Online, Hub password (+ confirm; empty on edit = unchanged), "No anonymous enumeration" (`no_enum`), Max sessions (0 = unlimited), Type (Standalone / Static / Dynamic, only on cluster controller). Edit flow: `get_hub` → form → `set_hub` with the fetched struct mutated (round-trip preserves other fields). Password applied via `admin_password_plain_text` only when non-empty.
- Pure fns: `hub_rows(&EnumHub) -> Vec<HubRow>`, `apply_form(fetched: CreateHub, form: &HubForm) -> CreateHub`.

- [ ] **Step 1: Failing tests:** `apply_form_preserves_unshown_fields` (fetched with `max_session=5`, `no_enum=true`, unrelated fields set; form changes only Online → all others identical), `empty_password_leaves_password_unchanged`, `hub_rows_traffic_sum`.
- [ ] **Step 2:** Run → fail. **Step 3:** Implement. **Step 4:** Run → pass.
- [ ] **Step 5: Manual check:** create hub `TEST1`, set offline, edit max sessions, delete; screenshot. Commit `Virtual hubs page`.

### Task 9: Hub view — users and groups

**Files:**
- Create: `crates/vpnsmgr/src/views/hub/{mod.rs,users.rs,user_dialog.rs,groups.rs}`

**Interfaces:**
- Produces: `HubView::new(session, hub_name, window, cx)` with tabs for the visible hub `Page`s and a "← Hubs" back control (hidden for hub-admin login). Users table Name / Full name / Group / Auth type / Logins / Last login / Expires / Traffic; Create / Edit / Delete (confirm).
- User dialog: Username (create only), Full name, Note, Group (select from `enum_group`, plus "none"), Auth type (Anonymous, Password, plus read-only display of Cert/RootCert/RADIUS/NT types if already set — editing those is v2), Password + confirm (Password type; empty on edit = unchanged), Expires (none / date), basic policy: Access allowed, Max connections, Max upload/download bandwidth (bps; 0 = unlimited). Edit uses `get_user` → mutate → `set_user`.
- Groups table Name / Full name / Members; dialog Name, Full name, Note, same basic policy. `get_group` → mutate → `set_group`.
- Pure fns: `apply_user_form(fetched: SetUser, form: &UserForm) -> SetUser`, `validate_user_form`, `apply_group_form`.

- [ ] **Step 1: Failing tests:** `user_form_preserves_cert_auth_fields` (fetched user with cert auth + policy fields set; editing only Note keeps auth type, cert bytes and all policy values), `password_mismatch_rejected`, `empty_password_on_edit_keeps_auth`, `group_form_preserves_unshown_policy`.
- [ ] **Step 2–4:** fail → implement → pass.
- [ ] **Step 5: Manual check:** create user `alice` (password), assign group, edit note, delete. Commit `Hub view: users and groups`.

### Task 10: Hub view — sessions, access list, MAC/IP tables

**Files:**
- Create: `crates/vpnsmgr/src/views/hub/{sessions.rs,access_list.rs,tables.rs}`

**Interfaces / behaviour:**
- Sessions: table Name / User / Source host / Connections / Transfer bytes / Bridge? / Connected at; auto-refresh; Details dialog (`get_session_status`, rendered as key/value list); Disconnect (confirm, `delete_session`).
- Access list: table # / Priority / Action (Pass/Discard) / Protocol / Source / Destination / Ports / Note / Active; Add / Edit / Delete / Move up / Move down / Enable-disable. All changes compute the new full list and call `set_access_list` once (replaces whole list). Dialog fields: Note, Active, Pass/Discard, Priority, Protocol (Any/TCP/UDP/ICMPv4/ICMPv6/number), Src/Dst IPv4 address+mask, Src/Dst port range, Src/Dst username, IPv6 toggle with v6 address/mask. Pure fns `move_rule(list: &[Access], index: usize, dir: Direction) -> Vec<Access>` (also swaps priorities so order = priority order), `access_rows`.
- MAC table and IP table tabs: tables with Delete selected (`delete_mac_table`, `delete_ip_table`); auto-refresh.

- [ ] **Step 1: Failing tests:** `move_rule_up_swaps_priority`, `move_rule_first_up_is_noop`, `delete_rule_keeps_others_unchanged`, `session_rows_bytes_formatted`.
- [ ] **Step 2–4:** fail → implement → pass.
- [ ] **Step 5: Manual check:** add two rules, reorder, delete one; view MAC/IP tables while a session exists (connect a vpncmd-created cascade from the same server if no client available). Commit `Hub view: sessions, access list, tables`.

### Task 11: Hub view — SecureNAT and cascades

**Files:**
- Create: `crates/vpnsmgr/src/views/hub/{securenat.rs,cascades.rs}`

**Interfaces / behaviour:**
- SecureNAT: status line (enabled/disabled, `get_secure_nat_status` counts), Enable / Disable buttons, settings form (`get_secure_nat_option` returns `VhOption` → mutate → `set_secure_nat_option`): virtual host MAC/IP/mask, NAT enable, MTU, TCP/UDP timeouts, DHCP enable, lease range start/end, mask, expire, gateway, DNS 1/2, domain, "save log". NAT table and DHCP table sub-tabs (`enum_nat`, `enum_dhcp`), auto-refresh. Pure fn `validate_securenat(&SecureNatForm)` (IPv4 syntax, range start ≤ end, MTU 64–1500).
- Cascades: table Name / Hostname:port / Hub / Status (from `enum_link`: online + connected/error text) ; New / Edit / Delete / Online / Offline / Status dialog (`get_link_status` key/values). Dialog: Name, Host, Port (443), Hub, Username, Auth (Anonymous / Password), Password, Proxy (none/HTTP/SOCKS + host/port/user/pass), "Use encryption", "Half-duplex", Number of TCP connections (1–32). Edit via `get_link` → mutate → `set_link`.
- Pure fns: `apply_link_form(fetched: CreateLink, form) -> CreateLink`, `validate_link_form`.

- [ ] **Step 1: Failing tests:** `securenat_rejects_bad_range`, `securenat_rejects_bad_ip`, `link_form_preserves_unshown_fields` (cert auth/policy kept), `link_tcp_connections_range`.
- [ ] **Step 2–4:** fail → implement → pass.
- [ ] **Step 5: Manual check:** enable SecureNAT on `DEFAULT`, change DHCP range, disable; create cascade from hub `TEST1` to `DEFAULT` on localhost, bring online, see Connected status. Commit `Hub view: SecureNAT and cascades`.

### Task 12: Release workflow, packaging, README

**Files:**
- Create: `.github/workflows/release.yml`, `scripts/package.sh`, `crates/vpnsmgr/assets/{icon.png,Info.plist}`, `crates/vpnsmgr/build.rs` (Windows icon via `winresource`)
- Modify: `README.md`

**Behaviour:**
- `release.yml` on `push: tags: ['v*']` and `workflow_dispatch`; matrix exactly as spec §7 (`windows-latest`, `windows-11-arm`, `ubuntu-22.04`, `ubuntu-22.04-arm`, `macos-13`, `macos-latest`); each: deps → `cargo build --release -p vpnsmgr --target <t>` → `scripts/package.sh <t> <version>` → upload artifact; final job creates the GitHub release (`softprops/action-gh-release`) with all archives and `SHA256SUMS.txt`.
- `package.sh`: Windows → `vpnsmgr-<ver>-<target>.zip` with `vpnsmgr.exe`; Linux → `.tar.gz` with `vpnsmgr`, `vpnsmgr.desktop`, icon; macOS → `vpnsmgr.app` (Info.plist with `CFBundleIdentifier org.trueopenseat.vpnsmgr`, `NSHighResolutionCapable`) in `.tar.gz`.
- README: screenshots (from manual checks), download table, supported servers (≥4.29, JSON-RPC enabled), first-connection fingerprint explanation, Linux runtime libs + GPU/Vulkan requirement, macOS "right-click → Open" note, building from source, regenerating API code, live tests, v2 roadmap list from spec §6.

- [ ] **Step 1:** `cargo build --release -p vpnsmgr` and `scripts/package.sh x86_64-unknown-linux-gnu 0.1.0` locally → archive exists, `tar tzf` lists the 3 files.
- [ ] **Step 2:** Commit and push; trigger `workflow_dispatch` on `release.yml`; all 6 jobs green (`gh run watch`). Fix until green.
- [ ] **Step 3:** Ask the user before pushing tag `v0.1.0` (publishes a release). After approval: tag, push, confirm release has 6 archives + `SHA256SUMS.txt`.
- [ ] **Step 4:** Commit `Release builds for all platforms`.
