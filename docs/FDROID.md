# F-Droid readiness

Researched 2026-12-14 against the
[F-Droid inclusion policy](https://f-droid.org/docs/Inclusion_Policy/),
[quick start guide](https://f-droid.org/docs/Submitting_to_F-Droid_Quick_Start_Guide/),
[build metadata reference](https://f-droid.org/docs/Build_Metadata_Reference/),
[anti-features](https://f-droid.org/docs/Anti-Features/) and
[reproducible builds](https://f-droid.org/docs/Reproducible_Builds/) docs.

## Verdict

**Eligible in principle, not submittable as-is.** Blockers 1, 3 and 4
below were fixed/decided on 2026-12-14 (see status notes); the six-month
rule and packaging work remain. The license (Apache-2.0 +
NOTICE), dependencies (Compose/AndroidX/Kotlin/JNA/UniFFI, permissive Cargo
graph, no Play Services/Firebase/ads/trackers), and behaviour (only the
`INTERNET` permission, `allowBackup=false`, connects to the user's own
self-hostable server — not `NonFreeNet`/`TetheredNet`) are clean. The work
is packaging plus three substantive issues below.

## Blockers

### High

1. ~~**Default-on update check leaks the server hostname.**~~ **Fixed
   2026-12-14:** the check is opt-in on all platforms, off by default, the
   toggle wording names the hostname disclosure, and configs written while
   it defaulted on do not count as consent (the serialized key changed to
   `check_updates_opt_in`). No `Tracking`/`NonFreeNet` anti-feature needed.
   `crates/vpnsmgr-core/src/updates.rs` defaults `check_updates` to on, and
   `crates/softether-api/src/update.rs` queries
   `update-check.softether-network.net` with
   `software=vpnserver@<user's server hostname>`. F-Droid's `Tracking`
   anti-feature explicitly includes "checking for updates without your
   knowledge or permission", and undisclosed anti-features are a rejection
   reason; `Tracking` apps are also hidden by default in the client.
   Fix: make the update check opt-in / default-off on Android (or prompt on
   first run). If kept as-is, `Tracking` + `NonFreeNet` must be declared.
2. **Six-month rule.** F-Droid policy wants at least six months of public
   development (exceptions: proven users, author already on F-Droid, event
   app). This repo's releases are days old, so expect "come back later"
   unless user evidence can be shown. An RFP issue can still start the
   conversation; IzzyOnDroid or a self-hosted repo can bridge the gap.
3. ~~**Dynamic version info breaks auto-update.**~~ **Fixed 2026-12-14:**
   literal `versionName = "0.1.3"` / `versionCode = 103` in
   `android/app/build.gradle.kts`, workspace version aligned, release
   workflow fails when the tag does not match the literal. See
   "Releasing" below. `versionName`/`versionCode`
   are computed from `-PappVersion` in `android/app/build.gradle.kts`;
   `fdroid checkupdates` only regex-extracts from files and never runs
   Gradle. Fix: literal `versionName`/`versionCode` in source, bumped each
   release, tagged `vX.Y.Z` on that commit (current scheme: 0.1.2 →
   versionCode 102, monotonic). Align the stale workspace version (0.1.0).
4. ~~**Signing decision is irreversible in practice**~~ — **decided
   2026-12-14**, see "Signing decision" below.

### Medium

- **Rust build on F-Droid's buildserver.** No `rust: yes` switch; recipes
  install Rust via the `rustup` srclib in `prebuild`, then
  `cargo install --locked --version <pin> cargo-ndk` and the three Android
  targets. Well-trodden (RustDesk, Delta Chat, UniFFI apps), but needs a
  tested recipe:
  - Gradle `Exec` tasks call bare `cargo`; use a manual `build:` script
    that sources `$HOME/.cargo/env` and runs Gradle itself (with `output:`),
    or symlink cargo into `/usr/local/bin` in `sudo:`.
  - UniFFI bindgen does a host `cargo build` + `cargo run` — needs a host
    linker (`build-essential` via `sudo:`).
  - ~~Add `--locked` to cargo invocations~~ — done 2026-12-14.
  - `rust-toolchain.toml` requests rustfmt+clippy: kept, because CI runs
    `cargo fmt --check` and clippy; the F-Droid recipe's
    `rustup-init --profile minimal` overrides components anyway.
  - ~~Pin cargo-ndk~~ — pinned to 4.1.2 in CI; use the same in the recipe.
  - ~~Pin the NDK~~ — r28c (`28.2.13676358`) in Gradle `ndkVersion` and CI;
    use `ndk: r28c` in the recipe.
  - AGP 8.7.3 + Gradle 8.14.3 + Kotlin 2.0.21 + JDK 17 vs the current
    buildserver (Debian trixie, JDK 21/25): bump AGP/Gradle/Kotlin/Compose
    or have the recipe select JDK 17. Test in the buildserver container.
- ~~**Debug-signing fallback.**~~ Fixed 2026-12-14: without keystore env
  vars the release APK is unsigned; CI with secrets still signs.
- **Trademark / name.** "SoftEther Server Manager" is also the official
  manager's name; Apache-2.0 §6 grants no trademark rights. The
  README/NOTICE disclaimer must be prominent in the store listing (first
  lines of `full_description.txt`) and ideally in-app; a reviewer may ask
  for e.g. "SoftEther Server Manager (unofficial)" as the listing title.
  Verify the launcher icon is not the official SoftEther logo. Bundled
  SoftEther icons/pictures are Apache-2.0 with attribution — fine.
- **No fastlane metadata** — required in practice before inclusion.

## Signing decision (2026-12-14)

**Keep the developer signing key as the app's identity.** The existing CI
secrets (`ANDROID_KEYSTORE_*`) sign every GitHub release APK, and that
signature is what installed apps update against. Official F-Droid
inclusion, when it comes, will target **reproducible builds**
(`Binaries:` + `AllowedAPKSigningKeys:`) so F-Droid ships the
same-signature APK and cross-updates keep working; F-Droid-signed is only
a fallback if reproducibility does not converge, with a README warning
about reinstalling. The project's own F-Droid repository (bridging the
six-month rule) will be signed with a dedicated repository key — that key
signs the repo index, while the APKs inside keep the developer signature,
so updates from the own repo and from GitHub releases are interchangeable.

Cheap reproducibility steps landed with this decision: unsigned fallback
instead of debug-signing, `--locked` cargo invocations, cargo-ndk 4.1.2
and NDK r28c pinned in Gradle (CI workflow pin pending `workflow`
scope), `dependenciesInfo` excluded from the APK. Still open:
path remapping, `SOURCE_DATE_EPOCH`, and a reference build in the
F-Droid buildserver container to prove byte-identity.

## Releasing

1. Bump the literals together: `versionName`/`versionCode` in
   `android/app/build.gradle.kts` (versionCode = major*10000 + minor*100
   + patch, always increasing), `version` in the workspace `Cargo.toml`,
   and the workspace package versions in `Cargo.lock` (`cargo update
   --workspace` or edit the six entries).
2. Commit, then tag that commit `vX.Y.Z` matching `versionName` exactly.
   The release workflow checks the tag against the literal and fails on
   mismatch; it no longer computes the version from the tag.
3. Publish the GitHub release from the tag as before; the APK asset name
   stays `vpnsmgr-<version>-android.apk` for the fdroiddata `Binaries:`
   pattern.

## Signing background: F-Droid-signed vs reproducible developer-signed

- **Default:** F-Droid builds from source and signs with its own per-app
  key. Simple, but the F-Droid APK and the GitHub APK then have different
  signatures: **no cross-updates either way**, and moving between them
  means uninstalling first, losing saved servers (`allowBackup=false`).
- **Reproducible developer-signed:** add `Binaries:` (the GitHub release
  APK URL pattern) and `AllowedAPKSigningKeys:` (SHA-256 of the signing
  cert). F-Droid rebuilds and publishes the developer APK only if it is
  byte-identical apart from signature; cross-updates then work. Cost:
  bit-for-bit reproducibility of a 3-ABI Rust build — pin Rust, cargo-ndk,
  NDK, JDK, AGP/Gradle, build-tools; build the reference APK in the
  F-Droid buildserver container; `dependenciesInfo { includeInApk = false }`;
  `--remap-path-prefix`; `SOURCE_DATE_EPOCH`. Already helpful:
  `strip = true`, `codegen-units = 1`, thin LTO.

F-Droid encourages new apps to attempt reproducible builds because switching
later forces reinstalls. We already have an established signing key and
GitHub users, so a timeboxed attempt is worth it; fall back to F-Droid-signed
with a clear README warning if it does not converge.

## In-repo changes needed first

1. ~~Update check opt-in/default-off~~ — done 2026-12-14, all platforms.
2. ~~Literal versionName/versionCode~~ — done (0.1.3 / 103).
3. ~~Unsigned release build when no keystore env~~ — done.
4. ~~Pin NDK and cargo-ndk; `--locked`~~ — done in Gradle; CI workflow
   pins prepared but unpushed (token lacks `workflow` scope);
   still consider AGP/Gradle/Kotlin bump for JDK 21.
5. Reproducible: `dependenciesInfo` off (done); path remapping and
   reference build in the buildserver container still open.
6. Fastlane metadata at repo root:
   `fastlane/metadata/android/en-US/` with `title.txt` (≤50 chars),
   `short_description.txt` (≤80, no trailing dot), `full_description.txt`
   (≤4000, disclaimer + "requires your own SoftEther server" up front),
   `images/icon.png` (512×512), `images/phoneScreenshots/1.png…` (reuse
   `docs/screenshots/android-*.png`), `changelogs/<versionCode>.txt`.
   Metadata is only re-read at a tagged release.
7. Tag a fresh release containing all of the above; submit against that
   commit.

## Draft fdroiddata metadata

`metadata/io.github.trueopenseat.vpnsmgr.yml` in fdroiddata (fill in commit
hash, cargo-ndk pin, rustup srclib version, signing-key hash if
reproducible):

```yaml
Categories:
  - Connectivity
  - System
License: Apache-2.0
AuthorName: trueopenseat
SourceCode: https://github.com/trueopenseat/vpnsmgr-rs
IssueTracker: https://github.com/trueopenseat/vpnsmgr-rs/issues
Changelog: https://github.com/trueopenseat/vpnsmgr-rs/releases

RepoType: git
Repo: https://github.com/trueopenseat/vpnsmgr-rs.git
# Only for reproducible developer-signed builds:
Binaries: https://github.com/trueopenseat/vpnsmgr-rs/releases/download/v%v/vpnsmgr-%v-android.apk

Builds:
  - versionName: 0.1.3
    versionCode: 103
    commit: <full commit hash of tag v0.1.3>
    subdir: android
    sudo:
      - apt-get update
      - apt-get install -y build-essential pkg-config
    srclibs:
      - rustup@<current srclib version>
    prebuild:
      - $$rustup$$/rustup-init.sh -y --profile minimal --default-toolchain 1.100
        --target aarch64-linux-android,armv7-linux-androideabi,x86_64-linux-android
      - source $HOME/.cargo/env
      - cargo install --locked --version <pin> cargo-ndk
      - cd .. && cargo fetch --locked
    build:
      - source $HOME/.cargo/env
      - export ANDROID_NDK_HOME=$$NDK$$
      - gradle assembleRelease
    output: app/build/outputs/apk/release/app-release-unsigned.apk
    ndk: r28c

AllowedAPKSigningKeys: <sha256 cert fingerprint, only with Binaries>

AutoUpdateMode: Version
UpdateCheckMode: Tags ^v[0-9.]+$
UpdateCheckData: android/app/build.gradle.kts|versionCode = (\d+)|.|versionName = "(.+)"
CurrentVersion: 0.1.3
CurrentVersionCode: 103
```

## Submission steps

1. Land the in-repo changes, tag a release, publish the GitHub APK.
2. Open an RFP issue at gitlab.com/fdroid/rfp, proactively disclosing the
   update-check fix, trademark disclaimer, and Rust build; this also
   surfaces the six-month question early.
3. Fork fdroiddata, add the metadata on a branch named after the app id,
   test with `fdroid build` in the buildserver container and/or fdroiddata
   CI on the fork; iterate on the recipe.
4. Open the MR to fdroiddata (`New App: io.github.trueopenseat.vpnsmgr`).
   Expect questions on the update check, name/trademark, native-code
   provenance, and JNA prebuilts.
5. After merge, the buildserver builds and signs; typically 24–48 h until
   the app appears in the repo.
6. Thereafter: bump version literals + changelog, tag, publish the GitHub
   release; `checkupdates` auto-creates the new build block. Keep
   toolchain pins in CI and recipe in sync (Rust/NDK/cargo-ndk bumps need
   recipe MRs).

Nothing has been submitted to F-Droid; this document is the preparation.
