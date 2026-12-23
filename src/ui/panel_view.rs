//! Breaker panel schematics.

use dioxus::prelude::*;

use crate::model::{Breaker, Panel, PanelLayout, breaker_at, panel_grid, slot_cell};
use crate::state::{App, Sel};
use crate::ui::inspector::add_panel;

#[component]
pub fn PanelsPage() -> Element {
    let app = use_context::<App>();
    let panels = app.project.read().panels.clone();
    rsx! {
        div { class: "panels-page",
            if panels.is_empty() {
                div { class: "empty",
                    p { "No breaker panels yet." }
                    if app.editing() {
                        button { onclick: move |_| add_panel(app), "+ Add panel" }
                    }
                }
            }
            for panel in panels {
                PanelCard { key: "{panel.id}", panel }
            }
            if app.editing() && !app.project.read().panels.is_empty() {
                button { class: "link add-panel", onclick: move |_| add_panel(app), "+ Add panel" }
            }
        }
    }
}

#[component]
fn PanelCard(panel: Panel) -> Element {
    let mut app = use_context::<App>();
    let editing = app.editing();
    let focus = app.focus_breaker();
    let sel = app.sel.read().clone();
    let (rows, cols) = panel_grid(&panel);
    let two_col = panel.layout == PanelLayout::TwoColumn;

    // Item counts per breaker.
    let counts: std::collections::HashMap<String, usize> = {
        let p = app.project.read();
        panel
            .breakers
            .iter()
            .map(|b| (b.id.clone(), p.items_on_breaker(&b.id).count()))
            .collect()
    };

    // Grid columns: two-column panels get slot numbers on the outside.
    let template = if two_col {
        "grid-template-columns: 2.2em minmax(0, 1fr) minmax(0, 1fr) 2.2em".to_string()
    } else {
        format!("grid-template-columns: repeat({cols}, minmax(3.2em, 1fr))")
    };
    let col_offset = if two_col { 2 } else { 1 };

    let empty_slots: Vec<u32> = (1..=panel.slots)
        .filter(|s| breaker_at(&panel, *s).is_none())
        .collect();
    let pid = panel.id.clone();
    let panel_selected = sel == Sel::Panel(panel.id.clone());

    let place = |b: &Breaker| -> String {
        let cells: Vec<(u32, u32)> = b.slots.iter().map(|&s| slot_cell(&panel, s)).collect();
        let r0 = cells.iter().map(|c| c.0).min().unwrap_or(0);
        let r1 = cells.iter().map(|c| c.0).max().unwrap_or(0);
        let c0 = cells.iter().map(|c| c.1).min().unwrap_or(0);
        let c1 = cells.iter().map(|c| c.1).max().unwrap_or(0);
        format!(
            "grid-row: {} / span {}; grid-column: {} / span {}",
            r0 + 1,
            r1 - r0 + 1,
            c0 + col_offset,
            c1 - c0 + 1
        )
    };

    rsx! {
        section { class: if panel_selected { "panel-card selected" } else { "panel-card" },
            header {
                button { class: "panel-name", onclick: move |_| app.sel.set(Sel::Panel(pid.clone())),
                    strong { "{panel.name}" }
                    small { " · {panel.id} · {panel.slots} slots" }
                }
            }
            if !panel.notes.is_empty() {
                p { class: "muted", "{panel.notes}" }
            }
            div { class: "panel-grid", style: "{template}; grid-template-rows: repeat({rows}, 2.8em)",
                if two_col {
                    // Slot numbers on the outside, wherever the panel's orientation puts them.
                    for s in 1..=panel.slots {
                        {
                            let (r, c) = slot_cell(&panel, s);
                            let col = if c == 0 { 1 } else { 4 };
                            rsx! {
                                div { class: "slot-num", style: "grid-row: {r + 1}; grid-column: {col}", "{s}" }
                            }
                        }
                    }
                }
                for s in empty_slots {
                    {
                        let (r, c) = slot_cell(&panel, s);
                        let pid = panel.id.clone();
                        rsx! {
                            div {
                                class: if editing { "slot free editable" } else { "slot free" },
                                style: "grid-row: {r + 1}; grid-column: {c + col_offset}",
                                title: if editing { "Add breaker in slot {s}" } else { "Empty slot {s}" },
                                onclick: move |_| if editing { add_breaker(app, &pid, s) },
                                if !two_col { small { "{s}" } }
                                if editing { span { class: "plus", "+" } }
                            }
                        }
                    }
                }
                for b in panel.breakers.iter() {
                    {
                        let n = counts.get(&b.id).copied().unwrap_or(0);
                        let mut class = String::from("breaker");
                        if b.slots.len() > 1 { class.push_str(" multi"); }
                        if sel == Sel::Breaker(b.id.clone()) { class.push_str(" selected"); }
                        else if focus.as_deref() == Some(b.id.as_str()) { class.push_str(" hl"); }
                        if n == 0 { class.push_str(" unused"); }
                        let id = b.id.clone();
                        let label = if b.label.is_empty() { "—".to_string() } else { b.label.clone() };
                        let amps = b.amps.map(|a| format!("{}A", crate::units::trim_num(a, 1))).unwrap_or_default();
                        let slots: Vec<String> = b.slots.iter().map(|s| s.to_string()).collect();
                        let slots = slots.join("·");
                        rsx! {
                            button { key: "{b.id}", class, style: place(b), onclick: move |_| app.sel.set(Sel::Breaker(id.clone())),
                                span { class: "b-label", "{label}" }
                                span { class: "b-meta",
                                    span { class: "b-amps", "{amps}" }
                                    if !two_col { span { class: "b-slots", "{slots}" } }
                                    if n > 0 { span { class: "b-count", "{n}" } }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

fn add_breaker(mut app: App, panel_id: &str, slot: u32) {
    let id = {
        let p = app.project.read();
        p.unique_id(&format!("{panel_id}{slot}"))
    };
    let b = Breaker {
        id: id.clone(),
        slots: vec![slot],
        label: String::new(),
        amps: None,
        notes: String::new(),
        fields: Default::default(),
    };
    let pid = panel_id.to_string();
    app.edit(|p| {
        if let Some(panel) = p.panel_mut(&pid) {
            panel.breakers.push(b);
            panel
                .breakers
                .sort_by_key(|b| b.slots.first().copied().unwrap_or(0));
        }
    });
    app.sel.set(Sel::Breaker(id));
}
