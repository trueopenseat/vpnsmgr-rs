# Split into a library, a CLI and the app

## Why
Manage SoftEther servers from scripts and over SSH, where the window can't
run, with the CLI and the app always covering the same features.

## Goals
- `vpnsmgr-core`: a library with everything that is not drawing: the page
  catalog (every screen as data), saving logic, Easy setup, certificates,
  smart cards, saved servers and passwords, hamcore reader, update check.
  No gpui dependency.
- `vpnsmgr` (app): only the screens and artwork, built on `vpnsmgr-core`.
- `vpnsmgr-cli`: a command-line tool built on `vpnsmgr-core`, whose page
  commands come from the same catalog, so it covers every screen the app has.
- Release archives ship `vpnsmgr-cli` next to the app; the live tests run
  the CLI against both CI servers.

## Non-goals
- vpncmd command names or syntax (option b, not chosen).
- The smart card manager and the stand-alone certificate tool in the CLI
  (actions on pages that create or use certificates do work).

## Approaches
- **(a) Commands from the page catalog**: chosen. Complete by construction.
- (b) vpncmd-compatible: ~200 hand-mapped commands; not chosen.
- (c) (a) then vpncmd aliases: possible later.

## The CLI
```
vpnsmgr-cli [-s NAME | --host H [--port P]] [--hub HUB | --l3 SWITCH]
            [--json] [--yes] <command>
  servers [list|add NAME HOST [--port P] [--hub H]|remove NAME]
  pages                         pages in scope (server, --hub, --l3)
  show PAGE                     list rows, settings values or array items
  set PAGE FIELD=VALUE...       change a settings page and save it
  do PAGE ACTION [--row ROW] [FIELD=VALUE...] [--out PATH]
  setup [FIELD=VALUE...]        Easy setup
  call METHOD [JSON]            raw JSON-RPC
```
- Servers and passwords are the app's: same `servers.toml` and keyring.
  The password comes from `VPNSMGR_PASSWORD`, the keyring, or a prompt.
  A new certificate is shown with its SHA-256 and pinned only with `--yes`
  or after a "yes" at the prompt.
- PAGE and ACTION are the app's names, matched case-insensitively with
  spaces or dashes (`local-bridges`, `"Local bridges"`).
- FIELD is a field's JSON key with or without its type suffix
  (`Interval_u32`, `Interval`) or its label (`interval`). `@path` loads a
  file field from a file. Bool: yes/no/true/false/1/0; choices by number or
  label.
- ROW matches the first column's text, or `KEY=VALUE` on the row's JSON.
- Output: aligned tables with the app's column headers; `--json` prints the
  server's JSON.
- Questions the app asks (deletes, restarts, warnings) are asked on a
  terminal; without one, `--yes` is required.

## Left to the builder
Crate-internal layout, the table renderer, error wording.
