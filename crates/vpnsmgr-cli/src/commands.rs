//! The commands, each built on the page catalog in `vpnsmgr-core`.

use crate::connect::{ask_password, confirm, connect, find_saved};
use crate::names::{self, fill, find_row, norm, pick, slug};
use crate::table::{pairs, table};
use crate::{Cli, Command, ServersCmd};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use vpnsmgr_core::backup;
use vpnsmgr_core::config::{Profiles, ServerProfile};
use vpnsmgr_core::secrets::KeyringStore;
use vpnsmgr_core::session::{ServerKind, Session};
use vpnsmgr_core::spec::{self, Action, Ctx, Field, FieldKind, Input, Page};
use vpnsmgr_core::{checks, connect_flow, ops, pages, setup};

pub async fn run(cli: &Cli, rt: tokio::runtime::Handle) -> Result<(), String> {
    if let Command::Servers { action } = &cli.command {
        return servers(cli, action.as_ref().unwrap_or(&ServersCmd::List));
    }
    if let Command::Fields { page, action } = &cli.command
        && norm(page) == "setup"
        && action.is_none()
    {
        print!("{}", describe_fields(&setup::fields(false)));
        return Ok(());
    }
    let s = connect(cli, rt).await?;
    let (ctx, catalog) = scope(cli, &s);
    let c = &s.client;
    match &cli.command {
        Command::Servers { .. } => unreachable!(),
        Command::Pages => {
            let rows: Vec<Vec<String>> = catalog
                .iter()
                .map(|(name, p)| {
                    let kind = match p {
                        Page::List(_) => "list",
                        Page::Settings(p) if p.set.is_some() => "settings",
                        Page::Settings(_) => "read-only",
                        Page::Array(_) => "items",
                    };
                    vec![slug(name), kind.into(), p.title().into()]
                })
                .collect();
            print!("{}", table(&["Page", "Kind", "Title"], &rows));
            Ok(())
        }
        Command::Fields { page, action } => {
            let (_, p) = find_page(&catalog, page)?;
            match (p, action) {
                (Page::Settings(p), None) => print!("{}", describe_fields(&p.fields)),
                (Page::Array(p), None) => print!("{}", describe_fields(&p.item_form.fields)),
                (Page::List(_), None) => print!("{}", describe_actions(p)),
                (_, Some(a)) => {
                    let a = find_action(p, a)?;
                    match action_form(a) {
                        Some(fields) => print!("{}", describe_fields(fields)),
                        None => println!("This action takes no fields."),
                    }
                }
            }
            Ok(())
        }
        Command::Show { page } => {
            let (_, p) = find_page(&catalog, page)?;
            show(cli, c, &ctx, p).await
        }
        Command::Set { page, values } => {
            let (_, p) = find_page(&catalog, page)?;
            let Page::Settings(p) = p else {
                return Err(format!(
                    "{} is not a settings page; use `do` to run its actions",
                    p.title()
                ));
            };
            let Some(set) = p.set else {
                return Err(format!("{} is read-only", p.title));
            };
            let params = (p.params)(&ctx, &Value::Null);
            let obj = spec::merge(ops::call(c, p.get, &params).await?, &params);
            let value = spec::merge(fill(&p.fields, &obj, values, true)?, &params);
            if let Some(msg) = p.validate.and_then(|f| f(&value)) {
                return Err(msg.into());
            }
            if let Some(q) = p.confirm {
                confirm(cli, q)?;
            }
            ops::call(c, set, &value).await?;
            eprintln!("Saved.");
            Ok(())
        }
        Command::Do {
            page,
            action,
            row,
            out,
            values,
        } => {
            let (_, p) = find_page(&catalog, page)?;
            if let Page::Array(a) = p {
                return array_action(cli, c, &ctx, a, action, row.as_deref(), values).await;
            }
            let a = find_action(p, action)?;
            let row = match (a.needs_row(), row) {
                (false, _) => Value::Null,
                (true, None) => {
                    return Err(format!("\"{}\" acts on a row: add --row", a.label()));
                }
                (true, Some(typed)) => {
                    let Page::List(lp) = p else { unreachable!() };
                    let rows = list_rows(c, &ctx, lp).await?;
                    find_row(&rows, &lp.columns, typed)?.clone()
                }
            };
            run_action(cli, c, &ctx, a, &row, out.as_deref(), values).await
        }
        Command::Setup { values } => {
            let bridge = s.kind == ServerKind::Bridge;
            let fields = setup::fields(bridge);
            let v = fill(&fields, &setup::defaults(bridge), values, false)?;
            let hubs: Vec<String> =
                ops::rows(&ops::call(c, "EnumHub", &json!({})).await?, "HubList")
                    .iter()
                    .map(|h| spec::get_str(h, "HubName_str"))
                    .collect();
            let steps = setup::plan(&v, &hubs, bridge)?;
            let list: String = steps.iter().map(|s| format!("  - {}\n", s.label)).collect();
            confirm(
                cli,
                &format!("These changes will be made, in this order:\n{list}Apply them?"),
            )?;
            for st in &steps {
                ops::call(c, st.method, &st.params)
                    .await
                    .map_err(|e| format!("{}: {e}", st.label))?;
                eprintln!("done: {}", st.label);
            }
            Ok(())
        }
        Command::Call { method, params } => {
            let params: Value = match params {
                Some(t) => serde_json::from_str(t).map_err(|e| format!("parameters: {e}"))?,
                None => json!({}),
            };
            let r = ops::call(c, method, &params).await?;
            println!("{}", serde_json::to_string_pretty(&r).unwrap());
            Ok(())
        }
    }
}

/// The context and pages `--hub`, `--l3` or neither selects, as the app's
/// sidebar shows them for this server.
pub fn scope(cli: &Cli, s: &Session) -> (Ctx, Vec<(&'static str, Page)>) {
    let has = |c: &str| s.caps.has(c);
    let base = Ctx {
        hub: None,
        in_vm: s.caps.has("b_is_in_vm"),
        local: checks::is_local(&s.profile.host),
    };
    let hub = cli.hub.clone().or_else(|| s.hub_admin().map(String::from));
    if let Some(l3) = &cli.l3 {
        (
            Ctx {
                hub: Some(l3.clone()),
                ..base
            },
            pages::l3_switch_pages(),
        )
    } else if let Some(hub) = hub {
        (
            Ctx {
                hub: Some(hub),
                ..base
            },
            pages::hub_pages(s.kind, &has),
        )
    } else {
        (base, pages::server_pages(s.kind, false, &has))
    }
}

fn find_page<'a>(
    catalog: &'a [(&'static str, Page)],
    typed: &str,
) -> Result<&'a (&'static str, Page), String> {
    pick(catalog, |(n, _)| n.to_string(), typed, "page")
}

fn page_actions(p: &Page) -> &[Action] {
    match p {
        Page::List(p) => &p.actions,
        Page::Settings(p) => &p.actions,
        Page::Array(_) => &[],
    }
}

fn find_action<'a>(p: &'a Page, typed: &str) -> Result<&'a Action, String> {
    let actions: Vec<&Action> = page_actions(p)
        .iter()
        .filter(|a| !matches!(a, Action::Open { .. }))
        .collect();
    if actions.is_empty() {
        return Err(format!("{} has no actions", p.title()));
    }
    pick(
        &actions,
        |a| a.label().trim_end_matches('…').to_string(),
        typed,
        "action",
    )
    .copied()
}

/// The fields an action asks for, if it asks.
fn action_form(a: &Action) -> Option<&[Field]> {
    match a {
        Action::Form { form, .. } | Action::Edit { form, .. } => Some(&form.fields),
        Action::Export { form: Some(f), .. } => Some(&f.fields),
        _ => None,
    }
}

fn describe_actions(p: &Page) -> String {
    let rows: Vec<Vec<String>> = page_actions(p)
        .iter()
        .filter(|a| !matches!(a, Action::Open { .. }))
        .map(|a| {
            vec![
                slug(a.label()),
                if a.needs_row() { "--row" } else { "" }.into(),
                if action_form(a).is_some() {
                    "FIELD=VALUE"
                } else {
                    ""
                }
                .into(),
                a.methods().join(", "),
            ]
        })
        .collect();
    table(&["Action", "Row", "Fields", "Calls"], &rows)
}

fn describe_fields(fields: &[Field]) -> String {
    let rows: Vec<Vec<String>> = names::settable(fields)
        .map(|(_, f)| {
            let kind = match &f.kind {
                FieldKind::Bool => "yes/no".to_string(),
                FieldKind::Int { min, max } => format!("{min}-{max}"),
                FieldKind::Choice(o) => o
                    .iter()
                    .map(|(n, l)| format!("{n}={l}"))
                    .collect::<Vec<_>>()
                    .join(", "),
                FieldKind::File => "@file".into(),
                FieldKind::Password => "password".into(),
                FieldKind::Date => "YYYY-MM-DD [HH:MM]".into(),
                FieldKind::U32List => "n, n, ...".into(),
                FieldKind::TextBin | FieldKind::Multiline => "text or @file".into(),
                _ => "text".into(),
            };
            let mut label = f.label.to_string();
            if f.required {
                label.push_str(" (required)");
            }
            if let Some(h) = f.help {
                label.push_str(" - ");
                label.push_str(h);
            }
            vec![names::field_name(f), kind, label]
        })
        .collect();
    table(&["Field", "Value", "Meaning"], &rows)
}

async fn list_rows(
    c: &softether_api::Client,
    ctx: &Ctx,
    p: &spec::ListPage,
) -> Result<Vec<Value>, String> {
    let r = ops::call(c, p.method, &(p.params)(ctx, &Value::Null)).await?;
    Ok(ops::rows(&r, p.rows)
        .into_iter()
        .filter(|r| p.keep.is_none_or(|k| k(ctx, r)))
        .collect())
}

fn print_rows(cli: &Cli, columns: &[spec::Column], rows: &[Value]) {
    if cli.json {
        println!("{}", serde_json::to_string_pretty(rows).unwrap());
        return;
    }
    let headers: Vec<&str> = columns.iter().map(|c| c.header).collect();
    let cells: Vec<Vec<String>> = rows
        .iter()
        .map(|r| columns.iter().map(|c| (c.cell)(r)).collect())
        .collect();
    print!("{}", table(&headers, &cells));
}

/// A field's value as the app shows it.
fn shown(f: &Field, obj: &Value) -> String {
    match (spec::initial(f, obj), &f.kind) {
        (Input::Bool(b), _) => if b { "yes" } else { "no" }.into(),
        (Input::Choice(v), FieldKind::Choice(o)) => spec::choice_label(o, v),
        (_, FieldKind::Password) => String::new(),
        (_, FieldKind::File) => format!("({} bytes)", spec::get_bin(obj, f.key).len()),
        (Input::Text(t), _) => t,
        (Input::Choice(v), _) => v.to_string(),
    }
}

async fn show(cli: &Cli, c: &softether_api::Client, ctx: &Ctx, p: &Page) -> Result<(), String> {
    match p {
        Page::List(p) => {
            if let Some(n) = &p.notice
                && let Ok(r) = ops::call(c, n.method, &json!({})).await
                && let Some(v) = (n.text)(ctx, &r)
            {
                eprintln!("Note: {}", v.text);
            }
            let rows = list_rows(c, ctx, p).await?;
            print_rows(cli, &p.columns, &rows);
        }
        Page::Settings(p) => {
            let params = (p.params)(ctx, &Value::Null);
            let obj = spec::merge(ops::call(c, p.get, &params).await?, &params);
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&obj).unwrap());
                return Ok(());
            }
            let mut items = vec![];
            let mut out = String::new();
            for f in p.fields.iter().filter(|f| f.applies_to(&obj)) {
                if f.kind == FieldKind::Section {
                    out += &pairs(&items);
                    items.clear();
                    out += &format!("\n{}\n", f.label);
                    continue;
                }
                items.push((
                    format!("{} ({})", f.label, names::field_name(f)),
                    shown(f, &obj),
                ));
            }
            out += &pairs(&items);
            print!("{}", out.trim_start_matches('\n'));
        }
        Page::Array(p) => {
            let r = ops::call(c, p.get, &(p.params)(ctx, &Value::Null)).await?;
            let items = ops::rows(&r, p.array);
            print_rows(cli, &p.columns, &items);
        }
    }
    Ok(())
}

/// Writes files under `out` (a folder) or as `out` (one file), never over
/// an existing file without --yes.
fn save_files(cli: &Cli, out: Option<&Path>, files: &[(String, Vec<u8>)]) -> Result<(), String> {
    for (name, data) in files {
        let path: PathBuf = match out {
            Some(o) if files.len() == 1 && !o.is_dir() => o.to_path_buf(),
            Some(o) => o.join(name),
            None => PathBuf::from(name),
        };
        if path.exists() && !cli.yes {
            return Err(format!(
                "{} exists; pass --yes to replace it",
                path.display()
            ));
        }
        std::fs::write(&path, data).map_err(|e| format!("{}: {e}", path.display()))?;
        eprintln!("Saved {} ({} bytes)", path.display(), data.len());
    }
    Ok(())
}

async fn send_form(
    cli: &Cli,
    c: &softether_api::Client,
    ctx: &Ctx,
    method: &str,
    form: &spec::Form,
    value: Value,
) -> Result<Value, String> {
    if let Some(q) = form.confirm.and_then(|f| f(ctx, &value)) {
        confirm(cli, &q)?;
    }
    let value = match form.prepare {
        Some(prepare) => prepare(&value)?,
        None => value,
    };
    ops::call(c, method, &value).await
}

fn report(cli: &Cli, label: &str, r: &Value) {
    if cli.json {
        println!("{}", serde_json::to_string_pretty(r).unwrap());
    } else {
        eprintln!("{}: done", label.trim_end_matches('…'));
    }
}

async fn run_action(
    cli: &Cli,
    c: &softether_api::Client,
    ctx: &Ctx,
    a: &Action,
    row: &Value,
    out: Option<&Path>,
    values: &[String],
) -> Result<(), String> {
    let no_values = || {
        if values.is_empty() {
            Ok(())
        } else {
            Err(format!("\"{}\" takes no FIELD=VALUE", a.label()))
        }
    };
    match a {
        Action::Form {
            label,
            method,
            form,
            base,
            ..
        } => {
            let value = fill(&form.fields, &base(ctx, row), values, false)?;
            let r = send_form(cli, c, ctx, method, form, value).await?;
            report(cli, label, &r);
        }
        Action::Edit {
            label,
            get,
            set,
            form,
            key,
        } => {
            let params = key(ctx, row);
            let obj = spec::merge(
                form.with_defaults(ops::call(c, get, &params).await?),
                &params,
            );
            if values.is_empty() {
                // Nothing to change: show what the form would edit.
                let items: Vec<(String, String)> = names::settable(&form.fields)
                    .filter(|(_, f)| f.applies_to(&obj))
                    .map(|(_, f)| {
                        (
                            format!("{} ({})", f.label, names::field_name(f)),
                            shown(f, &obj),
                        )
                    })
                    .collect();
                print!("{}", pairs(&items));
                return Ok(());
            }
            let value = fill(&form.fields, &obj, values, true)?;
            let r = send_form(cli, c, ctx, set, form, value).await?;
            report(cli, label, &r);
        }
        Action::Delete {
            label,
            method,
            key,
            confirm: q,
        } => {
            no_values()?;
            confirm(cli, q)?;
            let r = ops::call(c, method, &key(ctx, row)).await?;
            report(cli, label, &r);
        }
        Action::Call {
            label,
            method,
            params,
            confirm: q,
            ..
        } => {
            no_values()?;
            if let Some(q) = q {
                confirm(cli, q)?;
            }
            let r = ops::call(c, method, &params(ctx, row)).await?;
            report(cli, label, &r);
        }
        Action::Details { method, key, .. } => {
            no_values()?;
            let r = ops::call(c, method, &key(ctx, row)).await?;
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&r).unwrap());
            } else {
                print!("{}", pairs(&ops::details(&r)));
            }
        }
        Action::SaveFile {
            method,
            params,
            bin_key,
            file_name,
            chunked,
            ..
        } => {
            no_values()?;
            let p = params(ctx, row);
            let data = if *chunked {
                ops::read_chunked(c, method, &p, bin_key).await?
            } else {
                ops::read_bin(c, method, &p, bin_key).await?
            };
            if data.is_empty() {
                return Err("the server returned an empty file".into());
            }
            save_files(cli, out, &[(file_name(row), data)])?;
        }
        Action::Export {
            method,
            params,
            form,
            build,
            ..
        } => {
            let values = match form {
                Some(f) => fill(&f.fields, &json!({}), values, false)?,
                None => {
                    no_values()?;
                    json!({})
                }
            };
            let r = ops::call(c, method, &params(ctx, row)).await?;
            save_files(cli, out, &build(&r, &values)?)?;
        }
        Action::Related {
            method,
            params,
            rows,
            columns,
            keep,
            ..
        } => {
            no_values()?;
            let r = ops::call(c, method, &params(ctx, row)).await?;
            print_rows(cli, &columns(), &spec::related_rows(&r, rows, row, *keep));
        }
        Action::Open { .. } => unreachable!("filtered out by find_action"),
    }
    Ok(())
}

/// Items of an array page (access lists, IP access control, admin options):
/// `add`, `edit --row`, `delete --row`, written back as the app's Save does,
/// or one at a time where the server has a call for that.
async fn array_action(
    cli: &Cli,
    c: &softether_api::Client,
    ctx: &Ctx,
    p: &spec::ArrayPage,
    action: &str,
    row: Option<&str>,
    values: &[String],
) -> Result<(), String> {
    let ops_list = ["add", "edit", "delete"];
    let op = *pick(&ops_list, |s| s.to_string(), action, "action")?;
    let params = (p.params)(ctx, &Value::Null);
    let base = spec::merge(ops::call(c, p.get, &params).await?, &params);
    let mut items = ops::rows(&base, p.array);
    let index = match row {
        Some(t) => {
            let found = find_row(&items, &p.columns, t)?;
            items.iter().position(|i| std::ptr::eq(i, found))
        }
        None => None,
    };
    if op != "add" && index.is_none() {
        return Err(format!("{op} needs --row"));
    }
    if (op == "add" || op == "delete") && !p.can_add_delete {
        return Err(format!("{} has a fixed set of items: use edit", p.title));
    }
    match op {
        "add" => {
            let item = fill(&p.item_form.fields, &p.new_item, values, false)?;
            if let Some((method, key)) = p.add_now {
                ops::call(c, method, &ctx.hub_params(json!({ key: [item] }))).await?;
                eprintln!("Added.");
                return Ok(());
            }
            items.push(item);
        }
        "edit" => {
            let i = index.unwrap();
            items[i] = fill(&p.item_form.fields, &items[i], values, true)?;
        }
        _ => {
            if !values.is_empty() {
                return Err("delete takes no FIELD=VALUE".into());
            }
            let i = index.unwrap();
            confirm(cli, "Delete this item?")?;
            if let Some((method, id)) = p.delete_now {
                let key = items[i].get(id).cloned().unwrap_or_default();
                ops::call(c, method, &ctx.hub_params(json!({ id: key }))).await?;
                eprintln!("Deleted.");
                return Ok(());
            }
            items.remove(i);
        }
    }
    ops::call(c, p.set, &ops::with_array(&base, p.array, &items)).await?;
    eprintln!("Saved.");
    Ok(())
}

fn servers(cli: &Cli, cmd: &ServersCmd) -> Result<(), String> {
    let path = Profiles::default_path();
    let mut profiles = Profiles::load(&path).unwrap_or_default();
    let save = |p: &Profiles| {
        p.save(&path)
            .map_err(|e| format!("{}: {e}", path.display()))
    };
    match cmd {
        ServersCmd::List => {
            if cli.json {
                let v: Vec<Value> = profiles
                    .servers
                    .iter()
                    .map(|p| {
                        json!({"name": p.name, "host": p.host, "port": p.port,
                               "login_hub": p.hub, "certificate": p.pinned_fingerprint})
                    })
                    .collect();
                println!("{}", serde_json::to_string_pretty(&v).unwrap());
                return Ok(());
            }
            let rows: Vec<Vec<String>> = profiles
                .servers
                .iter()
                .map(|p| {
                    vec![
                        p.name.clone(),
                        format!("{}:{}", p.host, p.port),
                        p.hub.clone().unwrap_or_default(),
                        if p.save_password { "saved" } else { "" }.into(),
                    ]
                })
                .collect();
            print!(
                "{}",
                table(&["Name", "Address", "Hub admin of", "Password"], &rows)
            );
            Ok(())
        }
        ServersCmd::Add {
            name,
            host,
            port,
            login_hub,
            save_password,
        } => {
            if profiles.servers.iter().any(|p| norm(&p.name) == norm(name)) {
                return Err(format!("a server named \"{name}\" is already saved"));
            }
            let mut p = ServerProfile::new(host.clone());
            p.name = name.clone();
            p.port = *port;
            p.hub = login_hub.clone();
            p.save_password = *save_password;
            if *save_password {
                let pw = ask_password(name)?;
                if let Some(w) = connect_flow::remember_password(&p, &pw, &KeyringStore) {
                    eprintln!("{w}");
                }
            }
            profiles.upsert(p);
            save(&profiles)?;
            eprintln!("Saved {name}.");
            Ok(())
        }
        ServersCmd::Remove { name } => {
            let p = find_saved(&profiles, name)?.clone();
            confirm(cli, &format!("Remove {} ({}:{})?", p.name, p.host, p.port))?;
            connect_flow::forget_secrets(&p, &KeyringStore);
            profiles.remove(p.id);
            save(&profiles)?;
            eprintln!("Removed {}.", p.name);
            Ok(())
        }
        ServersCmd::Export {
            file,
            no_file_password,
        } => {
            let password = if *no_file_password {
                confirm(
                    cli,
                    "The file will hold every server's password in plain text. Write it?",
                )?;
                None
            } else {
                Some(file_password(true)?)
            };
            let entries = backup::entries(&profiles.servers, &KeyringStore);
            let data = backup::encode(&entries, password.as_deref())?;
            std::fs::write(file, data).map_err(|e| format!("{}: {e}", file.display()))?;
            eprintln!("Saved {} servers to {}.", entries.len(), file.display());
            Ok(())
        }
        ServersCmd::Import { file } => {
            let data = std::fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
            let password = if backup::is_encrypted(&data) {
                Some(file_password(false)?)
            } else {
                None
            };
            let entries = backup::decode(&data, password.as_deref()).map_err(|e| e.to_string())?;
            let r = backup::import(&mut profiles, entries, &KeyringStore);
            save(&profiles)?;
            eprintln!("{}", r.message());
            Ok(())
        }
    }
}

/// The server list file's password: VPNSMGR_FILE_PASSWORD, else a prompt
/// (twice for a new file).
fn file_password(new: bool) -> Result<String, String> {
    use std::io::IsTerminal;
    if let Ok(p) = std::env::var("VPNSMGR_FILE_PASSWORD")
        && !p.is_empty()
    {
        return Ok(p);
    }
    if !std::io::stdin().is_terminal() {
        return Err("set VPNSMGR_FILE_PASSWORD (not a terminal to ask on)".into());
    }
    let p = rpassword::prompt_password("File password: ").map_err(|e| e.to_string())?;
    if p.is_empty() {
        return Err(
            "no file password given (use --no-file-password to write it unencrypted)".into(),
        );
    }
    if new && rpassword::prompt_password("Repeat it: ").map_err(|e| e.to_string())? != p {
        return Err("the two passwords are not the same".into());
    }
    Ok(p)
}
