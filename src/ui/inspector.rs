//! Side panel: details of the selection (editable in edit mode, read-only in view mode).

use dioxus::prelude::*;

use crate::geometry::{angle_of, dist, polar};
use crate::model::{
    ItemKind, LineStyle, Panel, PanelLayout, Project, Shape, Units, pole_slots, slots_free,
};
use crate::state::{App, Page, Sel, Tool};
use crate::ui::symbols::{KindIcon, PanelIcon};
use crate::ui::widgets::*;

/// DOM id of the text input of a selected label.
pub const TEXT_INPUT_ID: &str = "label-text-input";

pub fn confirm(msg: &str) -> bool {
    web_sys::window()
        .and_then(|w| w.confirm_with_message(msg).ok())
        .unwrap_or(false)
}

/// `"A1 · Kitchen counter · 20 A"`
pub fn breaker_title(p: &Project, id: &str) -> String {
    match p.breaker(id) {
        Some((_, b)) => {
            let mut s = b.id.clone();
            if !b.label.is_empty() {
                s += &format!(" · {}", b.label);
            }
            if let Some(a) = b.amps {
                s += &format!(" · {} A", crate::units::trim_num(a, 1));
            }
            s
        }
        None => format!("{id} (missing)"),
    }
}

fn breaker_options(p: &Project) -> Vec<(String, String)> {
    let mut out = vec![(String::new(), "— not assigned —".to_string())];
    for panel in &p.panels {
        let mut bs: Vec<_> = panel.breakers.iter().collect();
        bs.sort_by_key(|b| b.slots.first().copied().unwrap_or(0));
        for b in bs {
            out.push((
                b.id.clone(),
                format!("{} — {}", panel.name, breaker_title(p, &b.id)),
            ));
        }
    }
    out
}

fn slots_text(slots: &[u32]) -> String {
    let s: Vec<String> = slots.iter().map(|s| s.to_string()).collect();
    format!(
        "{} {}",
        if slots.len() > 1 { "slots" } else { "slot" },
        s.join(", ")
    )
}

/// Renames an id after checking it's non-empty and unused.
fn try_rename(
    app: App,
    old: &str,
    new: String,
    apply: impl FnOnce(&mut Project, &str, &str),
) -> bool {
    let new = new.trim().to_string();
    if new.is_empty() || new == old {
        return false;
    }
    if app.project.read().unique_id(&new) != new {
        app.error(format!("Id \"{new}\" is already used"));
        return false;
    }
    let old = old.to_string();
    app.edit(|p| apply(p, &old, &new));
    true
}

#[component]
pub fn Inspector() -> Element {
    let app = use_context::<App>();
    let sel = app.sel.read().clone();
    let content = match sel {
        Sel::Item(id) => rsx! { ItemInspector { key: "item-{id}", id } },
        Sel::Shape(floor, idx) => {
            rsx! { ShapeInspector { key: "shape-{floor}-{idx}", floor, idx } }
        }
        Sel::Panel(id) => rsx! { PanelInspector { key: "panel-{id}", id } },
        Sel::Breaker(id) => rsx! { BreakerInspector { key: "breaker-{id}", id } },
        Sel::None if app.editing() => rsx! { ProjectInspector {} },
        Sel::None => rsx! { Overview {} },
    };
    rsx! {
        aside { class: "side",
            {content}
        }
    }
}

#[component]
fn SideHeader(title: String, sub: String, children: Element) -> Element {
    let mut app = use_context::<App>();
    rsx! {
        div { class: "side-head",
            {children}
            div { class: "side-title",
                h2 { "{title}" }
                if !sub.is_empty() {
                    small { "{sub}" }
                }
            }
            button { class: "icon-btn close", title: "Close", onclick: move |_| { app.sel.set(Sel::None); app.assign.set(None); app.link.set(None); }, "×" }
        }
    }
}

/// Clickable summary of the breaker feeding something.
#[component]
fn CircuitCard(breaker: Option<String>, #[props(default)] item: String) -> Element {
    let mut app = use_context::<App>();
    let p = app.project.read();
    // Items without their own breaker (e.g. bulbs) are powered through their switch.
    let via = if breaker.is_none() && !item.is_empty() {
        p.item(&item)
            .and_then(|i| p.power_source(i))
            .map(|w| (w.breaker.clone().unwrap_or_default(), item_name(w)))
    } else {
        None
    };
    let breaker = breaker.or_else(|| via.as_ref().map(|v| v.0.clone()));
    let Some(id) = breaker else {
        return rsx! { div { class: "circuit none", "Not assigned to a breaker" } };
    };
    let Some((panel, b)) = p.breaker(&id) else {
        return rsx! { div { class: "circuit none", "Unknown breaker \"{id}\"" } };
    };
    let n = p.items_on_breaker(&id).count();
    let amps = b
        .amps
        .map(|a| format!("{} A", crate::units::trim_num(a, 1)))
        .unwrap_or_default();
    let label = if b.label.is_empty() {
        b.id.clone()
    } else {
        b.label.clone()
    };
    let line2 = format!("{} · {} · {}", panel.name, slots_text(&b.slots), b.id);
    rsx! {
        button { class: "circuit", onclick: move |_| app.sel.set(Sel::Breaker(id.clone())),
            div { class: "circuit-main",
                strong { "{label}" }
                span { class: "amps", "{amps}" }
            }
            div { class: "circuit-sub", "{line2}" }
            if let Some((_, sw)) = &via {
                div { class: "circuit-sub", "via switch: {sw}" }
            }
            div { class: "circuit-sub", "{n} item(s) on this circuit →" }
        }
    }
}

/// Items on a breaker, grouped by floor.
#[component]
fn CircuitItems(breaker: String, #[props(default)] exclude: String) -> Element {
    let app = use_context::<App>();
    let p = app.project.read();
    type Group = (String, Vec<(String, String, ItemKind)>);
    let groups: Vec<Group> = p
        .floors
        .iter()
        .map(|f| {
            let items = p
                .items_on_breaker(&breaker)
                .filter(|i| i.floor == f.id && i.id != exclude)
                .map(|i| {
                    (
                        i.id.clone(),
                        if i.label.is_empty() {
                            i.id.clone()
                        } else {
                            i.label.clone()
                        },
                        i.kind,
                    )
                })
                .collect::<Vec<_>>();
            (f.name.clone(), items)
        })
        .filter(|(_, items)| !items.is_empty())
        .collect();
    rsx! {
        if groups.is_empty() {
            p { class: "muted", "No items on this circuit." }
        }
        for (floor , items) in groups {
            div { class: "group",
                div { class: "group-title", "{floor} · {items.len()}" }
                for (id , label , kind) in items {
                    button { class: "row", onclick: move |_| app.reveal_item(&id),
                        KindIcon { kind }
                        span { "{label}" }
                    }
                }
            }
        }
    }
}

#[component]
fn ItemInspector(id: String) -> Element {
    let app = use_context::<App>();
    let p = app.project.read();
    let Some(item) = p.item(&id).cloned() else {
        return rsx! {};
    };
    let units = p.units;
    let floor_name = p
        .floors
        .iter()
        .find(|f| f.id == item.floor)
        .map(|f| f.name.clone())
        .unwrap_or_default();
    let title = if item.label.is_empty() {
        item.kind.title().to_string()
    } else {
        item.label.clone()
    };
    let sub = format!("{} · {floor_name}", item.kind.title());
    let options = breaker_options(&p);
    // Bulbs show their switch's circuit (CircuitCard falls back to it when this is None).
    let own_breaker = if item.kind.powered_by_switch() {
        None
    } else {
        item.breaker.clone()
    };
    let circuit = p.effective_breaker(&item).map(str::to_string);
    drop(p);

    let iid = id.clone();
    let upd = Callback::new(move |f: Box<dyn FnOnce(&mut crate::model::Item)>| {
        let id = iid.clone();
        app.edit(move |p| {
            if let Some(i) = p.item_mut(&id) {
                f(i)
            }
        })
    });

    if !app.editing() {
        return rsx! {
            SideHeader { title, sub, KindIcon { kind: item.kind } }
            CircuitCard { breaker: own_breaker.clone(), item: item.id.clone() }
            if !item.notes.is_empty() {
                p { class: "notes", "{item.notes}" }
            }
            FieldsTable { fields: item.fields.clone() }
            SwitchLinks { id: item.id.clone() }
            if let Some(b) = circuit.clone() {
                h3 { "Same circuit" }
                CircuitItems { breaker: b, exclude: item.id.clone() }
            }
        };
    }

    let item_id = item.id.clone();
    let mut app2 = app;
    rsx! {
        SideHeader { title, sub, KindIcon { kind: item.kind } }
        TextField { label: "Label", value: item.label.clone(), on_commit: move |v: String| upd(Box::new(move |i| i.label = v)) }
        SelectField {
            label: "Kind",
            value: item.kind.name().to_string(),
            options: ItemKind::ALL.iter().map(|k| (k.name().to_string(), k.title().to_string())).collect::<Vec<_>>(),
            on_change: {
                let id = item.id.clone();
                move |v: String| {
                    let kind = ItemKind::ALL.into_iter().find(|k| k.name() == v).unwrap_or_default();
                    let id = id.clone();
                    app.edit(move |p| {
                        // Switch links only make sense switch -> non-switch.
                        if kind.is_switch() {
                            for other in &mut p.items {
                                other.controls.retain(|c| *c != id);
                            }
                        }
                        if let Some(i) = p.item_mut(&id) {
                            i.kind = kind;
                            if !kind.is_switch() {
                                i.controls.clear();
                            }
                            if kind.powered_by_switch() {
                                i.breaker = None;
                            }
                            if kind == ItemKind::Appliance && i.size.is_none() {
                                i.size = Some([30.0 * units.per_inch(); 2]);
                            }
                        }
                    })
                }
            },
        }
        if item.kind.powered_by_switch() {
            p { class: "hint",
                if item.kind == ItemKind::SecondarySwitch {
                    "Powered through its partner switch (the one sharing its lights) — no breaker of its own."
                } else {
                    "Powered through its switch — no breaker of its own."
                }
            }
        } else {
            SelectField {
                label: "Breaker",
                value: item.breaker.clone().unwrap_or_default(),
                options,
                on_change: move |v: String| upd(Box::new(move |i| i.breaker = (!v.is_empty()).then_some(v))),
            }
        }
        CircuitCard { breaker: own_breaker.clone(), item: item.id.clone() }
        SwitchLinks { id: item.id.clone() }
        div { class: "pair",
            LengthField { label: "X", value: item.at[0], units, on_commit: move |v| upd(Box::new(move |i| i.at[0] = v)) }
            LengthField { label: "Y", value: item.at[1], units, on_commit: move |v| upd(Box::new(move |i| i.at[1] = v)) }
        }
        if item.kind == ItemKind::Appliance {
            div { class: "pair",
                LengthField { label: "Width", value: item.size.unwrap_or_default()[0], units,
                    on_commit: move |v: f64| upd(Box::new(move |i| { let mut s = i.size.unwrap_or_default(); s[0] = v.abs(); i.size = Some(s); })) }
                LengthField { label: "Depth", value: item.size.unwrap_or_default()[1], units,
                    on_commit: move |v: f64| upd(Box::new(move |i| { let mut s = i.size.unwrap_or_default(); s[1] = v.abs(); i.size = Some(s); })) }
            }
        }
        NumberField { label: "Rotation", value: Some(item.rotation), suffix: "°",
            on_commit: move |v: Option<f64>| upd(Box::new(move |i| i.rotation = v.unwrap_or(0.0).rem_euclid(360.0))) }
        TextField { label: "Notes", value: item.notes.clone(), multiline: true, on_commit: move |v: String| upd(Box::new(move |i| i.notes = v)) }
        FieldsEditor { fields: item.fields.clone(), on_change: move |f| upd(Box::new(move |i| i.fields = f)) }
        TextField { label: "Id", value: item.id.clone(),
            on_commit: move |v: String| {
                let old = item_id.clone();
                if try_rename(app, &old, v.clone(), |p, o, n| p.rename_item(o, n)) {
                    app2.sel.set(Sel::Item(v.trim().to_string()));
                }
            }
        }
        div { class: "actions",
            button { class: "danger", onclick: move |_| app.delete_selection(), "Delete item" }
        }
    }
}

fn item_name(i: &crate::model::Item) -> String {
    if i.label.is_empty() {
        format!("{} ({})", i.kind.title(), i.id)
    } else {
        i.label.clone()
    }
}

/// Switch ↔ light links: "Controls" on switches, "Switched by" on everything else.
#[component]
fn SwitchLinks(id: String) -> Element {
    let mut app = use_context::<App>();
    let p = app.project.read();
    let Some(item) = p.item(&id).cloned() else {
        return rsx! {};
    };
    let editing = app.editing();

    if item.kind.is_switch() {
        let rows: Vec<(String, String, ItemKind)> = item
            .controls
            .iter()
            .filter_map(|c| p.item(c))
            .map(|c| (c.id.clone(), item_name(c), c.kind))
            .collect();
        // Secondary switches can copy the lights of another switch.
        let others: Vec<(String, String)> = p
            .items
            .iter()
            .filter(|i| i.kind.is_switch() && i.id != id && !i.controls.is_empty())
            .map(|i| (i.id.clone(), item_name(i)))
            .collect();
        drop(p);
        let linking = app.link.read().as_deref() == Some(id.as_str());
        let (id1, id2) = (id.clone(), id.clone());
        return rsx! {
            h3 { "Controls" }
            if rows.is_empty() {
                p { class: "muted", "Not linked to any lights yet." }
            }
            for (cid , name , kind) in rows {
                div { class: "list-row", key: "{cid}",
                    button { class: "row", onclick: { let cid = cid.clone(); move |_| app.reveal_item(&cid) },
                        KindIcon { kind }
                        span { "{name}" }
                    }
                    if editing {
                        button {
                            class: "icon-btn",
                            title: "Unlink",
                            onclick: {
                                let (sw, cid) = (id.clone(), cid.clone());
                                move |_| app.edit(|p| if let Some(s) = p.item_mut(&sw) { s.controls.retain(|c| *c != cid) })
                            },
                            "×"
                        }
                    }
                }
            }
            if editing {
                div { class: "actions",
                    button {
                        class: if linking { "primary" } else { "" },
                        onclick: move |_| {
                            if linking {
                                app.link.set(None);
                            } else {
                                app.assign.set(None);
                                app.tool.set(Tool::Select);
                                app.link.set(Some(id1.clone()));
                            }
                        },
                        if linking { "Done linking" } else { "Link lights on plan…" }
                    }
                }
                if item.kind == ItemKind::SecondarySwitch && !others.is_empty() {
                    SelectField {
                        label: "Same lights as",
                        value: String::new(),
                        options: std::iter::once((String::new(), "Choose a switch…".to_string())).chain(others).collect::<Vec<_>>(),
                        on_change: move |other: String| {
                            if other.is_empty() {
                                return;
                            }
                            let sw = id2.clone();
                            app.edit(move |p| {
                                let lights = p.item(&other).map(|o| o.controls.clone()).unwrap_or_default();
                                if let Some(s) = p.item_mut(&sw) {
                                    for l in lights {
                                        if !s.controls.contains(&l) {
                                            s.controls.push(l);
                                        }
                                    }
                                }
                            });
                        },
                    }
                }
            }
        };
    }

    // Everything else: which switches control it.
    let rows: Vec<(String, String, ItemKind)> = p
        .switches_of(&id)
        .map(|w| (w.id.clone(), item_name(w), w.kind))
        .collect();
    let free: Vec<(String, String)> = p
        .items
        .iter()
        .filter(|i| i.kind.is_switch() && !i.controls.contains(&id))
        .map(|i| (i.id.clone(), item_name(i)))
        .collect();
    drop(p);
    if rows.is_empty() && !editing {
        return rsx! {};
    }
    let id_add = id.clone();
    rsx! {
        h3 { "Switched by" }
        if rows.is_empty() {
            p { class: "muted", "No switch linked." }
        }
        for (wid , name , kind) in rows {
            div { class: "list-row", key: "{wid}",
                button { class: "row", onclick: { let wid = wid.clone(); move |_| app.reveal_item(&wid) },
                    KindIcon { kind }
                    span { "{name}" }
                }
                if editing {
                    button {
                        class: "icon-btn",
                        title: "Unlink",
                        onclick: {
                            let (wid, me) = (wid.clone(), id.clone());
                            move |_| app.edit(|p| if let Some(s) = p.item_mut(&wid) { s.controls.retain(|c| *c != me) })
                        },
                        "×"
                    }
                }
            }
        }
        if editing && !free.is_empty() {
            SelectField {
                label: "Add a switch",
                value: String::new(),
                options: std::iter::once((String::new(), "Choose a switch…".to_string())).chain(free).collect::<Vec<_>>(),
                on_change: move |sw: String| {
                    if sw.is_empty() {
                        return;
                    }
                    let me = id_add.clone();
                    app.edit(move |p| if let Some(s) = p.item_mut(&sw) { s.controls.push(me) });
                },
            }
        }
    }
}

#[component]
fn ShapeInspector(floor: usize, idx: usize) -> Element {
    let app = use_context::<App>();
    let p = app.project.read();
    let Some(shape) = p.floors.get(floor).and_then(|f| f.shapes.get(idx)).cloned() else {
        return rsx! {};
    };
    let units = p.units;
    drop(p);
    if !app.editing() {
        return rsx! {};
    }
    // Set when the Text tool just placed this label.
    let focus_text = *app.focus_text.peek();
    if focus_text {
        let mut flag = app.focus_text;
        flag.set(false);
    }
    let upd = Callback::new(move |f: Box<dyn FnOnce(&mut Shape)>| {
        app.edit(move |p| {
            if let Some(s) = p.floors.get_mut(floor).and_then(|f| f.shapes.get_mut(idx)) {
                f(s)
            }
        })
    });

    let style = match &shape {
        Shape::Line { style, .. }
        | Shape::Polyline { style, .. }
        | Shape::Rect { style, .. }
        | Shape::Arc { style, .. }
        | Shape::Circle { style, .. } => Some(*style),
        Shape::Text { .. } | Shape::Door { .. } => None,
    };
    let style_field = style.map(|st| {
        rsx! {
            SelectField {
                label: "Line style",
                value: format!("{st:?}"),
                options: vec![("Wall".into(), "Wall (thick)".into()), ("Thin".into(), "Thin".into()), ("Dashed".into(), "Dashed".into())],
                on_change: move |v: String| {
                    let ns = match v.as_str() { "Wall" => LineStyle::Wall, "Dashed" => LineStyle::Dashed, _ => LineStyle::Thin };
                    upd(Box::new(move |s| match s {
                        Shape::Line { style, .. } | Shape::Polyline { style, .. } | Shape::Rect { style, .. } | Shape::Arc { style, .. } | Shape::Circle { style, .. } => *style = ns,
                        Shape::Text { .. } | Shape::Door { .. } => {}
                    }))
                },
            }
        }
    });

    let (title, body) = match shape.clone() {
        Shape::Door {
            hinge,
            latch,
            swing,
        } => {
            let width = dist(hinge, latch);
            let ang = angle_of(hinge, latch);
            (
                "Door",
                rsx! {
                    div { class: "pair",
                        LengthField { label: "Width", value: width, units,
                            on_commit: move |v: f64| upd(Box::new(move |s| if let Shape::Door { hinge, latch, .. } = s { *latch = round_pt(polar(*hinge, v.abs(), ang)) })) }
                        SelectField {
                            label: "Opens to",
                            value: format!("{swing:?}"),
                            options: vec![("Left".into(), "Left".into()), ("Right".into(), "Right".into())],
                            on_change: move |v: String| {
                                let ns = if v == "Left" { crate::model::DoorSwing::Left } else { crate::model::DoorSwing::Right };
                                upd(Box::new(move |s| if let Shape::Door { swing, .. } = s { *swing = ns }))
                            },
                        }
                    }
                    div { class: "pair",
                        LengthField { label: "Hinge X", value: hinge[0], units,
                            on_commit: move |v| upd(Box::new(move |s| if let Shape::Door { hinge, latch, .. } = s { let d = v - hinge[0]; hinge[0] = v; latch[0] += d; })) }
                        LengthField { label: "Hinge Y", value: hinge[1], units,
                            on_commit: move |v| upd(Box::new(move |s| if let Shape::Door { hinge, latch, .. } = s { let d = v - hinge[1]; hinge[1] = v; latch[1] += d; })) }
                    }
                    div { class: "actions",
                        button {
                            title: "Open to the other side (F)",
                            onclick: move |_| upd(Box::new(|s| if let Shape::Door { swing, .. } = s { *swing = swing.flipped() })),
                            "Flip swing"
                        }
                        button {
                            title: "Move the hinge to the other end, opening into the same room",
                            onclick: move |_| upd(Box::new(|s| if let Shape::Door { hinge, latch, swing } = s {
                                std::mem::swap(hinge, latch);
                                *swing = swing.flipped();
                            })),
                            "Flip hinge side"
                        }
                    }
                },
            )
        }
        Shape::Line { from, to, .. } => {
            let len = dist(from, to);
            let ang = angle_of(from, to);
            (
                "Line",
                rsx! {
                    div { class: "pair",
                        LengthField { label: "From X", value: from[0], units, on_commit: move |v| upd(Box::new(move |s| if let Shape::Line { from, .. } = s { from[0] = v })) }
                        LengthField { label: "From Y", value: from[1], units, on_commit: move |v| upd(Box::new(move |s| if let Shape::Line { from, .. } = s { from[1] = v })) }
                    }
                    div { class: "pair",
                        LengthField { label: "To X", value: to[0], units, on_commit: move |v| upd(Box::new(move |s| if let Shape::Line { to, .. } = s { to[0] = v })) }
                        LengthField { label: "To Y", value: to[1], units, on_commit: move |v| upd(Box::new(move |s| if let Shape::Line { to, .. } = s { to[1] = v })) }
                    }
                    div { class: "pair",
                        LengthField { label: "Length", value: len, units,
                            on_commit: move |v: f64| upd(Box::new(move |s| if let Shape::Line { from, to, .. } = s { *to = round_pt(polar(*from, v, ang)) })) }
                        NumberField { label: "Angle", value: Some((ang * 100.0).round() / 100.0), suffix: "°",
                            on_commit: move |v: Option<f64>| upd(Box::new(move |s| if let Shape::Line { from, to, .. } = s { *to = round_pt(polar(*from, len, v.unwrap_or(0.0))) })) }
                    }
                },
            )
        }
        Shape::Polyline { points, closed, .. } => {
            let mut total: f64 = points.windows(2).map(|w| dist(w[0], w[1])).sum();
            if closed && points.len() > 2 {
                total += dist(points[points.len() - 1], points[0]);
            }
            (
                "Polyline",
                rsx! {
                    label { class: "check",
                        input { r#type: "checkbox", checked: closed,
                            onchange: move |e: FormEvent| { let c = e.checked(); upd(Box::new(move |s| if let Shape::Polyline { closed, .. } = s { *closed = c })) } }
                        "Closed"
                    }
                    p { class: "muted", "{points.len()} points · total length {units.format(total)}" }
                    for (k , pt) in points.iter().copied().enumerate() {
                        div { class: "pair point-row",
                            LengthField { label: "P{k + 1} X", value: pt[0], units, on_commit: move |v| upd(Box::new(move |s| if let Shape::Polyline { points, .. } = s { points[k][0] = v })) }
                            LengthField { label: "Y", value: pt[1], units, on_commit: move |v| upd(Box::new(move |s| if let Shape::Polyline { points, .. } = s { points[k][1] = v })) }
                            button { class: "icon-btn", title: "Remove point",
                                onclick: move |_| upd(Box::new(move |s| if let Shape::Polyline { points, .. } = s && points.len() > 2 { points.remove(k); })), "×" }
                        }
                    }
                },
            )
        }
        Shape::Rect { at, size, .. } => (
            "Rectangle",
            rsx! {
                div { class: "pair",
                    LengthField { label: "X", value: at[0], units, on_commit: move |v| upd(Box::new(move |s| if let Shape::Rect { at, .. } = s { at[0] = v })) }
                    LengthField { label: "Y", value: at[1], units, on_commit: move |v| upd(Box::new(move |s| if let Shape::Rect { at, .. } = s { at[1] = v })) }
                }
                div { class: "pair",
                    LengthField { label: "Width", value: size[0], units, on_commit: move |v: f64| upd(Box::new(move |s| if let Shape::Rect { size, .. } = s { size[0] = v.abs() })) }
                    LengthField { label: "Height", value: size[1], units, on_commit: move |v: f64| upd(Box::new(move |s| if let Shape::Rect { size, .. } = s { size[1] = v.abs() })) }
                }
            },
        ),
        Shape::Circle { center, radius, .. } => (
            "Circle",
            rsx! {
                div { class: "pair",
                    LengthField { label: "Center X", value: center[0], units, on_commit: move |v| upd(Box::new(move |s| if let Shape::Circle { center, .. } = s { center[0] = v })) }
                    LengthField { label: "Center Y", value: center[1], units, on_commit: move |v| upd(Box::new(move |s| if let Shape::Circle { center, .. } = s { center[1] = v })) }
                }
                div { class: "pair",
                    LengthField { label: "Radius", value: radius, units, on_commit: move |v: f64| upd(Box::new(move |s| if let Shape::Circle { radius, .. } = s { *radius = v.abs() })) }
                    LengthField { label: "Diameter", value: 2.0 * radius, units, on_commit: move |v: f64| upd(Box::new(move |s| if let Shape::Circle { radius, .. } = s { *radius = v.abs() / 2.0 })) }
                }
            },
        ),
        Shape::Arc {
            center,
            radius,
            start,
            end,
            ..
        } => (
            "Arc",
            rsx! {
                div { class: "pair",
                    LengthField { label: "Center X", value: center[0], units, on_commit: move |v| upd(Box::new(move |s| if let Shape::Arc { center, .. } = s { center[0] = v })) }
                    LengthField { label: "Center Y", value: center[1], units, on_commit: move |v| upd(Box::new(move |s| if let Shape::Arc { center, .. } = s { center[1] = v })) }
                }
                LengthField { label: "Radius", value: radius, units, on_commit: move |v: f64| upd(Box::new(move |s| if let Shape::Arc { radius, .. } = s { *radius = v.abs() })) }
                div { class: "pair",
                    NumberField { label: "Start", value: Some(start), suffix: "°", on_commit: move |v: Option<f64>| upd(Box::new(move |s| if let Shape::Arc { start, .. } = s { *start = v.unwrap_or(0.0) })) }
                    NumberField { label: "End", value: Some(end), suffix: "°", on_commit: move |v: Option<f64>| upd(Box::new(move |s| if let Shape::Arc { end, .. } = s { *end = v.unwrap_or(0.0) })) }
                }
            },
        ),
        Shape::Text { at, text, size } => (
            "Text",
            rsx! {
                TextField {
                    label: "Text",
                    value: text,
                    autofocus: focus_text,
                    id: TEXT_INPUT_ID,
                    // Typing updates the plan live; one undo step per edit.
                    on_live: move |(v, first): (String, bool)| {
                        if first {
                            app.checkpoint();
                        }
                        app.mutate(|p| {
                            if let Some(Shape::Text { text, .. }) = p.floors.get_mut(floor).and_then(|f| f.shapes.get_mut(idx)) {
                                *text = v;
                            }
                        });
                    },
                    on_commit: move |v: String| app.mutate(|p| {
                        if let Some(Shape::Text { text, .. }) = p.floors.get_mut(floor).and_then(|f| f.shapes.get_mut(idx)) {
                            *text = v;
                        }
                    }),
                }
                LengthField { label: "Size", value: size, units, on_commit: move |v: f64| upd(Box::new(move |s| if let Shape::Text { size, .. } = s { *size = v.abs().max(0.1) })) }
                div { class: "pair",
                    LengthField { label: "X", value: at[0], units, on_commit: move |v| upd(Box::new(move |s| if let Shape::Text { at, .. } = s { at[0] = v })) }
                    LengthField { label: "Y", value: at[1], units, on_commit: move |v| upd(Box::new(move |s| if let Shape::Text { at, .. } = s { at[1] = v })) }
                }
            },
        ),
    };

    rsx! {
        SideHeader { title, sub: format!("Drawing · #{}", idx + 1) }
        {style_field}
        {body}
        div { class: "actions",
            button { class: "danger", onclick: move |_| app.delete_selection(), "Delete" }
        }
    }
}

fn round_pt(p: [f64; 2]) -> [f64; 2] {
    [
        (p[0] * 1000.0).round() / 1000.0,
        (p[1] * 1000.0).round() / 1000.0,
    ]
}

#[component]
fn PanelInspector(id: String) -> Element {
    let mut app = use_context::<App>();
    let p = app.project.read();
    let Some(panel) = p.panel(&id).cloned() else {
        return rsx! {};
    };
    let placed = panel
        .floor
        .as_ref()
        .and_then(|f| p.floors.iter().find(|x| &x.id == f))
        .map(|f| f.name.clone());
    let used: u32 = panel.breakers.iter().map(|b| b.slots.len() as u32).sum();
    let sub = format!(
        "Panel {} · {used}/{} slots used · {} breakers",
        panel.id,
        panel.slots,
        panel.breakers.len()
    );
    drop(p);

    let pid = id.clone();
    let upd = Callback::new(move |f: Box<dyn FnOnce(&mut Panel)>| {
        let id = pid.clone();
        app.edit(move |p| {
            if let Some(x) = p.panel_mut(&id) {
                f(x)
            }
        })
    });

    if !app.editing() {
        return rsx! {
            SideHeader { title: panel.name.clone(), sub, PanelIcon {} }
            if !panel.notes.is_empty() {
                p { class: "notes", "{panel.notes}" }
            }
            div { class: "actions",
                button { onclick: move |_| app.page.set(Page::Panels), "Show breakers" }
            }
        };
    }

    let (id1, id2, id3) = (id.clone(), id.clone(), id.clone());
    rsx! {
        SideHeader { title: panel.name.clone(), sub, PanelIcon {} }
        TextField { label: "Name", value: panel.name.clone(), on_commit: move |v: String| upd(Box::new(move |x| x.name = v)) }
        NumberField { label: "Slots", value: Some(panel.slots as f64),
            on_commit: move |v: Option<f64>| {
                let n = v.unwrap_or(0.0).round().max(1.0) as u32;
                upd(Box::new(move |x| x.slots = n))
            }
        }
        SelectField {
            label: "Layout",
            value: if panel.layout == PanelLayout::Rows { "rows".to_string() } else { "two-column".to_string() },
            options: vec![("two-column".into(), "Two columns".into()), ("rows".into(), "Rows (DIN rail)".into())],
            on_change: move |v: String| upd(Box::new(move |x| x.layout = if v == "rows" { PanelLayout::Rows } else { PanelLayout::TwoColumn })),
        }
        if panel.layout == PanelLayout::TwoColumn {
            div { class: "pair",
                SelectField {
                    label: "Odd slots on",
                    value: format!("{:?}", panel.odd_side),
                    options: vec![("Left".into(), "Left".into()), ("Right".into(), "Right".into())],
                    on_change: move |v: String| {
                        let side = if v == "Right" { crate::model::Side::Right } else { crate::model::Side::Left };
                        upd(Box::new(move |x| x.odd_side = side))
                    },
                }
                SelectField {
                    label: "Slot 1 at",
                    value: format!("{:?}", panel.first_slot),
                    options: vec![("Top".into(), "Top".into()), ("Bottom".into(), "Bottom".into())],
                    on_change: move |v: String| {
                        let end = if v == "Bottom" { crate::model::VEnd::Bottom } else { crate::model::VEnd::Top };
                        upd(Box::new(move |x| x.first_slot = end))
                    },
                }
            }
        }
        if panel.layout == PanelLayout::Rows {
            NumberField { label: "Modules per row", value: Some(panel.modules_per_row as f64),
                on_commit: move |v: Option<f64>| { let n = v.unwrap_or(12.0).round().max(1.0) as u32; upd(Box::new(move |x| x.modules_per_row = n)) } }
        }
        TextField { label: "Notes", value: panel.notes.clone(), multiline: true, on_commit: move |v: String| upd(Box::new(move |x| x.notes = v)) }
        div { class: "field",
            span { "On plan" }
            div { class: "muted", {placed.clone().unwrap_or_else(|| "Not placed on a floor".into())} }
        }
        div { class: "actions",
            button { onclick: move |_| app.page.set(Page::Panels), "Edit breakers" }
            button {
                onclick: move |_| {
                    if app.current_floor().is_none() {
                        app.show_floor(0);
                    }
                    app.tool.set(Tool::PlacePanel(id1.clone()));
                    app.notify("Click on the floor plan to place the panel");
                },
                if placed.is_some() { "Move to current floor" } else { "Place on floor" }
            }
            if placed.is_some() {
                button { onclick: move |_| upd(Box::new(|x| { x.floor = None; x.at = None; })), "Remove from plan" }
            }
        }
        TextField { label: "Id", value: id.clone(),
            on_commit: move |v: String| {
                if try_rename(app, &id2, v.clone(), |p, o, n| p.rename_panel(o, n)) {
                    app.sel.set(Sel::Panel(v.trim().to_string()));
                }
            }
        }
        div { class: "actions",
            button { class: "danger",
                onclick: move |_| {
                    if confirm(&format!("Delete panel \"{id3}\" and all its breakers?")) {
                        app.delete_selection();
                    }
                },
                "Delete panel"
            }
        }
    }
}

#[component]
fn BreakerInspector(id: String) -> Element {
    let mut app = use_context::<App>();
    let p = app.project.read();
    let Some((panel, b)) = p.breaker(&id).map(|(p, b)| (p.clone(), b.clone())) else {
        return rsx! {};
    };
    drop(p);
    let title = if b.label.is_empty() {
        format!("Breaker {}", b.id)
    } else {
        b.label.clone()
    };
    let amps = b
        .amps
        .map(|a| format!(" · {} A", crate::units::trim_num(a, 1)))
        .unwrap_or_default();
    let sub = format!("{} · {}{amps}", panel.name, slots_text(&b.slots));

    if !app.editing() {
        return rsx! {
            SideHeader { title, sub }
            if !b.notes.is_empty() {
                p { class: "notes", "{b.notes}" }
            }
            FieldsTable { fields: b.fields.clone() }
            h3 { "On this circuit" }
            CircuitItems { breaker: b.id.clone() }
        };
    }

    let bid = id.clone();
    let upd = Callback::new(move |f: Box<dyn FnOnce(&mut crate::model::Breaker)>| {
        let id = bid.clone();
        app.edit(move |p| {
            if let Some(x) = p.breaker_mut(&id) {
                f(x)
            }
        })
    });
    let assigning = app.assign.read().as_deref() == Some(id.as_str());
    let poles = b.slots.len().max(1) as u32;
    let first = b.slots.first().copied().unwrap_or(1);
    let (p1, p2, id1, id2, id3) = (
        panel.clone(),
        panel.clone(),
        id.clone(),
        id.clone(),
        id.clone(),
    );

    // Moves/resizes the breaker if the target slots are free.
    let set_slots = move |panel: &Panel, first: u32, poles: u32, id: &str| match pole_slots(
        panel, first, poles,
    ) {
        Some(slots) if slots_free(panel, &slots, Some(id)) => {
            upd(Box::new(move |x| x.slots = slots));
        }
        _ => app.error("Those slots are not available"),
    };

    rsx! {
        SideHeader { title, sub }
        TextField { label: "Label", value: b.label.clone(), placeholder: "e.g. Kitchen counter", on_commit: move |v: String| upd(Box::new(move |x| x.label = v)) }
        div { class: "pair",
            NumberField { label: "Amps", value: b.amps, optional: true, suffix: "A", on_commit: move |v| upd(Box::new(move |x| x.amps = v)) }
            SelectField {
                label: "Poles",
                value: poles.to_string(),
                options: vec![("1".into(), "1 (120 V)".into()), ("2".into(), "2 (240 V)".into()), ("3".into(), "3".into())],
                on_change: move |v: String| set_slots(&p1, first, v.parse().unwrap_or(1), &id1),
            }
        }
        NumberField { label: "First slot", value: Some(first as f64),
            on_commit: move |v: Option<f64>| set_slots(&p2, v.unwrap_or(1.0).round().max(1.0) as u32, poles, &id2) }
        TextField { label: "Notes", value: b.notes.clone(), multiline: true, on_commit: move |v: String| upd(Box::new(move |x| x.notes = v)) }
        FieldsEditor { fields: b.fields.clone(), on_change: move |f| upd(Box::new(move |x| x.fields = f)) }
        div { class: "actions",
            button {
                class: if assigning { "primary" } else { "" },
                onclick: move |_| {
                    if assigning {
                        app.assign.set(None);
                    } else {
                        app.assign.set(Some(id3.clone()));
                        app.tool.set(Tool::Select);
                        if app.current_floor().is_none() {
                            app.show_floor(0);
                        }
                    }
                },
                if assigning { "Done assigning" } else { "Assign items on plan…" }
            }
        }
        if assigning {
            p { class: "hint", "Click items on any floor to connect or disconnect them. Esc to finish." }
        }
        h3 { "On this circuit" }
        CircuitItems { breaker: b.id.clone() }
        TextField { label: "Id", value: id.clone(),
            on_commit: move |v: String| {
                if try_rename(app, &id, v.clone(), |p, o, n| p.rename_breaker(o, n)) {
                    app.sel.set(Sel::Breaker(v.trim().to_string()));
                }
            }
        }
        div { class: "actions",
            button { class: "danger", onclick: move |_| app.delete_selection(), "Delete breaker" }
        }
    }
}

#[component]
fn ProjectInspector() -> Element {
    let mut app = use_context::<App>();
    let p = app.project.read().clone();
    let problems = crate::validate::validate(&p);
    let floors: Vec<(usize, String, String)> = p
        .floors
        .iter()
        .enumerate()
        .map(|(i, f)| (i, f.id.clone(), f.name.clone()))
        .collect();
    let nfloors = floors.len();
    let panels: Vec<(String, String, usize)> = p
        .panels
        .iter()
        .map(|x| (x.id.clone(), x.name.clone(), x.breakers.len()))
        .collect();

    rsx! {
        div { class: "side-head",
            div { class: "side-title",
                h2 { "Project" }
                small { "{p.items.len()} items · {p.panels.len()} panels" }
            }
        }
        TextField { label: "Name", value: p.name.clone(), on_commit: move |v: String| app.edit(|p| p.name = v) }
        SelectField {
            label: "Units",
            value: p.units.suffix().to_string(),
            options: vec![("in".into(), "Inches (feet & inches)".into()), ("mm".into(), "Millimeters".into())],
            on_change: move |v: String| {
                let to = if v == "mm" { Units::Millimeters } else { Units::Inches };
                app.edit(|p| p.convert_units(to));
                app.fit();
            },
        }

        h3 { "Floors" }
        for (i , fid , name) in floors {
            div { class: "list-row", key: "{fid}",
                input { value: "{name}", onchange: move |e: FormEvent| { let v = e.value(); app.edit(|p| p.floors[i].name = v) } }
                button { class: "icon-btn", title: "Move up", disabled: i == 0, onclick: move |_| { app.edit(|p| p.floors.swap(i, i - 1)); app.show_floor(i - 1); }, "↑" }
                button { class: "icon-btn", title: "Move down", disabled: i + 1 == nfloors, onclick: move |_| { app.edit(|p| p.floors.swap(i, i + 1)); app.show_floor(i + 1); }, "↓" }
                button { class: "icon-btn", title: "Delete floor", disabled: nfloors == 1,
                    onclick: move |_| {
                        if confirm(&format!("Delete floor \"{name}\" with its drawing and items?")) {
                            let fid = fid.clone();
                            app.edit(|p| p.delete_floor(&fid));
                            app.show_floor(0);
                        }
                    },
                    "×"
                }
            }
        }
        button { class: "link",
            onclick: move |_| {
                let id = app.project.read().next_id("floor");
                let n = app.project.read().floors.len() + 1;
                app.edit(|p| p.floors.push(crate::model::Floor { id, name: format!("Floor {n}"), shapes: vec![] }));
                app.show_floor(n - 1);
            },
            "+ Add floor"
        }

        h3 { "Panels" }
        for (id , name , n) in panels {
            button { class: "row", onclick: move |_| app.sel.set(Sel::Panel(id.clone())),
                PanelIcon {}
                span { "{name}" }
                small { class: "muted", "{n} breakers" }
            }
        }
        button { class: "link", onclick: move |_| add_panel(app), "+ Add panel" }

        if !problems.is_empty() {
            h3 { class: "warn", "Problems ({problems.len()})" }
            ul { class: "problems",
                for msg in problems {
                    li { "{msg}" }
                }
            }
        }

        h3 { "Shortcuts" }
        dl { class: "fields shortcuts",
            dt { "V L R C D T" } dd { "Select, Line, Rect, Circle, Door, Text" }
            dt { "P A" } dd { "Polyline, Arc" }
            dt { "F" } dd { "Flip the selected door's swing" }
            dt { "Shift" } dd { "Lock horizontal / vertical" }
            dt { "Alt" } dd { "Disable snapping" }
            dt { "Enter / dbl-click" } dd { "Finish polyline" }
            dt { "Esc" } dd { "Cancel / back to Select" }
            dt { "Del" } dd { "Delete selection" }
            dt { "⌘Z / ⇧⌘Z" } dd { "Undo / Redo" }
            dt { "⌘C / ⌘V / ⌘D" } dd { "Copy, paste (at the mouse), duplicate" }
            dt { "Drag" } dd { "Pan (empty area), wheel to zoom" }
        }
    }
}

pub fn add_panel(mut app: App) {
    let p = app.project.read();
    let letter = (b'A'..=b'Z')
        .map(|c| (c as char).to_string())
        .find(|l| p.panel(l).is_none() && p.unique_id(l) == *l);
    let id = letter.unwrap_or_else(|| p.next_id("panel"));
    let n = p.panels.len() + 1;
    drop(p);
    let panel = Panel {
        id: id.clone(),
        name: format!("Panel {id}"),
        slots: 32,
        layout: PanelLayout::TwoColumn,
        modules_per_row: 12,
        odd_side: Default::default(),
        first_slot: Default::default(),
        floor: None,
        at: None,
        notes: String::new(),
        breakers: vec![],
    };
    app.edit(|p| p.panels.push(panel));
    let _ = n;
    app.sel.set(Sel::Panel(id));
    app.page.set(Page::Panels);
}

/// Viewer landing info: legend and hints.
#[component]
fn Overview() -> Element {
    let app = use_context::<App>();
    let p = app.project.read();
    let unassigned = p
        .items
        .iter()
        .filter(|i| p.effective_breaker(i).is_none())
        .count();
    rsx! {
        div { class: "side-head",
            div { class: "side-title",
                h2 { "{p.name}" }
                small { "{p.items.len()} items · {p.panels.len()} panels" }
            }
        }
        p { class: "muted", "Tap an outlet, switch or appliance to see its breaker. Tap a breaker to see everything on its circuit." }
        h3 { "Legend" }
        div { class: "legend",
            for kind in ItemKind::ALL {
                div { class: "row static", KindIcon { kind } span { "{kind.title()}" } }
            }
            div { class: "row static", PanelIcon {} span { "Breaker panel" } }
        }
        if unassigned > 0 {
            p { class: "muted", "{unassigned} item(s) are not assigned to a breaker." }
        }
    }
}
