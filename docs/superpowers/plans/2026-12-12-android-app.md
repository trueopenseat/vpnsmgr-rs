# Android app Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** An Android app with every page of the desktop app, on a Rust screen model.

**Architecture:** `crates/vpnsmgr-mobile` turns the core's page catalog into
plain records and steps, and exports them with UniFFI; `android/` draws them
with Jetpack Compose.

**Tech Stack:** Rust, UniFFI (proc macros), Kotlin, Jetpack Compose, Material 3, cargo-ndk, Gradle.

**Spec:** `docs/superpowers/specs/2026-12-12-android-app-design.md`

## Global Constraints

- Android 8.0 (API 26) or later; ABIs arm64-v8a, armeabi-v7a, x86_64.
- No page, field or validation logic in Kotlin.
- Texts (confirmations, errors, trust questions) are the desktop app's.
- `vpnsmgr-core` must build for Android: keyring and cryptoki behind default features.

## Review Focus

- A form submitted with errors comes back with the errors and the typed values kept.
- Two actions started at once (double tap) must not run twice.
- Rows change between loading and acting: actions use the row as loaded.
- A connection lost mid-session shows the error, not a crash.
- Very large downloads (log files) save without running out of memory on a phone.

---

### Task 1: Core builds without desktop-only parts; shared server form

**Files:** `crates/vpnsmgr-core/Cargo.toml`, `src/lib.rs`, `src/secrets.rs`,
new `src/server_form.rs` (moved from the app's `ui/app.rs`: `server_fields`,
`profile_to_form`, `form_to_profile`, plus the trust and changed-certificate
texts), app and CLI using them.

- [ ] Features `keyring` and `smartcard` (default on) gate `KeyringStore` and `smartcard`.
- [ ] `cargo test -p vpnsmgr-core --no-default-features` passes; existing app tests pass.

### Task 2: Screen model

**Files:** `crates/vpnsmgr-mobile/src/{lib.rs,model.rs,view.rs,flow.rs}`.

**Produces:** `Model` (single thread, async) with: servers (list, form, save,
delete), connect (password, trust), scopes and pages, `load`, `start_action`,
`confirm`, `submit`, `cancel`, settings save, array operations and save,
restart, dashboard, setup, certificate tool, IPsec question, About text.
Records: `ServerItem`, `FormView`, `FieldView`, `InputValue`, `PageView`,
`ActionView`, `Step`, `ScopeView`, `DashboardView`.

- [ ] Unit tests: form round trip (values in, errors out), steps for each
      action kind against the test-util mock server.
- [ ] Live test `live_mobile.rs` (ignored), mirroring `live_cli.rs`.

### Task 3: UniFFI export and threading

- [ ] `Manager` (Send + Sync) runs `Model` on its own thread; `SecretStore`
      callback interface; `uniffi-bindgen` binary.
- [ ] Kotlin bindings generate from the host library.

### Task 4: Android app

- [ ] Gradle project in `android/`, Rust built by cargo-ndk, bindings generated.
- [ ] Screens: servers, server form, trust, dashboard, page list, page,
      forms, confirmations, details, tables, file save and load, setup,
      certificate tool, About.
- [ ] Keystore-backed secret store.
- [ ] `./gradlew assembleDebug` builds an APK here.

### Task 5: CI, release, docs

- [ ] `android.yml`: build APK; emulator test against the live server.
- [ ] `release.yml`: attach `vpnsmgr-android.apk`.
- [ ] README, COVERAGE, NOTICE.
