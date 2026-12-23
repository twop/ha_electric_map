//! Small form widgets. Text inputs commit on change (blur / Enter).

use std::collections::BTreeMap;

use dioxus::prelude::*;

use crate::model::Units;

#[component]
pub fn TextField(
    label: String,
    value: String,
    on_commit: EventHandler<String>,
    #[props(default)] multiline: bool,
    #[props(default)] placeholder: String,
    /// Focus the input and select its text when it appears.
    #[props(default)]
    autofocus: bool,
    #[props(default)] id: String,
    /// Called on every keystroke with `(text, first keystroke since focus)`.
    #[props(default)]
    on_live: Option<EventHandler<(String, bool)>>,
) -> Element {
    let mut typing = use_signal(|| false);
    let oninput = move |e: FormEvent| {
        if let Some(h) = on_live {
            let first = !typing();
            typing.set(true);
            h.call((e.value(), first));
        }
    };
    let onchange = move |e: FormEvent| {
        typing.set(false);
        on_commit.call(e.value());
    };
    let onmounted = move |e: MountedEvent| {
        if autofocus {
            focus_and_select(&e);
        }
    };
    rsx! {
        label { class: "field",
            span { "{label}" }
            if multiline {
                textarea { value: "{value}", placeholder, rows: 3, oninput, onchange, onmounted }
            } else {
                input {
                    id: if !id.is_empty() { id.clone() },
                    r#type: "text",
                    value: "{value}",
                    placeholder,
                    oninput,
                    onchange,
                    onmounted,
                    // Enter commits and hands the keyboard back to the canvas.
                    onkeydown: move |e: KeyboardEvent| {
                        if matches!(e.key(), Key::Enter | Key::Escape) {
                            blur_active();
                        }
                    },
                }
            }
        }
    }
}

/// Focuses the input with `id` and selects its text.
pub fn focus_input(id: &str) {
    use wasm_bindgen::JsCast;
    if let Some(input) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.get_element_by_id(id))
        .and_then(|e| e.dyn_into::<web_sys::HtmlInputElement>().ok())
    {
        let _ = input.focus();
        input.select();
    }
}

fn focus_and_select(e: &MountedEvent) {
    use wasm_bindgen::JsCast;
    if let Some(el) = e.data().downcast::<web_sys::Element>() {
        if let Some(input) = el.dyn_ref::<web_sys::HtmlInputElement>() {
            let _ = input.focus();
            input.select();
        } else if let Some(el) = el.dyn_ref::<web_sys::HtmlElement>() {
            let _ = el.focus();
        }
    }
}

/// Blurs the focused input (committing it) and focuses the app root,
/// so keyboard shortcuts work again.
pub fn blur_active() {
    use wasm_bindgen::JsCast;
    if let Some(el) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.active_element())
        .and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok())
    {
        let _ = el.blur();
    }
    focus_root();
}

/// Gives keyboard focus to the app root (where shortcuts are handled).
pub fn focus_root() {
    use wasm_bindgen::JsCast;
    if let Some(root) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.query_selector(".app").ok().flatten())
        .and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok())
    {
        let _ = root.focus();
    }
}

/// Text input whose content is parsed by `parse`; invalid input is reverted.
#[component]
fn ParsedField(
    label: String,
    shown: String,
    parse: Callback<String, bool>,
    #[props(default)] suffix: String,
) -> Element {
    // Bumping the key remounts the input, resetting rejected text.
    let mut nonce = use_signal(|| 0u32);
    rsx! {
        label { class: "field",
            span { "{label}" }
            input {
                key: "{nonce}",
                r#type: "text",
                inputmode: "decimal",
                value: "{shown}",
                onchange: move |e| {
                    if !parse.call(e.value()) {
                        nonce += 1;
                    }
                },
            }
            if !suffix.is_empty() {
                small { class: "suffix", "{suffix}" }
            }
        }
    }
}

/// A length in project units, shown as feet-inches / mm.
#[component]
pub fn LengthField(
    label: String,
    value: f64,
    units: Units,
    on_commit: EventHandler<f64>,
) -> Element {
    let parse = use_callback(move |s: String| match units.parse(&s) {
        Some(v) => {
            on_commit.call(v);
            true
        }
        None => false,
    });
    rsx! { ParsedField { label, shown: units.format(value), parse } }
}

/// A plain number (degrees, amps, counts). Empty input commits `None` when `optional`.
#[component]
pub fn NumberField(
    label: String,
    value: Option<f64>,
    on_commit: EventHandler<Option<f64>>,
    #[props(default)] optional: bool,
    #[props(default)] suffix: String,
) -> Element {
    let parse = use_callback(move |s: String| {
        let s = s
            .trim()
            .trim_end_matches(['A', 'a', '°'])
            .trim()
            .to_string();
        if s.is_empty() && optional {
            on_commit.call(None);
            return true;
        }
        match s.parse::<f64>() {
            Ok(v) if v.is_finite() => {
                on_commit.call(Some(v));
                true
            }
            _ => false,
        }
    });
    let shown = value
        .map(|v| crate::units::trim_num(v, 3))
        .unwrap_or_default();
    rsx! { ParsedField { label, shown, parse, suffix } }
}

#[component]
pub fn SelectField(
    label: String,
    value: String,
    options: Vec<(String, String)>,
    on_change: EventHandler<String>,
) -> Element {
    rsx! {
        label { class: "field",
            span { "{label}" }
            select { onchange: move |e| on_change.call(e.value()),
                for (v , text) in options {
                    option { value: "{v}", selected: v == value, "{text}" }
                }
            }
        }
    }
}

/// Edits free-form key/value annotations.
#[component]
pub fn FieldsEditor(
    fields: BTreeMap<String, String>,
    on_change: EventHandler<BTreeMap<String, String>>,
) -> Element {
    let entries: Vec<(String, String)> = fields.clone().into_iter().collect();
    let f_add = fields.clone();
    rsx! {
        div { class: "kv",
            div { class: "kv-title", "Fields" }
            for (k , v) in entries {
                div { class: "kv-row", key: "{k}",
                    input {
                        class: "kv-key",
                        value: "{k}",
                        onchange: {
                            let (fields, k, v) = (fields.clone(), k.clone(), v.clone());
                            move |e: FormEvent| {
                                let nk = e.value().trim().to_string();
                                if nk.is_empty() || nk == k || fields.contains_key(&nk) {
                                    return;
                                }
                                let mut f = fields.clone();
                                f.remove(&k);
                                f.insert(nk, v.clone());
                                on_change.call(f);
                            }
                        },
                    }
                    input {
                        class: "kv-val",
                        value: "{v}",
                        onchange: {
                            let (fields, k) = (fields.clone(), k.clone());
                            move |e: FormEvent| {
                                let mut f = fields.clone();
                                f.insert(k.clone(), e.value());
                                on_change.call(f);
                            }
                        },
                    }
                    button {
                        class: "icon-btn",
                        title: "Remove field",
                        onclick: {
                            let (fields, k) = (fields.clone(), k.clone());
                            move |_| {
                                let mut f = fields.clone();
                                f.remove(&k);
                                on_change.call(f);
                            }
                        },
                        "×"
                    }
                }
            }
            button {
                class: "link",
                onclick: move |_| {
                    let mut f = f_add.clone();
                    let key = (1..).map(|n| if n == 1 { "field".to_string() } else { format!("field-{n}") }).find(|k| !f.contains_key(k)).unwrap();
                    f.insert(key, String::new());
                    on_change.call(f);
                },
                "+ Add field"
            }
        }
    }
}

/// Read-only list of fields.
#[component]
pub fn FieldsTable(fields: BTreeMap<String, String>) -> Element {
    rsx! {
        if !fields.is_empty() {
            dl { class: "fields",
                for (k , v) in fields {
                    dt { "{k}" }
                    dd { "{v}" }
                }
            }
        }
    }
}
