# AGENTS.md

Guide for AI coding agents (and humans) working on this repo.

## What this is

**Electrical map**: a web app that documents a house's wiring. You draw floor plans to scale, add
breaker panels and breakers, place outlets, switches, lights and appliances, and connect each one to
the breaker that feeds it. It has two modes:

- **Editor** (default): builds the project. Autosaves a draft to localStorage. Import/export JSON.
- **Viewer** (`?mode=view`): read-only, touch-friendly. Embedded in Home Assistant through an iframe
  (Webpage card). Tap an item to see its breaker; tap a breaker to see its whole circuit.

In Home Assistant, the `electrical_map` integration (`custom_components/electrical_map`, Python,
installable through HACS) serves the bundle at `/electrical_map/`, adds a sidebar panel (an iframe),
and stores the project at `<config>/electrical_map/house.json` behind `GET/PUT
/api/electrical_map/project` (HA auth, ETag / `If-Match` conflict detection). The app detects that it
runs in an HA iframe (`ha::detect`, the parent has `hassConnection`), borrows the parent's access
token, autosaves there, and polls for saves made elsewhere. Without HA, `?src=<url>` loads a static
file.

The app is generic: nothing in the code is specific to one house. A whole project is **one JSON
file** (`examples/demo-house.json` is a fictional sample), described by `schema/project.schema.json`.

Stack: Rust + **Dioxus 0.7** (web/WASM only, no server), `serde`, `schemars`, `web-sys`, `gloo-net`.

## Commands

```sh
dx serve --web                      # dev server with hot reload, http://127.0.0.1:8080
cargo test                          # unit tests (model, units, JSON format, validation, schema)
UPDATE_SCHEMA=1 cargo test          # regenerate schema/project.schema.json after changing model.rs
cargo clippy --target wasm32-unknown-unknown
FILE=x.json cargo test format_file -- --ignored --nocapture   # validate + re-save a hand-edited file in canonical format
just ha-bundle                      # release build into custom_components/electrical_map/www
just deploy                         # ha-bundle + copy the integration into $HA_CONFIG/custom_components
just bundle                         # static release build into dist/ (/local/electrical)
```

Toolchain: `rust-toolchain.toml` pins stable plus `wasm32-unknown-unknown`. If the Homebrew `cargo`
shadows rustup, put `~/.cargo/bin` first in `PATH`.

## Layout

```
src/main.rs           entry point (launches ui::app::Root)
src/model.rs          data model = file format (serde + JsonSchema). Single source of truth.
src/units.rs          inches <-> feet-inches text, mm <-> "4.2 m"; parsing of user input
src/json_format.rs    hand-edit friendly JSON printer (small objects on one line)
src/validate.rs       reference/slot checks for hand-edited files (warnings, never fatal)
src/geometry.rs       hit testing, bounding boxes, arc paths (pure, tested)
src/snap.rs           snapping (points, H/V alignment, onto lines, grid) + guides (pure, tested)
src/io.rs             fetch URL, localStorage draft, file download, query params
src/ha.rs             Home Assistant integration API: detect, borrow token, load/save with ETags
src/schema.rs         schema generation + the schema/demo up-to-date tests
src/state.rs          `App` context: signals for project, selection, tool, view, undo/redo
src/ui/app.rs         root, top bar, toolbar, start screen, keyboard shortcuts
src/ui/floor_view.rs  SVG floor canvas: render, pan/zoom/pinch, drawing tools, dragging
src/ui/panel_view.rs  breaker panel schematics (CSS grid)
src/ui/inspector.rs   side panel: edit / view details of the selection
src/ui/widgets.rs     form inputs (length fields parse feet-inches)
src/ui/symbols.rs     outline symbols for item kinds and panels
src/components/       Dioxus components (dropdown_menu, toggle_group, tooltip) from the official
                      registry via `dx components add <name>`; restyled to our tokens
assets/style.css      all app styling (colors are CSS variables)
custom_components/electrical_map/   HA integration (static path, sidebar panel, project API);
                      www/ inside it is build output (git-ignored), hacs.json at the repo root
```

## Conventions

- **The model is the file format.** Any change to `model.rs` must keep old files loading (use
  `#[serde(default)]`), and you must regenerate the schema (`UPDATE_SCHEMA=1 cargo test`). If the
  output format changes, re-save `examples/demo-house.json` in canonical form: the
  `demo_round_trips` test requires it.
- Coordinates are in project units (`"in"` or `"mm"`). X goes right, Y goes down, angles are degrees
  clockwise from +X. Drawings are true to scale. Item symbols are drawn at a constant screen size,
  appliances as true-size boxes.
- Ids are human-readable strings (`A1`, `outlet-3`, `basement`). References: `item.floor` → floor id,
  `item.breaker` → breaker id (unique across panels), `panel.floor` → floor id. Use the
  `Project::rename_*` / `delete_*` helpers so references stay consistent.
- Every user edit goes through `App::edit` (undoable). For drags, call `App::checkpoint` once and
  then `App::mutate`.
- Hooks (`use_*`) must be called unconditionally at the top of a component, before any early
  `return`. For per-render callbacks after an early return, use `Callback::new`.
- Keep pure logic (geometry, units, model) out of UI code and unit-test it.
- Prefer the official Dioxus components (`dx components list`) for standard UI pieces: menus
  (DropdownMenu), single-choice button sets (ToggleGroup), tooltips, and so on. They are copied into
  `src/components/` and built on `dioxus-primitives`. After adding one, restyle its `style.css` with
  our tokens (`--fg`, `--bg`, `--line`, `--accent`, `--hover`). Their class names are scoped (CSS
  modules), so a `class:` you pass may be replaced. Wrap the component in an element of your own
  when you need app-level styling.

## Visual style

Minimal, flat, 2D, sketch/outline: strokes only, no shadows, gradients or decorative fills. One
accent color (CSS `--accent`) marks selection and highlights. All colors are CSS variables in
`assets/style.css`. Dark mode follows the OS, or `?theme=dark|light`. Must work on a phone (the Home
Assistant app): touch pan/pinch, and a bottom sheet under 720px.

## Dioxus 0.7 reference

**Read `docs/dioxus-llms-full.txt`** (the official Dioxus 0.7 docs in LLM form, from
https://dioxuslabs.com/learn/0.7/llms-full.txt) before using any Dioxus API you are unsure about. Grep
it, for example `grep -n "use_resource" docs/dioxus-llms-full.txt`. Much training data covers 0.4–0.6,
whose APIs differ (no `cx`/`Scope`, no `use_state`, no `use_ref`). The dependency sources in
`~/.cargo/registry/src/*/dioxus-*-0.7.*` are the final authority.

Cheat sheet (0.7):

```rust
use dioxus::prelude::*;

fn main() { dioxus::launch(App); }

#[component]
fn App() -> Element {
    let mut count = use_signal(|| 0);                 // Signal<T>: Copy, .read(), .write(), .set(), count()
    let double = use_memo(move || count() * 2);        // derived value
    use_effect(move || { let _ = count(); /* runs when count changes */ });
    let ctx = use_context_provider(|| MyCtx::new());   // children: use_context::<MyCtx>()
    rsx! {
        document::Stylesheet { href: asset!("/assets/style.css") }
        div { class: "x", onclick: move |_| count += 1, "Count {count}, double {double}" }
        for i in 0..3 { span { key: "{i}", "{i}" } }
        if count() > 0 { Child { value: count() } }
        svg { view_box: "0 0 10 10", line { x1: 0, y1: 0, x2: 10, y2: 10 } }
    }
}

#[component]
fn Child(value: i32, #[props(default)] note: String, on_pick: Option<EventHandler<i32>>) -> Element { rsx! {} }
```

- Events: `onpointerdown: move |e: PointerEvent| e.client_coordinates()`, `e.modifiers().shift()`,
  `e.prevent_default()`, `onwheel` → `e.delta()`, `onresize` → `e.get_content_box_size()`,
  `onchange` on inputs → `e.value()`, file inputs → `e.files()` then `file.read_string().await`.
- Async: `spawn(async move { ... })`, `use_resource(move || async move { ... })`.
- Browser APIs: `web_sys` directly (this is a web-only app). `document::eval` is for JS snippets.
- Don't hold a `.read()` guard across a `.write()` on the same signal (it panics at runtime). Copy
  the value out first.
