# SoftEther Server Manager

A cross-platform **SoftEther Server Manager** for Windows, Linux, macOS
and Android, written in Rust with [gpui](https://gpui-kit.com) (Jetpack
Compose on Android). It manages `vpnserver` and
`vpnbridge` through the server's built-in JSON-RPC API and covers everything
the official Windows manager does: every server and virtual hub setting, Easy
setup, the certificate tool, the smart card manager and the update check.
[COVERAGE.md](COVERAGE.md) maps the official
manager's features to screens here.

> **Independent project.** vpnsmgr-rs is its own implementation of vpnsmgr,
> written from scratch in Rust. It is not related to, made or endorsed by the
> University of Tsukuba (Japan) or the SoftEther VPN Project. "SoftEther" names
> the server it manages; the icons and pictures it can show come from
> SoftEther VPN under the Apache License 2.0 (see [NOTICE](NOTICE) and
> [LICENSE](LICENSE)).

![Dashboard](docs/screenshots/dashboard.png)

| | |
|---|---|
| ![Virtual hub](docs/screenshots/hub.png) | ![Easy setup](docs/screenshots/easy-setup.png) |

On Android:

| | | | |
|---|---|---|---|
| ![Server](docs/screenshots/android-server.png) | ![Virtual hubs](docs/screenshots/android-hubs.png) | ![Choosing a virtual hub](docs/screenshots/android-choices.png) | ![Dark theme](docs/screenshots/android-dark.png) |

## Download

Builds for each release are on the
[Releases](https://github.com/trueopenseat/vpnsmgr-rs/releases) page, with a
`SHA256SUMS.txt`:

| System | File |
|---|---|
| Windows x64 | `vpnsmgr-<version>-x86_64-pc-windows-msvc.zip` |
| Windows ARM64 | `vpnsmgr-<version>-aarch64-pc-windows-msvc.zip` |
| Linux x64 | `vpnsmgr-<version>-x86_64-unknown-linux-gnu.tar.gz` |
| Linux ARM64 | `vpnsmgr-<version>-aarch64-unknown-linux-gnu.tar.gz` |
| macOS Intel | `vpnsmgr-<version>-x86_64-apple-darwin.tar.gz` |
| macOS Apple Silicon | `vpnsmgr-<version>-aarch64-apple-darwin.tar.gz` |
| Android 8.0 or newer | `vpnsmgr-<version>-android.apk` |

- **Windows:** unzip and run `vpnsmgr.exe`.
- **Linux:** unpack and run `vpnsmgr`. To get a menu entry, copy
  `org.trueopenseat.vpnsmgr.desktop` to `~/.local/share/applications/` and
  the `.png` to `~/.local/share/icons/`, with `vpnsmgr` on your `PATH`.
- **macOS:** unpack and move *SoftEther Server Manager.app* to Applications. The
  app is not notarized, so the first time, right-click it and choose
  **Open**.
- **Android:** open the `.apk` on the phone and allow installing apps
  from that source. To reach a server on your LAN, the phone must be on
  that network (or on a VPN to it).

## Requirements

- SoftEther VPN Server or Bridge **4.29 or newer** with the JSON-RPC API
  enabled. It is on by default and off only when `DisableJsonRpcWebApi` is
  `true` in the server's configuration.
- A GPU driver: Metal (macOS), DirectX 11 (Windows) or Vulkan (Linux).
  Headless VMs and some remote-desktop sessions may not provide one.
- Linux runtime libraries, present on every desktop install: the Vulkan
  loader, Wayland or X11, xkbcommon, fontconfig and freetype. File dialogs
  use xdg-desktop-portal. Without it, downloads go to your Downloads folder.
- For smart cards: the card's PKCS#11 module (on Linux and macOS usually
  OpenSC's `opensc-pkcs11.so`; on Windows the vendor's driver DLL).

## Using it

1. **New…** adds a server: host, port (443, 992, 1194 or 5555 on a default
   install), and whether you log in as the server administrator or as one
   virtual hub's administrator. A proxy (HTTP, SOCKS4, SOCKS5) can be set
   per server.
2. On the first connection the app shows the server certificate's SHA-256
   fingerprint. Compare it with the one on the server: `vpncmd` →
   `ServerCertGet`, or the official manager. Confirm, and the fingerprint is
   pinned. If the server later presents a different certificate, the app
   says so and asks again.
3. Passwords you choose to remember go to the system keychain (Windows
   Credential Manager, macOS Keychain, Secret Service on Linux), never into
   the settings file.

**Export…** (on Android: ⋮ → **Export servers…**) saves every server,
with its saved passwords, to a `.vpnsmgr` file for another phone or
computer; **Import…** adds them there. Give the file a password and it is
encrypted (Argon2id and AES-256-GCM); without one the passwords are in
plain text, and the app asks before writing it. On Android the file picker
can save straight to Google Drive or another cloud app. A forgotten file
password cannot be recovered. To back up a server's own configuration
(hubs, users, certificates), use its **Configuration file** page instead.

Update checks are **off by default**. If you turn on **Check for newer
server builds** under **About…**, then after you connect as the server
administrator the app asks the official SoftEther update service
(`update-check.softether-network.net`) whether a newer build exists, sending
that server's hostname, and shows a banner if so. With the setting off, no
such request is made.

The official manager's icons and pictures (SoftEther VPN, Apache License
2.0) are shown by default; turn them off with **Show icons and pictures** on
the connection screen or under **About…**.

Lists refresh while you look at them. Double-click a row for its main action,
for example opening a virtual hub.

## Command line

`vpnsmgr-cli` ships in the same archive. Every screen of the app is a
*page* on the command line, with the same names, fields and buttons, so it
can do whatever the app can, from scripts or over SSH. It shares the app's
saved servers and keychain passwords.

```sh
vpnsmgr-cli servers add home vpn.example.com --port 443 --save-password
vpnsmgr-cli -s home pages                       # the server's pages
vpnsmgr-cli -s home show listeners
vpnsmgr-cli -s home set keep-alive interval=60
vpnsmgr-cli -s home do hubs create hubname=VPN
vpnsmgr-cli -s home --hub VPN do users create name=alice password=secret
vpnsmgr-cli -s home --hub VPN do users edit --row alice note="Laptop"
vpnsmgr-cli -s home --hub VPN do access-list add note=web protocol=tcp destportstart=80 destportend=80
vpnsmgr-cli -s home --hub VPN show sessions --json
vpnsmgr-cli -s home do configuration-file save-to-file --out backup.config
vpnsmgr-cli -s home setup hub=VPN user=bob password=secret securenat=yes
vpnsmgr-cli -s home call GetServerInfo
vpnsmgr-cli servers export servers.vpnsmgr      # asks for a file password
vpnsmgr-cli servers import servers.vpnsmgr
```

- `fields PAGE [ACTION]` lists what `set` and `do` accept. A field is named
  by its JSON key, with or without the type suffix (`KeepConnectInterval_u32`,
  `keepconnectinterval`), one part of the key (`interval`), or its label.
  `@path` reads a file into a field.
- `--row` picks a row by its first column, or by `KEY=VALUE`.
- Deleting, restarting and other actions the app asks about are asked on a
  terminal. Scripts pass `--yes`, and without a terminal the tool refuses
  rather than wait. The same goes for trusting a new server certificate.
- The password comes from `VPNSMGR_PASSWORD`, the keychain, or a prompt.
  `VPNSMGR_CONFIG` points at another server list. `VPNSMGR_FILE_PASSWORD`
  gives the password of an exported server list.
- `--host HOST [--port P]` connects without saving a server.

## Project layout

| Crate | What it is |
|---|---|
| `crates/softether-api` | Typed async client for the SoftEther JSON-RPC API |
| `crates/vpnsmgr-core` | Everything but drawing: every screen as data (the page catalog), saving logic, Easy setup, certificates, smart cards, saved servers. No GUI dependency, usable as a library |
| `crates/vpnsmgr` | The desktop app: views and artwork on top of `vpnsmgr-core` |
| `crates/vpnsmgr-cli` | The command-line tool on top of `vpnsmgr-core` |
| `crates/vpnsmgr-mobile` | The desktop app's screens as plain data (forms, tables, dialogs), exported to Kotlin with [UniFFI](https://mozilla.github.io/uniffi-rs/) |
| `android/` | The Android app: Jetpack Compose screens that draw what `vpnsmgr-mobile` returns |

## Building from source

```sh
./scripts/linux-deps.sh     # Linux only: build dependencies (Debian/Ubuntu)
cargo build --release -p vpnsmgr -p vpnsmgr-cli
```

The toolchain version is pinned in `rust-toolchain.toml`.
`scripts/package.sh <target> <version>` builds the release archive for a
target.

### Android

Needs the Android SDK (platform 35, NDK 27 or newer), JDK 17 and
[cargo-ndk](https://github.com/bbqsrc/cargo-ndk):

```sh
rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android
cargo install cargo-ndk
cd android
ANDROID_HOME=~/Android/Sdk ANDROID_NDK_HOME=~/Android/Sdk/ndk/<version> ./gradlew assembleRelease
```

Gradle builds the Rust library for each ABI and generates the Kotlin
bindings. `-PrustTargets=arm64-v8a` builds one ABI only. The release APK is
signed with the key named by `VPNSMGR_KEYSTORE`, `VPNSMGR_KEYSTORE_PASSWORD`
and `VPNSMGR_KEY_ALIAS` (the key's password is the store's), else with the
debug key. The release workflow does the same from the repository secrets
`ANDROID_KEYSTORE_BASE64`, `ANDROID_KEYSTORE_PASSWORD` and `ANDROID_KEY_ALIAS`.
Without those secrets each release is signed with a different throwaway key,
so Android will not install it over the previous one: uninstall the old app
first (saved servers are lost). `-PappVersion=1.2.3` sets the version.

### Tests

```sh
cargo test --workspace
```

Live tests run against a real server built from upstream:

```sh
scripts/live-server.sh /tmp/se livepw 5555
VPNSMGR_LIVE_PASSWORD=livepw cargo test -p softether-api --test live -- --ignored
VPNSMGR_LIVE_PASSWORD=livepw cargo test -p vpnsmgr-core --test live_pages -- --ignored
VPNSMGR_LIVE_PASSWORD=livepw cargo test -p vpnsmgr-core --test live_setup -- --ignored --test-threads=1
VPNSMGR_LIVE_PASSWORD=livepw cargo test -p vpnsmgr-cli --test live_cli -- --ignored
VPNSMGR_LIVE_PASSWORD=livepw cargo test -p vpnsmgr-mobile --test live_mobile -- --ignored
```

The Android UI test runs the app on an emulator against the server on the
host (`10.0.2.2`):

```sh
cd android
./gradlew connectedDebugAndroidTest -PrustTargets=x86_64 \
  -Pandroid.testInstrumentationRunnerArguments.password=livepw
```

### Regenerating the API code

`crates/softether-api/src/generated/` is generated from the upstream C# client
in `developer_tools/vpnserver-jsonrpc-codegen/VpnServerRpc`:

```sh
cargo run -p codegen -- <SoftEtherVPN>/developer_tools/vpnserver-jsonrpc-codegen/VpnServerRpc \
  crates/softether-api/src/generated <upstream commit>
```

## License

Apache-2.0 ([LICENSE](LICENSE)), like SoftEther VPN. An independent
implementation, not related to the University of Tsukuba (Japan) or the
SoftEther VPN Project; attribution for the SoftEther artwork is in
[NOTICE](NOTICE).
