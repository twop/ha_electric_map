//! Root component: layout, top bar, toolbar, start screen, keyboard shortcuts.

use std::collections::HashSet;

use dioxus::prelude::*;
use dioxus_primitives::ContentSide;

use crate::components::dropdown_menu::{
    DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger,
};
use crate::components::toggle_group::{ToggleGroup, ToggleItem};
use crate::components::tooltip::{Tooltip, TooltipContent, TooltipTrigger};

use crate::io;
use crate::model::{ItemKind, Project, Units};
use crate::state::{App, Mode, Page, SaveState, Screen, Sel, Tool};
use crate::ui::floor_view::FloorView;
use crate::ui::inspector::Inspector;
use crate::ui::panel_view::PanelsPage;
use crate::ui::symbols::KindIcon;

const STYLE: Asset = asset!("/assets/style.css");

#[component]
pub fn Root() -> Element {
    let view_only = io::query_param("mode").as_deref() == Some("view");
    let src = io::query_param("src");
    let theme = io::query_param("theme");
    let ha = src.is_none() && crate::ha::detect();
    let app = use_context_provider(|| App::new(view_only, ha));

    // Initial load: Home Assistant, else editor draft, else `?src=` URL, else the start screen.
    use_hook(move || {
        let draft = if view_only || ha { None } else { io::load_draft() };
        if ha {
            let mut screen = app.screen;
            screen.set(Screen::Loading);
            spawn(async move { load_from_ha(app).await });
        } else if let Some(p) = draft {
            app.load(p);
        } else if let Some(url) = src.clone() {
            let mut screen = app.screen;
            screen.set(Screen::Loading);
            spawn(async move {
                match io::fetch_project(&url).await {
                    Ok(p) => app.load(p),
                    Err(e) => {
                        screen.set(Screen::Start);
                        app.error(e);
                    }
                }
            });
        }
    });

    // Autosave the editor draft (in HA mode only as a crash backup).
    use_effect(move || {
        let p = app.project.read();
        if !app.view_only && *app.screen.read() == Screen::Main {
            io::save_draft(&p);
        }
    });

    // Autosave to Home Assistant shortly after the last change.
    let mut generation = use_signal(|| 0u64);
    use_effect(move || {
        let _ = app.project.read();
        let on = app.ha && !app.view_only && (app.autosave)();
        if !on || *app.screen.read() != Screen::Main || *app.save_state.peek() == SaveState::Conflict {
            return;
        }
        let g = *generation.peek() + 1;
        generation.set(g);
        spawn(async move {
            gloo_timers::future::TimeoutFuture::new(1500).await;
            if *generation.peek() == g && app.dirty() {
                save_to_ha(app, false).await;
            }
        });
    });

    // Follow saves made elsewhere (other tabs, devices, hand edits).
    use_hook(move || {
        if ha {
            spawn(async move { follow_ha(app).await });
        }
    });

    let theme_attr = theme.unwrap_or_default();
    let screen = app.screen.read().clone();
    rsx! {
        document::Stylesheet { href: STYLE }
        document::Title { "{app.project.read().name} · Electrical map" }
        div { class: "app", "data-theme": "{theme_attr}", tabindex: 0, onkeydown: move |e| on_key(app, e),
            // Take keyboard focus on load so shortcuts work without a click first.
            onmounted: move |e: MountedEvent| async move {
                let _ = e.set_focus(true).await;
            },
            match screen {
                Screen::Start => rsx! { StartScreen {} },
                Screen::Loading => rsx! { div { class: "empty", "Loading…" } },
                Screen::Main => rsx! { MainScreen {} },
            }
            // Lives outside menus/screens so it survives them closing while
            // the browser's file dialog is open.
            input {
                id: FILE_INPUT_ID,
                r#type: "file",
                accept: ".json,application/json",
                class: "hidden-file",
                onchange: move |e: FormEvent| async move { open_file(app, e).await },
            }
            Toast {}
        }
    }
}

fn typing_in_input() -> bool {
    web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.active_element())
        .map(|e| {
            matches!(
                e.tag_name().to_lowercase().as_str(),
                "input" | "textarea" | "select"
            )
        })
        .unwrap_or(false)
}

fn on_key(mut app: App, e: KeyboardEvent) {
    if typing_in_input() || *app.screen.read() != Screen::Main {
        return;
    }
    let m = e.modifiers();
    let cmd = m.ctrl() || m.meta();
    let editing = app.editing();
    if cmd && app.ha && !app.view_only && e.key() == Key::Character("s".into()) {
        e.prevent_default();
        spawn(async move { save_to_ha(app, false).await });
        return;
    }
    match e.key() {
        Key::Escape => {
            if !app.draft.read().is_empty() {
                app.draft.write().clear();
            } else if app.assign.read().is_some() || app.link.read().is_some() {
                app.assign.set(None);
                app.link.set(None);
            } else if *app.tool.read() != Tool::Select {
                app.tool.set(Tool::Select);
            } else {
                app.sel.set(Sel::None);
            }
        }
        Key::Enter if editing && *app.tool.read() == Tool::Polyline => {
            // Finish the polyline being drawn.
            let mut pts = app.draft.read().clone();
            pts.dedup();
            app.draft.write().clear();
            if let (Some(f), true) = (app.current_floor(), pts.len() >= 2) {
                app.edit(|p| {
                    p.floors[f].shapes.push(crate::model::Shape::Polyline {
                        points: pts,
                        closed: false,
                        style: crate::model::LineStyle::Wall,
                    })
                });
                let idx = app.project.read().floors[f].shapes.len() - 1;
                app.sel.set(Sel::Shape(f, idx));
            }
        }
        Key::Delete | Key::Backspace if editing => {
            e.prevent_default();
            app.delete_selection();
        }
        Key::Character(c) if cmd && editing && c.eq_ignore_ascii_case("z") => {
            e.prevent_default();
            if m.shift() { app.redo() } else { app.undo() }
        }
        Key::Character(c) if cmd && editing && c.eq_ignore_ascii_case("y") => {
            e.prevent_default();
            app.redo();
        }
        Key::Character(c) if cmd && editing && c.eq_ignore_ascii_case("c") => {
            if app.copy() {
                e.prevent_default();
            }
        }
        Key::Character(c) if cmd && editing && c.eq_ignore_ascii_case("v") => {
            e.prevent_default();
            app.paste(true);
        }
        Key::Character(c) if cmd && editing && c.eq_ignore_ascii_case("d") => {
            // Duplicate (also stops the browser's bookmark shortcut).
            e.prevent_default();
            if app.copy() {
                app.paste(false);
            }
        }
        Key::Character(c) if !cmd && editing && c.eq_ignore_ascii_case("f") => {
            flip_selected_door(app)
        }
        Key::Character(c) if !cmd && editing => {
            let tool = match c.to_lowercase().as_str() {
                "v" => Some(Tool::Select),
                "l" => Some(Tool::Line),
                "p" => Some(Tool::Polyline),
                "r" => Some(Tool::Rect),
                "c" => Some(Tool::Circle),
                "a" => Some(Tool::Arc),
                "d" => Some(Tool::Door),
                "t" => Some(Tool::Text),
                _ => None,
            };
            if let Some(t) = tool {
                set_tool(app, t);
            }
        }
        _ => {}
    }
}

/// `F`: flips the swing of the selected door.
fn flip_selected_door(app: App) {
    if let Sel::Shape(f, i) = app.sel.read().clone() {
        let is_door = matches!(
            app.project
                .read()
                .floors
                .get(f)
                .and_then(|fl| fl.shapes.get(i)),
            Some(crate::model::Shape::Door { .. })
        );
        if is_door {
            app.edit(|p| {
                if let crate::model::Shape::Door { swing, .. } = &mut p.floors[f].shapes[i] {
                    *swing = swing.flipped();
                }
            });
        }
    }
}

fn set_tool(mut app: App, t: Tool) {
    app.draft.write().clear();
    app.assign.set(None);
    app.link.set(None);
    if app.current_floor().is_none() && t != Tool::Select {
        app.show_floor(0);
    }
    app.tool.set(t);
}

#[component]
fn MainScreen() -> Element {
    let app = use_context::<App>();
    let page = *app.page.read();
    let has_sel = *app.sel.read() != Sel::None;
    let editing = app.editing();
    rsx! {
        TopBar {}
        if editing {
            Toolbar {}
        }
        if let Some(sw) = app.link.read().clone() {
            div { class: "banner",
                "Linking lights to "
                strong { {app.project.read().item(&sw).map(|i| if i.label.is_empty() { i.id.clone() } else { i.label.clone() }).unwrap_or_default()} }
                " — click lights, bulbs or outlets to link / unlink. "
                button { class: "link", onclick: move |_| { let mut l = app.link; l.set(None) }, "Done" }
            }
        }
        if let Some(b) = app.assign.read().clone() {
            div { class: "banner",
                "Assigning to "
                strong { {crate::ui::inspector::breaker_title(&app.project.read(), &b)} }
                " — click items to connect / disconnect. "
                button { class: "link", onclick: move |_| { let mut a = app.assign; a.set(None) }, "Done" }
            }
        }
        div { class: if has_sel || editing { "main with-side" } else { "main" },
            div { class: "stage",
                match page {
                    Page::Floor(f) => rsx! { FloorView { key: "{f}", floor: f } },
                    Page::Panels => rsx! { PanelsPage {} },
                }
            }
            Inspector {}
        }
    }
}

#[component]
fn TopBar() -> Element {
    let mut app = use_context::<App>();
    let p = app.project.read();
    let page = *app.page.read();
    let focus = app.focus_breaker();
    let tabs: Vec<(usize, String, usize)> = p
        .floors
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let n = focus
                .as_ref()
                .map(|b| p.items_on_breaker(b).filter(|it| it.floor == f.id).count())
                .unwrap_or(0);
            (i, f.name.clone(), n)
        })
        .collect();
    let name = p.name.clone();
    drop(p);
    let editing = app.editing();

    rsx! {
        header { class: if editing { "topbar editing" } else { "topbar" },
            span { class: "title", "{name}" }
            nav { class: "tabs",
                for (i , fname , n) in tabs {
                    button {
                        class: if page == Page::Floor(i) { "tab active" } else { "tab" },
                        onclick: move |_| app.show_floor(i),
                        "{fname}"
                        if n > 0 { span { class: "count", "{n}" } }
                    }
                }
                button {
                    class: if page == Page::Panels { "tab active" } else { "tab" },
                    onclick: move |_| { app.page.set(Page::Panels); app.draft.write().clear(); },
                    "Panels"
                }
            }
            div { class: "spacer" }
            if app.ha && !app.view_only {
                SaveStatus {}
            }
            if editing {
                FileMenu {}
            }
            if !app.view_only {
                div { class: "mode-switch",
                    ToggleGroup {
                        horizontal: true,
                        pressed: Some(HashSet::from([if editing { 0 } else { 1 }])),
                        on_pressed_change: move |set: HashSet<usize>| match set.iter().next() {
                            Some(0) => set_mode(app, Mode::Edit),
                            Some(_) => set_mode(app, Mode::View),
                            None => {}
                        },
                        ToggleItem { index: 0usize, title: "Edit the plan", "Edit" }
                        ToggleItem { index: 1usize, title: "View it the way the Home Assistant dashboard will", "View" }
                    }
                }
            }
        }
    }
}

fn set_mode(mut app: App, mode: Mode) {
    app.mode.set(mode);
    app.tool.set(Tool::Select);
    app.draft.write().clear();
    app.assign.set(None);
    app.link.set(None);
}

/// Main drawing tools; less common ones live in the "…" menu.
const MAIN_TOOLS: [(Tool, &str, &str); 6] = [
    (Tool::Select, "Select", "V"),
    (Tool::Line, "Line", "L"),
    (Tool::Rect, "Rect", "R"),
    (Tool::Circle, "Circle", "C"),
    (Tool::Door, "Door", "D"),
    (Tool::Text, "Text", "T"),
];
/// Item kinds shown directly; the rest are in the "…" menu.
const MAIN_KINDS: [ItemKind; 4] = [
    ItemKind::Outlet,
    ItemKind::Switch,
    ItemKind::Light,
    ItemKind::Appliance,
];
const MORE_KINDS: [ItemKind; 4] = [
    ItemKind::SecondarySwitch,
    ItemKind::Bulb,
    ItemKind::Junction,
    ItemKind::Other,
];
const MORE_TOOLS: [(Tool, &str, &str); 2] =
    [(Tool::Polyline, "Polyline", "P"), (Tool::Arc, "Arc", "A")];

#[component]
fn Toolbar() -> Element {
    let app = use_context::<App>();
    let tool = app.tool.read().clone();
    let main_pressed: HashSet<usize> = MAIN_TOOLS
        .iter()
        .position(|(t, ..)| *t == tool)
        .into_iter()
        .collect();
    let kind_pressed: HashSet<usize> = MAIN_KINDS
        .iter()
        .position(|k| tool == Tool::Item(*k))
        .into_iter()
        .collect();
    let more_kind = MORE_KINDS.iter().copied().find(|k| tool == Tool::Item(*k));
    let more_active = MORE_TOOLS
        .iter()
        .find(|(t, ..)| *t == tool)
        .map(|(_, label, _)| *label);
    rsx! {
        div { class: "toolbar",
            div { class: "group",
                ToggleGroup {
                    horizontal: true,
                    pressed: Some(main_pressed),
                    on_pressed_change: move |set: HashSet<usize>| {
                        if let Some(&i) = set.iter().next() {
                            set_tool(app, MAIN_TOOLS[i].0.clone());
                        }
                    },
                    for (i , (_ , label , key)) in MAIN_TOOLS.iter().enumerate() {
                        Tooltip {
                            TooltipTrigger {
                                r#as: move |attrs: Vec<Attribute>| rsx! {
                                    ToggleItem { index: i, attributes: attrs, "{label}" }
                                },
                            }
                            TooltipContent { side: ContentSide::Bottom, "{label} ({key})" }
                        }
                    }
                }
                DropdownMenu {
                    DropdownMenuTrigger { class: if more_active.is_some() { "more on" } else { "more" },
                        {more_active.unwrap_or("…")}
                        if more_active.is_some() { " ▾" }
                    }
                    DropdownMenuContent {
                        for (i , (t , label , key)) in MORE_TOOLS.iter().enumerate() {
                            DropdownMenuItem::<usize> {
                                value: i,
                                index: i,
                                on_select: move |i: usize| set_tool(app, MORE_TOOLS[i].0.clone()),
                                span { class: if tool == *t { "menu-label on" } else { "menu-label" }, "{label}" }
                                kbd { "{key}" }
                            }
                        }
                    }
                }
            }
            div { class: "group",
                ToggleGroup {
                    horizontal: true,
                    pressed: Some(kind_pressed),
                    on_pressed_change: move |set: HashSet<usize>| {
                        if let Some(&i) = set.iter().next() {
                            set_tool(app, Tool::Item(MAIN_KINDS[i]));
                        }
                    },
                    for (i , kind) in MAIN_KINDS.into_iter().enumerate() {
                        Tooltip {
                            TooltipTrigger {
                                r#as: move |attrs: Vec<Attribute>| rsx! {
                                    ToggleItem { index: i, attributes: attrs,
                                        KindIcon { kind }
                                        span { class: "tool-label", "{kind.title()}" }
                                    }
                                },
                            }
                            TooltipContent { side: ContentSide::Bottom, "Place {kind.title()}" }
                        }
                    }
                }
                DropdownMenu {
                    DropdownMenuTrigger { class: if more_kind.is_some() { "more on" } else { "more" },
                        if let Some(k) = more_kind {
                            KindIcon { kind: k }
                            span { class: "tool-label", "{k.title()}" }
                            " ▾"
                        } else {
                            "…"
                        }
                    }
                    DropdownMenuContent {
                        for (i , kind) in MORE_KINDS.into_iter().enumerate() {
                            DropdownMenuItem::<usize> {
                                value: i,
                                index: i,
                                on_select: move |i: usize| set_tool(app, Tool::Item(MORE_KINDS[i])),
                                KindIcon { kind }
                                span { class: if tool == Tool::Item(kind) { "menu-label on" } else { "menu-label" }, "{kind.title()}" }
                            }
                        }
                    }
                }
            }
            div { class: "group",
                button { class: "tool", title: "Undo (⌘Z)", disabled: !app.can_undo(), onclick: move |_| app.undo(), "Undo" }
                button { class: "tool", title: "Redo (⇧⌘Z)", disabled: !app.can_redo(), onclick: move |_| app.redo(), "Redo" }
            }
            ToolHint {}
        }
    }
}

#[component]
fn ToolHint() -> Element {
    let app = use_context::<App>();
    let n = app.draft.read().len();
    let hint = match &*app.tool.read() {
        Tool::Select => "Click to select, drag to move. Drag empty space to pan.",
        Tool::Line if n == 0 => "Click the start point.",
        Tool::Line => "Click the end point. Shift = straight.",
        Tool::Polyline if n == 0 => {
            "Click points. Enter / double-click to finish, click the first point to close."
        }
        Tool::Polyline => "Next point… Enter to finish, Esc to cancel.",
        Tool::Rect if n == 0 => "Click a corner.",
        Tool::Rect => "Click the opposite corner.",
        Tool::Circle if n == 0 => "Click the center.",
        Tool::Circle => "Click to set the radius.",
        Tool::Arc if n == 0 => "Click the arc center (e.g. a door hinge).",
        Tool::Arc if n == 1 => "Click where the arc starts (sets the radius).",
        Tool::Arc => "Click where the arc ends (clockwise).",
        Tool::Door if n == 0 => "Click the hinge side of the opening.",
        Tool::Door if n == 1 => "Click the other side of the opening (latch).",
        Tool::Door => "Click on the side the door opens into.",
        Tool::Text => "Click to place a text label.",
        Tool::Item(_) => "Click to place. Esc when done.",
        Tool::PlacePanel(_) => "Click to place the panel.",
    };
    rsx! { span { class: "hint", "{hint}" } }
}

#[derive(Clone, Copy, PartialEq)]
enum FileAction {
    Save,
    Autosave,
    Export,
    Open,
    Reload,
    Close,
}

#[component]
fn FileMenu() -> Element {
    let app = use_context::<App>();
    let src = io::query_param("src");
    let mut actions = vec![];
    if app.ha {
        actions.push((FileAction::Save, "Save to Home Assistant  ⌘S".to_string()));
        let mark = if (app.autosave)() { "✓" } else { "  " };
        actions.push((FileAction::Autosave, format!("{mark} Autosave")));
    }
    actions.push((FileAction::Export, "Export JSON…".into()));
    actions.push((
        FileAction::Open,
        if app.ha { "Import JSON…" } else { "Open JSON…" }.into(),
    ));
    if src.is_some() {
        actions.push((FileAction::Reload, "Reload from URL".into()));
    }
    if !app.ha {
        actions.push((FileAction::Close, "Close project".into()));
    }
    let on_select = move |a: FileAction| file_action(app, a, src.clone());
    rsx! {
        DropdownMenu { class: "menu",
            DropdownMenuTrigger { "File ▾" }
            DropdownMenuContent { class: "align-right",
                for (i , (action , label)) in actions.into_iter().enumerate() {
                    DropdownMenuItem::<FileAction> { value: action, index: i, on_select: on_select.clone(), "{label}" }
                }
            }
        }
    }
}

fn file_action(mut app: App, action: FileAction, src: Option<String>) {
    match action {
        FileAction::Save => {
            spawn(async move { save_to_ha(app, false).await });
        }
        FileAction::Autosave => {
            let on = !app.autosave.peek().to_owned();
            app.autosave.set(on);
            io::set_autosave(on);
            app.notify(if on { "Autosave on" } else { "Autosave off" });
        }
        FileAction::Export => {
            let p = app.project.read().clone();
            if let Err(e) = io::download(&io::file_name_for(&p), &io::project_to_json(&p)) {
                app.error(e);
            }
        }
        FileAction::Open => pick_file(app),
        FileAction::Reload => {
            let Some(url) = src else { return };
            if crate::ui::inspector::confirm(&format!("Replace the current project with {url}?")) {
                spawn(async move {
                    match io::fetch_project(&url).await {
                        Ok(p) => app.load(p),
                        Err(e) => app.error(e),
                    }
                });
            }
        }
        FileAction::Close => {
            if crate::ui::inspector::confirm(
                "Close this project? Export it first if you want to keep it.",
            ) {
                io::clear_draft();
                app.screen.set(Screen::Start);
            }
        }
    }
}

async fn load_from_ha(mut app: App) {
    match crate::ha::load(None).await {
        Ok(crate::ha::Fetched::Project(p, etag)) => {
            app.load(p.clone());
            app.saved.set(Some(p));
            app.remote_etag.set(Some(etag));
            app.save_state.set(SaveState::Idle);
        }
        Ok(_) => {
            // Nothing saved yet: start screen; the first save creates the file.
            app.saved.set(None);
            app.remote_etag.set(None);
            app.screen.set(Screen::Start);
        }
        Err(e) => {
            app.screen.set(Screen::Start);
            app.error(e);
        }
    }
}

/// Saves the current project to HA. `force` overwrites a version saved elsewhere.
async fn save_to_ha(mut app: App, force: bool) {
    if *app.save_state.peek() == SaveState::Saving {
        return;
    }
    loop {
        let snapshot = app.project.peek().clone();
        let etag = if force { None } else { app.remote_etag.peek().clone() };
        app.save_state.set(SaveState::Saving);
        match crate::ha::save(&snapshot, etag.as_deref()).await {
            Ok(tag) => {
                app.remote_etag.set(Some(tag));
                app.saved.set(Some(snapshot));
                app.save_state.set(SaveState::Idle);
            }
            Err(crate::ha::SaveError::Conflict) => {
                app.save_state.set(SaveState::Conflict);
                return;
            }
            Err(crate::ha::SaveError::Other(e)) => {
                app.save_state.set(SaveState::Failed(e.clone()));
                app.error(e);
                return;
            }
        }
        // Edits made while saving: save again (autosave would have skipped them).
        if !(*app.autosave.peek() && app.dirty()) {
            return;
        }
    }
}

/// Picks up saves made elsewhere (checks every 30 s while visible). The editor only does so
/// while it has no unsaved changes; otherwise the next save reports the conflict.
async fn follow_ha(mut app: App) {
    loop {
        gloo_timers::future::TimeoutFuture::new(30_000).await;
        let busy = !app.view_only
            && (*app.screen.peek() != Screen::Main
                || app.dirty()
                || *app.save_state.peek() != SaveState::Idle);
        if busy {
            continue;
        }
        let visible = web_sys::window()
            .and_then(|w| w.document())
            .is_none_or(|d| d.visibility_state() == web_sys::VisibilityState::Visible);
        if !visible {
            continue;
        }
        let etag = app.remote_etag.peek().clone();
        if let Ok(crate::ha::Fetched::Project(p, tag)) = crate::ha::load(etag.as_deref()).await {
            // Edited while the request was in flight: keep the local changes.
            if !app.view_only && app.dirty() {
                continue;
            }
            if *app.screen.peek() == Screen::Main {
                app.replace_remote(p.clone());
            } else {
                app.load(p.clone());
            }
            app.saved.set(Some(p));
            app.remote_etag.set(Some(tag));
        }
    }
}

/// "Saved" / "Unsaved" / "Saving…" next to the File menu; resolves save conflicts.
#[component]
fn SaveStatus() -> Element {
    let app = use_context::<App>();
    if *app.screen.read() != Screen::Main {
        return rsx! {};
    }
    let state = app.save_state.read().clone();
    let dirty = app.dirty();
    let save = move |_| {
        spawn(async move { save_to_ha(app, false).await });
    };
    match state {
        SaveState::Conflict => rsx! {
            span { class: "save-status conflict",
                span { "Changed elsewhere" }
                button {
                    title: "Discard your changes and load the version saved in Home Assistant",
                    onclick: move |_| {
                        if crate::ui::inspector::confirm("Discard your unsaved changes and load the version saved in Home Assistant?") {
                            spawn(async move { load_from_ha(app).await });
                        }
                    },
                    "Reload"
                }
                button {
                    title: "Replace the version in Home Assistant with yours",
                    onclick: move |_| {
                        let mut app = app;
                        app.save_state.set(SaveState::Idle);
                        spawn(async move { save_to_ha(app, true).await });
                    },
                    "Overwrite"
                }
            }
        },
        SaveState::Saving => rsx! { span { class: "save-status", "Saving…" } },
        SaveState::Failed(e) => rsx! {
            button { class: "save-status unsaved", title: "{e}", onclick: save, "Save failed · retry" }
        },
        SaveState::Idle if dirty => rsx! {
            button { class: "save-status unsaved", title: "Save to Home Assistant (⌘S)", onclick: save, "Unsaved" }
        },
        SaveState::Idle => rsx! {
            span { class: "save-status", title: "Saved to Home Assistant", "Saved" }
        },
    }
}

const FILE_INPUT_ID: &str = "open-json-input";

/// Opens the browser's file picker (handled by the always-mounted file input).
fn pick_file(app: App) {
    use wasm_bindgen::JsCast;
    let input = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.get_element_by_id(FILE_INPUT_ID))
        .and_then(|e| e.dyn_into::<web_sys::HtmlInputElement>().ok());
    match input {
        Some(input) => {
            // Clear it so choosing the same file again still fires `change`.
            input.set_value("");
            input.click();
        }
        None => app.error("File picker is not available"),
    }
}

async fn open_file(app: App, e: FormEvent) {
    let files = e.files();
    let Some(file) = files.into_iter().next() else {
        app.notify("No file selected");
        return;
    };
    let name = file.name();
    let text = match file.read_string().await {
        Ok(t) => t,
        Err(err) => {
            app.error(format!("Could not read {name}: {err}"));
            return;
        }
    };
    match io::project_from_json(&text) {
        Ok(p) => {
            let problems = crate::validate::validate(&p).len();
            app.load(p);
            if problems == 0 {
                app.notify(format!("Opened {name}"));
            }
        }
        Err(err) => app.error(format!("{name}: {err}")),
    }
}

#[component]
fn StartScreen() -> Element {
    let app = use_context::<App>();
    let mut name = use_signal(|| "My house".to_string());
    let mut units = use_signal(|| Units::Inches);
    let mut floors = use_signal(|| 1usize);
    if app.view_only {
        let msg = if app.ha {
            "No plan saved yet. Open Electrical in the Home Assistant sidebar to create one."
        } else {
            "No plan to show. Pass its URL as ?src=…"
        };
        return rsx! { div { class: "empty", "{msg}" } };
    }
    rsx! {
        div { class: "start",
            div { class: "start-box",
                h1 { "Electrical map" }
                p { class: "muted", "Floor plans, breaker panels, and what's on each circuit." }
                h3 { "New project" }
                label { class: "field",
                    span { "Name" }
                    input { value: "{name}", oninput: move |e| name.set(e.value()) }
                }
                div { class: "pair",
                    label { class: "field",
                        span { "Units" }
                        select { onchange: move |e| units.set(if e.value() == "mm" { Units::Millimeters } else { Units::Inches }),
                            option { value: "in", "Inches" }
                            option { value: "mm", "Millimeters" }
                        }
                    }
                    label { class: "field",
                        span { "Floors" }
                        input { r#type: "number", min: 1, max: 20, value: "{floors}",
                            oninput: move |e| floors.set(e.value().parse().unwrap_or(1usize).clamp(1, 20)) }
                    }
                }
                button { class: "primary",
                    onclick: move |_| {
                        let mut p = Project::new(&name.read(), units());
                        p.floors = (1..=floors()).map(|n| crate::model::Floor { id: format!("floor-{n}"), name: format!("Floor {n}"), shapes: vec![] }).collect();
                        app.load(p);
                    },
                    "Create"
                }
                h3 { "Or" }
                div { class: "actions",
                    button { onclick: move |_| pick_file(app), "Open JSON file…" }
                    button { onclick: move |_| app.load(io::demo_project()), "Open demo house" }
                }
            }
        }
    }
}

#[component]
fn Toast() -> Element {
    let mut app = use_context::<App>();
    let msg = app.toast.read().clone();
    rsx! {
        if let Some(t) = msg {
            div {
                class: if t.error { "toast error" } else { "toast" },
                role: if t.error { "alert" } else { "status" },
                onclick: move |_| app.toast.set(None),
                span { "{t.message}" }
                button { class: "icon-btn", title: "Dismiss", "×" }
            }
        }
    }
}
