---
name: carinsight-dashboard
description: Design or review server-driven CarInsight dashboards, map existing vehicle signals to native draw calls, and check phone layouts with the CarInsight MCP tools.
---

# CarInsight dashboard

Start from the requested vehicle profile. Use its exact signal IDs, units, lookup tables and sampling rates. Live CSV headings may differ from signal IDs. Use the local toolkit CLI in this repository. Start with `python3 toolkit.py demo` and work on a copy of the user profile. With only MCP access and no profile, return a widget draft with explicit signal assumptions.

## Pick a design

Start with `dashboard_library` and `{"kind":"page","signals":["speed","rpm"]}`. Use the actual profile IDs. Filter by `kind` equal to `widget` for a single instrument or `theme` for the palettes. Omit signals to explore the complete library. The index reports units and required IDs.

Expand an item with `{"id":"cruise","theme":"ember","prefix":"tour_","bindings":{"speed":"vehicle_speed"}}`. The mapping updates nested calls and traces. Match required_units with the vehicle before using the result. Copy only widgets and page cells into the existing two-column profile and use at least min_app 3. Keep existing signals, VIN, logging and adapter settings. A single widget's example cell starts at the origin. Reposition it before merging. Choose an unused prefix for each insertion.

## Compose

Call `widget_library` with `{"type":"draw"}` for function signatures and working examples. Choose one primary reading for a driving page. Give other pages a distinct task. Use large numerals, explicit units and a consistent color per series. Keep a familiar route to the main page. The app appends Health automatically.

For native drawing set `min_app` to 3. Each object in `draw` calls one supported function in paint order. Declare the main PID in `signal` and up to seven other IDs in `series`. A five-item array maps a PID linearly to a coordinate or angle and clamps at both ends. Missing data skips dependent shapes and shows a dash for values. A lookup like gear needs a canvas value layer or text widget to display P instead of raw 70. Keep native map, trip, scatter and histogram when those computations are needed.

## Run a small example

Pass this object directly to `check_draw`. The live arc should cover half of the 270-degree track.

```json
{
  "widget": {
    "id":"rpm_ring","type":"draw","title":"Engine","signal":"rpm",
    "draw":[
      {"arc":[50,50,38,-135,270,"#254050",8]},
      {"arc":[50,50,38,-135,["rpm",0,5000,0,270],"#72E6C2",8]},
      {"value":["rpm",50,50,24,"#FFFFFF",0," rpm"]}
    ]
  },
  "data":{"rpm":2500},"width":300,"height":180
}
```

## Check and refine

- Add each widget once by ID. Place it in `grid.pages[].cells` with `widget,x,y,w,h` in grid units, starting at zero. A page supports four draw cells. Each accepts up to 128 calls and 4096 vertices.
- Run `check_layout` with the full profile, usable width and height in points, and display scale. Check a compact phone as well as the target phone. Inspect validation errors and warnings even when ok is true. Use suggested_cell where applicable and recheck. Row height varies by page.
- Pass each tile's `draw_viewport_pt` width and height to `check_draw` with the widget, sample data, and history arrays keyed by signal ID. Test missing, typical, signed and long readings. Map command indexes to the returned commands. For overlapping labels move their centers apart by the reported intersection plus breathing room. Shorten units if a value clips.
- Text measurements are estimates. Inspect actual renders with `profile-preview` when available. Use different histories for overlapping series. Avoid presenting example data as readings from a real vehicle.
- For a visual redesign preserve vehicle matching, adapter requests, calculation rules and log schema. These MCP tools are read-only. Publish only when requested through a separately authorized profile endpoint. Verify the assigned version and returned profile before reporting success.
