//! A form drawn from `spec::Field`s over a JSON object.

use crate::spec::{self, Field, FieldKind, Input};
use base64::Engine;
use gpui_kit::component::ActiveTheme;
use gpui_kit::component::button::Button;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Input as TextInput, InputState, Textarea, TextareaState};
use gpui_kit::component::select::{SearchableVec, Select, SelectState};
use gpui_kit::component::{IndexPath, h_flex, v_flex};
use gpui_kit::*;
use serde_json::Value;
use std::collections::HashMap;

type ChoiceState = SelectState<SearchableVec<SharedString>>;

enum Control {
    None,
    Text(Entity<InputState>),
    Multi(Entity<TextareaState>),
    Bool(bool),
    Choice(Entity<ChoiceState>, Vec<u32>),
    /// base64 contents and the name of the file they came from.
    File(String, Option<String>),
}

pub struct FormView {
    fields: Vec<Field>,
    controls: Vec<Control>,
    base: Value,
    editing: bool,
    errors: HashMap<usize, String>,
}

impl FormView {
    pub fn new(
        fields: Vec<Field>,
        base: Value,
        editing: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let controls = fields
            .iter()
            .map(|f| Self::control(f, &base, editing, window, cx))
            .collect();
        FormView {
            fields,
            controls,
            base,
            editing,
            errors: HashMap::new(),
        }
    }

    fn control(
        f: &Field,
        base: &Value,
        editing: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Control {
        if f.kind == FieldKind::Section || f.kind == FieldKind::ReadOnly {
            return Control::None;
        }
        match (spec::initial(f, base), &f.kind) {
            (Input::Bool(b), _) => Control::Bool(b),
            (Input::Choice(v), FieldKind::Choice(opts)) => {
                let all = spec::choice_items(opts, v);
                let items: Vec<SharedString> = all
                    .iter()
                    .map(|o| SharedString::from(o.1.clone()))
                    .collect();
                let ix = all.iter().position(|o| o.0 == v).unwrap_or(0);
                let opts: Vec<u32> = all.iter().map(|o| o.0).collect();
                let st = cx.new(|cx| {
                    ChoiceState::new(
                        SearchableVec::new(items),
                        Some(IndexPath::new(ix)),
                        window,
                        cx,
                    )
                });
                Control::Choice(st, opts)
            }
            (Input::Text(t), FieldKind::File) => Control::File(t, None),
            (Input::Text(t), FieldKind::Multiline | FieldKind::TextBin) => {
                let st = cx.new(|cx| {
                    let mut s = TextareaState::new(window, cx);
                    s.set_value(t, window, cx);
                    s
                });
                Control::Multi(st)
            }
            (Input::Text(t), kind) => {
                let password = *kind == FieldKind::Password;
                let placeholder = match kind {
                    FieldKind::Password if editing => "(unchanged)",
                    FieldKind::Date => "YYYY-MM-DD HH:MM:SS (empty = never)",
                    FieldKind::Mac => "00-AC-00-00-00-00",
                    FieldKind::Ipv4 => "0.0.0.0",
                    _ => "",
                };
                let st = cx.new(|cx| {
                    InputState::new(window, cx)
                        .masked(password)
                        .placeholder(placeholder)
                        .default_value(t)
                });
                Control::Text(st)
            }
            _ => Control::None,
        }
    }

    pub fn inputs(&self, cx: &App) -> Vec<Input> {
        self.controls
            .iter()
            .map(|c| match c {
                Control::None => Input::Text(String::new()),
                Control::Text(s) => Input::Text(s.read(cx).value().to_string()),
                Control::Multi(s) => Input::Text(s.read(cx).value().to_string()),
                Control::Bool(b) => Input::Bool(*b),
                Control::Choice(s, opts) => {
                    let ix = s.read(cx).selected_index(cx).map(|i| i.row).unwrap_or(0);
                    Input::Choice(opts.get(ix).copied().unwrap_or(0))
                }
                Control::File(b, _) => Input::Text(b.clone()),
            })
            .collect()
    }

    /// The edited object, or `None` with errors shown next to the fields.
    pub fn submit(&mut self, cx: &mut Context<Self>) -> Option<Value> {
        let inputs = self.inputs(cx);
        let r = spec::apply(&self.fields, &self.base, &inputs, self.editing);
        self.errors.clear();
        let out = match r {
            Ok(v) => Some(v),
            Err(errs) => {
                self.errors.extend(errs);
                None
            }
        };
        cx.notify();
        out
    }

    fn choose_file(&mut self, ix: usize, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Open".into()),
        });
        cx.spawn(async move |this, cx| {
            let paths = match rx.await {
                Ok(Ok(Some(paths))) => paths,
                Ok(Ok(None)) => return,
                _ => {
                    let _ = this.update(cx, |f, cx| {
                        f.errors.insert(
                            ix,
                            "No file chooser is available on this desktop \
                             (on Linux, install xdg-desktop-portal)."
                                .into(),
                        );
                        cx.notify();
                    });
                    return;
                }
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let read = std::fs::read(&path);
            let _ = this.update(cx, |f, cx| {
                match read {
                    Ok(bytes) => {
                        let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
                        f.controls[ix] = Control::File(
                            base64::engine::general_purpose::STANDARD.encode(bytes),
                            name,
                        );
                        f.errors.remove(&ix);
                    }
                    Err(e) => {
                        f.errors.insert(ix, format!("Couldn't read the file: {e}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
}

impl Render for FormView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let mut col = v_flex().gap_2().w_full();
        for (i, f) in self.fields.iter().enumerate() {
            if !f.applies_to(&self.base) {
                continue;
            }
            if f.kind == FieldKind::Section {
                col = col.child(
                    div()
                        .pt_3()
                        .pb_1()
                        .border_b_1()
                        .border_color(theme.border)
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.foreground)
                        .child(f.label),
                );
                continue;
            }
            let editable = !(self.editing && f.create_only);
            let control: AnyElement = match &self.controls[i] {
                Control::None => div()
                    .text_sm()
                    .text_color(theme.foreground)
                    .child(read_only_text(f, &self.base))
                    .into_any_element(),
                Control::Text(s) => {
                    if editable {
                        TextInput::new(s).into_any_element()
                    } else {
                        div()
                            .text_sm()
                            .text_color(theme.foreground)
                            .child(s.read(cx).value())
                            .into_any_element()
                    }
                }
                Control::Multi(s) => Textarea::new(s).h(px(220.)).into_any_element(),
                Control::Bool(b) => {
                    let checked = *b;
                    Checkbox::new(("cb", i))
                        .checked(checked)
                        .label(f.label)
                        .on_click(cx.listener(move |this, v: &bool, _, cx| {
                            this.controls[i] = Control::Bool(*v);
                            cx.notify();
                        }))
                        .into_any_element()
                }
                Control::Choice(s, _) => Select::new(s).into_any_element(),
                Control::File(b, name) => {
                    let size = base64::engine::general_purpose::STANDARD
                        .decode(b)
                        .map(|v| v.len())
                        .unwrap_or(0);
                    let what = match (name, size) {
                        (_, 0) => "No file".to_string(),
                        (Some(n), s) => format!("{n} ({})", crate::format::bytes(s as u64)),
                        (None, s) => format!("Current ({})", crate::format::bytes(s as u64)),
                    };
                    h_flex()
                        .gap_2()
                        .child(
                            Button::new(("file", i))
                                .label("Choose file…")
                                .compact()
                                .on_click(
                                    cx.listener(move |this, _, _, cx| this.choose_file(i, cx)),
                                ),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(theme.muted_foreground)
                                .child(what),
                        )
                        .into_any_element()
                }
            };
            let is_bool = matches!(self.controls[i], Control::Bool(_));
            let label = if is_bool { "" } else { f.label };
            let mut right = v_flex().flex_1().min_w_0().gap_1().child(control);
            if let Some(h) = f.help {
                right = right.child(div().text_xs().text_color(theme.muted_foreground).child(h));
            }
            if let Some(e) = self.errors.get(&i) {
                right = right.child(div().text_xs().text_color(theme.danger).child(e.clone()));
            }
            col = col.child(
                h_flex()
                    .gap_3()
                    .items_start()
                    .child(
                        div()
                            .w(px(210.))
                            .flex_none()
                            .pt_1()
                            .text_sm()
                            .text_color(theme.muted_foreground)
                            .child(format!(
                                "{label}{}",
                                if f.required && !label.is_empty() {
                                    " *"
                                } else {
                                    ""
                                }
                            )),
                    )
                    .child(right),
            );
        }
        col
    }
}

/// How a read-only field shows its value.
pub fn read_only_text(f: &Field, obj: &Value) -> String {
    let v = spec::get(obj, f.key);
    let suffix = f.key.rsplit('_').next().unwrap_or_default();
    match (suffix, v) {
        (_, Value::Bool(b)) => if *b { "Yes" } else { "No" }.into(),
        ("dt", Value::String(s)) => crate::format::dt(&softether_api::Dt(s.clone())),
        ("u64", Value::Number(n)) if f.key.contains("Bytes") => {
            crate::format::bytes(n.as_u64().unwrap_or(0))
        }
        (_, Value::Number(n)) => crate::format::count(n.as_u64().unwrap_or(0)),
        (_, Value::String(s)) => s.clone(),
        (_, Value::Null) => String::new(),
        (_, other) => other.to_string(),
    }
}
