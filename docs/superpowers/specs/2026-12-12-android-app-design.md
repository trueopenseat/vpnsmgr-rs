# Android app — design

## Intent

Manage SoftEther VPN servers from an Android phone with the same pages,
actions, confirmations and warnings as the desktop app. Most likely use:
checking on and fixing servers when away from a desk. The user picked the
full app (every page of the desktop app) over an on-the-go subset.

## Goals

- Every page and action of the page catalog (`vpnsmgr-core::pages`: server,
  hub and layer-3 switch pages) works on Android, as on the desktop.
- The screens outside the catalog that the desktop app has: saved servers
  (add, edit, delete, connect, proxy settings), certificate trust, the
  dashboard (server info, status, Easy setup), the setup wizard, the
  certificate creation tool, About (with the not-affiliated notice and the
  update check).
- Passwords can be remembered, kept in Android's secure storage.
- Files (config, logs, certificates, exports) save and load through the
  Android file picker.
- An APK attached to each GitHub release; Android 8.0 (API 26) or later.

## Non-goals

- The smart card manager (PKCS#11 has no practical support on Android).
- Offering the WinPcap installer (it is read from a local Windows
  `hamcore.se2`; the notice text itself still shows).
- Google Play publishing.
- Tablet-specific layouts (it must work on tablets, as a phone layout).

## Anti-goals

- A second copy of the page catalog or of form logic in Kotlin. If a page is
  added to the core, Android gets it without Kotlin changes.
- Behaviour that differs from the desktop: the same validation messages,
  the same confirmations, the same order of steps.

## Constraints

- gpui does not run on Android, so the screens are new.
- The catalog uses `Rc` closures, so it is not `Send`: it must live on one
  thread.
- The keyring crate has no Android backend.
- This container can download the Android SDK and NDK, but has no KVM, so
  the emulator tests run only in GitHub Actions.

## Approaches

1. **Kotlin + Jetpack Compose screens, Rust screen model through UniFFI
   (picked).** A new Rust crate turns the catalog into plain data (what to
   draw) and steps (what to ask next); Kotlin draws them. Native Android look
   and behaviour (back button, file picker, keyboard, accessibility); the
   logic stays in Rust and is tested in Rust. Costs two languages and an FFI
   layer.
2. **A Rust UI toolkit that runs on Android (Slint or egui).** One language,
   but a non-native look, weak text input and accessibility, and the file
   picker and secure storage still need Java glue.
3. **Tauri 2 with a web view.** Reuses Rust behind a web UI, but every screen
   is still new (in HTML), and it adds a JavaScript stack to the project.

Picked 1: the user asked for an Android app, and only 1 behaves like one; the
screens are generic renderers either way, so the extra language is small.

## Design

### Parts

- `crates/vpnsmgr-mobile` (Rust, `cdylib` + `lib`): the screen model, exported
  with UniFFI. No Android dependencies, so it builds and is tested on Linux.
- `android/` (Gradle project, Kotlin, Jetpack Compose, Material 3): the app.
  Gradle builds the Rust library with `cargo-ndk` for `arm64-v8a`,
  `armeabi-v7a` and `x86_64`, and generates the Kotlin bindings with UniFFI.

### Screen model (Rust)

One `Manager` object. A dedicated worker thread owns the profiles, the
sessions and their catalogs; every `Manager` method sends a request to that
thread and blocks until it answers. Kotlin calls methods off the main thread.

The screen model answers with plain records Kotlin can draw without knowing
SoftEther:

- **Page view:** title, description, kind (list, settings, array), columns,
  rows as display text (plus a row id the model maps back), actions (label,
  needs a row, enabled), settings fields with current values, the notice.
- **Step:** what to do next after the user starts an action or submits a
  form. One of: ask to confirm (text, dangerous or not), show a form (fields
  with kind, label, help, options, current value, required, section),
  show details (pairs), save files (suggested names and bytes), open
  another scope (hub or layer-3 switch), show related rows, done (with a
  message and whether to reload the page), error (message).
- **Form values** come back as text per field (booleans as `true`/`false`,
  choices by value, files as bytes), and the model validates them with
  `spec::apply`, so the error messages are the desktop's.

The flow for each `Action` variant, the settings save (validate, then
confirm, then set), the array page edits (add, edit, delete, move, save, or
the `add_now`/`delete_now` calls) and `Related` follow the desktop app's
`ui/actions.rs` and `ui/page.rs`. Lookups (lists of hubs, certificates etc.
in a field) are filled by the model before it returns the form.

Saved servers use `config::Profiles` at a path Kotlin passes in (the app's
private files directory). Passwords go through a `SecretStore` the model
gets from Kotlin as a UniFFI callback interface. Kotlin stores secrets
encrypted with an AES key held in the Android Keystore.

Certificates: connecting returns a "trust this certificate?" step with the
SHA-256 fingerprint when the server's certificate is new, and an error when
it changed, exactly as the desktop app does.

### Screens (Kotlin)

- **Servers:** the saved servers; add, edit, delete; tap to connect.
- **Server:** the dashboard on top, then the server's pages as a list;
  opening a hub or layer-3 switch pushes that scope's page list.
- **Page:** list pages show rows as cards with the actions in a menu;
  settings pages are a scrolling form with Save; array pages are a list with
  add, edit, delete, move up and down, and Save.
- **Form:** a full-screen sheet built from the form record; dialogs for
  confirmations; a details sheet; the system file picker for saving and
  loading.
- Live pages refresh while visible, as on the desktop.
- **Tools:** certificate creation, About.

### Tests

- Rust unit tests for the screen model (steps, value parsing, row ids).
- A live Rust test that drives the screen model against the live test
  server, like `live_cli`: add server, trust, open pages, create a hub and
  a user, edit, delete with confirmation, save a file, setup, clean up.
- An instrumented Compose test on the Android emulator in GitHub Actions,
  against the live server on the runner (reached at `10.0.2.2`): add the
  server, trust it, open a page, create and delete a hub.
- CI builds the APK on every push.

### Shipping

- `release.yml` builds the APK and attaches `vpnsmgr-android.apk` to the
  release.
- It is signed with a release key from repository secrets when they are set;
  otherwise with a key generated in the workflow, with a note in the README
  that such builds cannot update each other.
- README, COVERAGE and NOTICE gain Android sections.

## Left to the builder

- Exact record names and fields, the UniFFI version, Gradle and AGP versions,
  the application id.
- Whether the action flow is shared with the CLI through the core or written
  once in the mobile crate (share it if it falls out naturally).
- Icons and art: reuse the desktop's assets where they fit.
