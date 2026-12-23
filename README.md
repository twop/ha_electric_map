# Electrical map

Document your home's wiring: floor plans drawn to scale, breaker panels, and which breaker feeds
each outlet, switch, light and appliance. Edit it in the browser and embed the read-only viewer in a
**Home Assistant** dashboard. On your phone, tap an outlet to see its breaker, or tap a breaker to
see everything on that circuit.

- Minimal 2D outline drawings, true to size (inches or millimeters)
- Any number of floors, panels and breakers. North American two-column panels and DIN-rail rows are
  both supported, as are 1-, 2- and 3-pole breakers.
- One plain JSON file per house, with a JSON Schema, so it's easy to edit by hand and diff in git
- Static web app (Rust + [Dioxus](https://dioxuslabs.com) → WASM). No server, no add-on.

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
8. **File → Export JSON…** saves the project file. The editor also autosaves a draft in the browser.

## Home Assistant

1. Get a build: download the zip from the [Releases](../../releases) page, or run `just bundle`
   (output goes to `dist/public`).
2. Copy its contents to `<config>/www/electrical/`, and put your exported project next to them as
   `house.json`. With a local build you can run `HA_CONFIG=/path/to/config just deploy` instead.
3. Add a **Webpage** card to a dashboard:

   ```yaml
   type: iframe
   url: /local/electrical/index.html?mode=view&src=/local/electrical/house.json
   aspect_ratio: 100%
   ```

Viewer URL parameters:

| Parameter | Meaning |
|---|---|
| `mode=view` | Read-only viewer (no editing UI, no local draft) |
| `src=<url>` | Project JSON to load |
| `theme=dark` / `theme=light` | Force a color scheme (default: follows the OS) |

Home Assistant caches `/local/` files. After updating `house.json`, add `&v=2` (and so on) to the
card URL. The bundle is built for the `/local/electrical/` path. To serve it elsewhere, build with
`BASE_PATH=my/path just bundle`.

To edit the live file, open `/local/electrical/index.html?src=/local/electrical/house.json` without
`mode=view`, change things, export, and copy the file back into `www/electrical/`.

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
just bundle                # release build for Home Assistant
```

See [AGENTS.md](AGENTS.md) for architecture and conventions.

## License

MIT
