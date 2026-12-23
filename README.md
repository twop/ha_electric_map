
> WARNING: this is 100% vibecoded slop for my personal needs:
namely electriticians who built the house were drunk (probably),
and wiring makes exactly zero sense, so it is a tool to help with that:
build out your house plan, mark all outlets and switches, then connect them to the panel schema


# Electrical map

Document your home's wiring: floor plans drawn to scale, breaker panels, and which breaker feeds
each outlet, switch, light and appliance. Edit it in the browser and embed the read-only viewer in a
**Home Assistant** dashboard. On your phone, tap an outlet to see its breaker, or tap a breaker to
see everything on that circuit.

- Minimal 2D outline drawings, true to size (inches or millimeters)
- Any number of floors, panels and breakers. North American two-column panels and DIN-rail rows are
  both supported, as are 1-, 2- and 3-pole breakers.
- One plain JSON file per house, with a JSON Schema, so it's easy to edit by hand and diff in git
- Rust + [Dioxus](https://dioxuslabs.com) → WASM. A small Home Assistant integration (HACS) hosts it
  and saves your plan; it also works as a plain static site.

## Quick start

1. Open the editor (`dx serve --web`, or any static host serving a release bundle).
2. Create a project. Or open `examples/demo-house.json` (**Open demo house** on the start screen).
3. Draw walls with **Line / Polyline / Rect**, round things with **Circle**, doors with **Door**, and
   room names with **Text**. For a door, click the hinge, then the other side of the opening, then the
   side it opens into. Press **F** to flip a selected door's swing.
   Select a shape to drag its handles: rectangle corners and sides, circle radius, line ends.
   Points snap to corners, to walls, and into horizontal/vertical alignment with existing corners
   (orange guides show why). Shift locks horizontal/vertical, Alt turns snapping off. You can type
   exact lengths such as `12' 6"` in the side panel.
4. Place **Outlets, Switches, Lights, Appliances…** on the plan.
   To add more of the same, select one and press **⌘C / ⌘V** (pastes at the mouse) or **⌘D**
   (duplicate next to it). Ctrl works too on Windows and Linux.
5. Under **Panels**, add a panel and click an empty slot to add a breaker. Set the label, amps and
   poles.
6. Connect items to breakers. Either select an item and choose its breaker, or select a breaker,
   press **Assign items on plan…**, and click items.
7. Link lights to switches. Select a switch, press **Link lights on plan…**, and click lights, bulbs
   or outlets. Secondary (3/4-way) switches can copy the lights of their partner. Selecting a switch
   or a light draws its links.
8. Inside Home Assistant the plan saves automatically (see below). Elsewhere, **File → Export JSON…**
   saves the project file; the editor also keeps a draft in the browser.

## Home Assistant

The **Electrical map** integration serves the app inside Home Assistant and saves your plan there.
It adds an **Electrical** sidebar entry with the editor. The editor autosaves a second or two after
each change, and **⌘S / Ctrl+S** saves right away. Any signed-in user can view and edit. It needs
Home Assistant 2024.7 or newer.

### Install

With [HACS](https://hacs.xyz): **HACS → ⋮ → Custom repositories**, add this repository's URL as
type **Integration**, then download **Electrical map**. Restart Home Assistant.

By hand: download `electrical_map.zip` from the [Releases](../../releases) page and unpack it into
`<config>/custom_components/electrical_map/`. Or from a checkout, run
`HA_CONFIG=/path/to/config just deploy`, which builds the app and copies the integration. Restart
Home Assistant.

Then go to **Settings → Devices & services → Add integration → Electrical map**.

### Use

- Open **Electrical** in the sidebar. Create a project, open the demo, or **Open JSON file…** to
  import one you already have. It is saved to Home Assistant from then on.
- The status next to the **File** menu reads *Unsaved*, *Saving…* or *Saved*. You can turn autosave
  off in the **File** menu.
- The project is a plain file, `<config>/electrical_map/house.json`, in the same format as an
  export. The previous version is kept as `house.json.bak`. You can edit it by hand or keep it in
  git; open editors pick up the change within 30 seconds.
- If the plan was saved somewhere else while you had unsaved changes, the editor shows
  **Changed elsewhere** with **Reload** (take theirs) and **Overwrite** (keep yours).
- Every save fires an `electrical_map_saved` event.

### Dashboard card

Add a **Webpage** card for the read-only viewer. It shows the latest saved plan and updates within
30 seconds of a save:

```yaml
type: iframe
url: /electrical_map/index.html?mode=view
aspect_ratio: 100%
```

Viewer URL parameters:

| Parameter | Meaning |
|---|---|
| `mode=view` | Read-only viewer (no editing UI) |
| `src=<url>` | Load this project JSON instead of the one saved in Home Assistant |
| `theme=dark` / `theme=light` | Force a color scheme (default: follows the OS) |

### Without the integration

The app is also a plain static site. `just bundle` builds it into `dist/public` for
`/local/electrical/` (another path: `BASE_PATH=my/path just bundle`). Copy it into
`<config>/www/electrical/` with your exported project as `house.json`, and point the card at
`/local/electrical/index.html?mode=view&src=/local/electrical/house.json`. Saving is then manual:
**File → Export JSON…** and copy the file back. Home Assistant caches `/local/` files, so add `&v=2`
(and so on) to the card URL after an update.

## File format

`schema/project.schema.json` describes the format. Add
`"$schema": "https://raw.githubusercontent.com/<owner>/<repo>/main/schema/project.schema.json"` to get
autocompletion in editors. A minimal example:

```json
{
  "version": 1,
  "name": "My house",
  "units": "in",
  "floors": [
    {
      "id": "main",
      "name": "Main floor",
      "shapes": [
        { "type": "polyline", "points": [[0, 0], [480, 0], [480, 360], [0, 360]], "closed": true, "style": "wall" },
        { "type": "door", "hinge": [336, 360], "latch": [300, 360], "swing": "right" },
        { "type": "text", "at": [120, 240], "text": "Kitchen", "size": 12 }
      ]
    }
  ],
  "panels": [
    {
      "id": "A",
      "name": "Main panel",
      "slots": 32,
      "breakers": [
        { "id": "A1", "slots": [1], "label": "Kitchen counter", "amps": 20 },
        { "id": "A2", "slots": [2, 4], "label": "Oven", "amps": 40 }
      ]
    }
  ],
  "items": [
    { "id": "outlet-1", "kind": "outlet", "floor": "main", "at": [70, 2], "breaker": "A1", "notes": "GFCI" },
    { "id": "oven", "kind": "appliance", "floor": "main", "at": [30, 13], "size": [30, 24], "label": "Oven", "breaker": "A2" }
  ]
}
```

- Coordinates are `[x, y]` in `units` (`"in"` or `"mm"`). Y points down, and angles are degrees
  clockwise from the +X axis.
- Shapes: `line` (`from`, `to`), `polyline` (`points`, `closed`), `rect` (`at`, `size`), `circle`
  (`center`, `radius`), `door` (`hinge`, `latch`, `swing`: `left`/`right` as seen from the hinge),
  `arc` (`center`, `radius`, `start`, `end`)
  and `text` (`at`, `text`, `size`). Line `style` is `wall`, `thin` (default) or `dashed`.
- Panel `layout` is either `two-column` (default: odd slots on the left, even on the right, and a
  2-pole breaker uses slots `n, n+2`) or `rows` (DIN rail, `modules_per_row`, multi-pole breakers
  side by side). Two-column panels can match their door card with `odd_side: "left" | "right"` and
  `first_slot: "top" | "bottom"`. Many panels have odd slots on the right and slot 1 at the bottom.
- Item `kind` is one of `outlet`, `switch`, `secondary-switch` (3/4-way), `light`, `bulb` (decorative,
  drawn subdued), `appliance` (drawn as a `size` box), `junction` or `other`. Items and breakers take
  free-form `notes` (shown as the item's description in the map tooltip) and `fields`
  (`{"key": "value"}`). An item's `label` is shown on the map next to its symbol.
- Switches list what they switch in `controls`, for example
  `{ "id": "switch-3", "kind": "switch", …, "controls": ["light-3", "bulb-1"] }`. A secondary switch
  lists the same lights as its partner. Bulbs and secondary switches have no `breaker`
  of their own: a bulb is on the circuit of the switch controlling it, and a secondary switch on the
  circuit of the partner switch sharing its lights.
- When the editor opens a hand-edited file, it reports broken references (unknown floor or breaker,
  overlapping slots) in the Project panel.

## Development

Requires Rust (stable, with `wasm32-unknown-unknown`) and the [Dioxus CLI](https://dioxuslabs.com/learn/0.7/getting_started) 0.7.

```sh
dx serve --web             # http://127.0.0.1:8080
cargo test                 # unit tests
UPDATE_SCHEMA=1 cargo test # after changing src/model.rs
just ha-bundle             # build the app into custom_components/electrical_map/www
just deploy                # ...and copy the integration to $HA_CONFIG
just bundle                # static release build (no integration)
```

See [AGENTS.md](AGENTS.md) for architecture and conventions.

## License

MIT
